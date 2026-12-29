//! Runs the service on a private bus against a simulated ModemManager.
#![cfg(unix)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mobil_core::history::{self, CallKind};
use mobil_core::telephony::{SERVICE_NAME, SERVICE_PATH};
use mobil_telephonyd::{service, Config};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{block_on, fdo, Connection};

const ROOT: &str = "/org/freedesktop/ModemManager1";
const MODEM: &str = "/org/freedesktop/ModemManager1/Modem/0";
const SIM: &str = "/org/freedesktop/ModemManager1/SIM/0";
const CALL: &str = "/org/freedesktop/ModemManager1/Call/7";
const MESSAGE: &str = "/org/freedesktop/ModemManager1/SMS/3";

/// Everything the simulated programs were asked to do, in order
type Log = Arc<Mutex<Vec<String>>>;

fn note(log: &Log, entry: impl Into<String>) {
    log.lock().unwrap().push(entry.into());
}

fn text(properties: &HashMap<String, OwnedValue>, name: &str) -> String {
    match &**properties.get(name).expect(name) {
        Value::Str(text) => text.to_string(),
        other => panic!("{name}: {other:?}"),
    }
}

struct FakeModem {
    log: Log,
    state: i32,
    lock: u32,
}

#[zbus::interface(name = "org.freedesktop.ModemManager1.Modem")]
impl FakeModem {
    fn enable(&mut self, on: bool) {
        note(&self.log, format!("enable {on}"));
        self.state = 8;
    }
    #[zbus(property)]
    fn state(&self) -> i32 {
        self.state
    }
    #[zbus(property)]
    fn unlock_required(&self) -> u32 {
        self.lock
    }
    #[zbus(property)]
    fn unlock_retries(&self) -> HashMap<u32, u32> {
        HashMap::from([(2, 3), (4, 10)])
    }
    #[zbus(property)]
    fn signal_quality(&self) -> (u32, bool) {
        (72, true)
    }
    #[zbus(property)]
    fn sim(&self) -> OwnedObjectPath {
        ObjectPath::try_from(SIM).unwrap().into()
    }
}

struct FakeSim(Log);

#[zbus::interface(name = "org.freedesktop.ModemManager1.Sim")]
impl FakeSim {
    fn send_pin(&self, pin: &str) -> fdo::Result<()> {
        note(&self.0, format!("sim pin {pin}"));
        if pin == "1234" {
            Ok(())
        } else {
            Err(fdo::Error::Failed("incorrect password".into()))
        }
    }
}

struct FakeRadio;

#[zbus::interface(name = "org.freedesktop.ModemManager1.Modem.Modem3gpp")]
impl FakeRadio {
    #[zbus(property)]
    fn operator_name(&self) -> &str {
        "Test"
    }
}

struct FakeUssd;

#[zbus::interface(name = "org.freedesktop.ModemManager1.Modem.Modem3gpp.Ussd")]
impl FakeUssd {
    fn initiate(&self, command: &str) -> String {
        format!("reply to {command}")
    }
}

struct FakeCall {
    log: Log,
    state: i32,
    direction: i32,
    number: String,
}

#[zbus::interface(name = "org.freedesktop.ModemManager1.Call")]
impl FakeCall {
    fn start(&self) -> fdo::Result<()> {
        note(&self.log, format!("start {}", self.number));
        if self.number == "05559999999" {
            return Err(fdo::Error::Failed("no network".into()));
        }
        Ok(())
    }
    async fn accept(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        note(&self.log, "accept");
        self.state = 4;
        Ok(Self::phase_changed(&emitter, 3, 4, 3).await?)
    }
    async fn hangup(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        note(&self.log, "hangup");
        let old = std::mem::replace(&mut self.state, 7);
        Ok(Self::phase_changed(&emitter, old, 7, 4).await?)
    }
    fn send_dtmf(&self, tone: &str) {
        note(&self.log, format!("tone {tone}"));
    }
    #[zbus(property)]
    fn state(&self) -> i32 {
        self.state
    }
    #[zbus(property)]
    fn direction(&self) -> i32 {
        self.direction
    }
    #[zbus(property)]
    fn number(&self) -> &str {
        &self.number
    }
    #[zbus(signal, name = "StateChanged")]
    async fn phase_changed(
        emitter: &SignalEmitter<'_>,
        old: i32,
        new: i32,
        reason: u32,
    ) -> zbus::Result<()>;
}

struct FakeVoice(Log);

#[zbus::interface(name = "org.freedesktop.ModemManager1.Modem.Voice")]
impl FakeVoice {
    fn list_calls(&self) -> Vec<OwnedObjectPath> {
        Vec::new()
    }
    async fn create_call(
        &self,
        properties: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> OwnedObjectPath {
        let call = FakeCall {
            log: self.0.clone(),
            state: 0,
            direction: 2,
            number: text(&properties, "number"),
        };
        server.at(CALL, call).await.unwrap();
        ObjectPath::try_from(CALL).unwrap().into()
    }
    fn hangup_all(&self) {
        note(&self.0, "hangup all");
    }
    async fn delete_call(
        &self,
        path: OwnedObjectPath,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) {
        server.remove::<FakeCall, _>(&path).await.unwrap();
        note(&self.0, "delete call");
    }
    #[zbus(signal)]
    async fn call_added(emitter: &SignalEmitter<'_>, path: ObjectPath<'_>) -> zbus::Result<()>;
}

struct FakeSms {
    log: Log,
    state: u32,
    number: String,
    text: String,
}

#[zbus::interface(name = "org.freedesktop.ModemManager1.Sms")]
impl FakeSms {
    fn send(&mut self) -> fdo::Result<()> {
        note(&self.log, format!("send {} {}", self.number, self.text));
        if self.text == "fail" {
            return Err(fdo::Error::Failed("rejected".into()));
        }
        self.state = 5;
        Ok(())
    }
    #[zbus(property)]
    fn state(&self) -> u32 {
        self.state
    }
    #[zbus(property)]
    fn number(&self) -> &str {
        &self.number
    }
    #[zbus(property)]
    fn text(&self) -> &str {
        &self.text
    }
}

struct FakeMessaging {
    log: Log,
    waiting: Vec<OwnedObjectPath>,
}

#[zbus::interface(name = "org.freedesktop.ModemManager1.Modem.Messaging")]
impl FakeMessaging {
    fn list(&self) -> Vec<OwnedObjectPath> {
        self.waiting.clone()
    }
    async fn create(
        &self,
        properties: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> OwnedObjectPath {
        let sms = FakeSms {
            log: self.log.clone(),
            state: 0,
            number: text(&properties, "number"),
            text: text(&properties, "text"),
        };
        server.at(MESSAGE, sms).await.unwrap();
        ObjectPath::try_from(MESSAGE).unwrap().into()
    }
    async fn delete(
        &mut self,
        path: OwnedObjectPath,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) {
        server.remove::<FakeSms, _>(&path).await.unwrap();
        self.waiting.retain(|waiting| *waiting != path);
        note(&self.log, "delete message");
    }
    #[zbus(signal)]
    async fn added(
        emitter: &SignalEmitter<'_>,
        path: ObjectPath<'_>,
        received: bool,
    ) -> zbus::Result<()>;
}

struct FakeNotifications(Log);

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl FakeNotifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        _app: &str,
        _replaces: u32,
        _icon: &str,
        summary: &str,
        body: &str,
        _actions: Vec<String>,
        _hints: HashMap<String, OwnedValue>,
        _timeout: i32,
    ) -> u32 {
        note(&self.0, format!("notify {summary}: {body}"));
        41
    }
    fn close_notification(&self, id: u32) {
        note(&self.0, format!("close notification {id}"));
    }
    #[zbus(signal)]
    async fn action_invoked(emitter: &SignalEmitter<'_>, id: u32, key: &str) -> zbus::Result<()>;
}

struct FakeFeedback(Log);

#[zbus::interface(name = "org.sigxcpu.Feedback")]
impl FakeFeedback {
    fn trigger_feedback(
        &self,
        _app: &str,
        event: &str,
        _hints: HashMap<String, OwnedValue>,
        timeout: i32,
    ) -> u32 {
        note(&self.0, format!("feedback {event} {timeout}"));
        5
    }
    fn end_feedback(&self, id: u32) {
        note(&self.0, format!("end feedback {id}"));
    }
}

struct Phone {
    daemon: Child,
    dir: PathBuf,
    address: String,
    log: Log,
    /// Owns the simulated services
    fake: Connection,
    client: Connection,
}

#[derive(Default)]
struct Setup {
    without_modem: bool,
    disabled: bool,
    waiting_message: bool,
    contacts: &'static str,
}

impl Phone {
    fn start(name: &str, setup: &Setup) -> Self {
        let dir = std::env::temp_dir().join(format!("mobil-tel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("contacts.vcf"), setup.contacts).unwrap();
        let app = dir.join("phone-app");
        let opened = dir.join("opened");
        std::fs::write(
            &app,
            format!("#!/bin/sh\necho \"$@\" >> {}\n", opened.display()),
        )
        .unwrap();
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();

        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is needed for this test");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_string();

        let log = Log::default();
        let connect = || block_on(zbus::connection::Builder::address(address.as_str())?.build());
        let fake = connect().unwrap();
        block_on(Self::simulate(&fake, &log, setup)).unwrap();

        let config = Config {
            data_dir: dir.clone(),
            phone_app: app,
            turkish: true,
        };
        let bus = address.clone();
        std::thread::spawn(move || service::run(config, Some(&bus)));

        let phone = Self {
            client: connect().unwrap(),
            daemon,
            dir,
            address,
            log,
            fake,
        };
        wait_for("the service", || {
            block_on(async {
                let bus = fdo::DBusProxy::new(&phone.client).await.unwrap();
                bus.name_has_owner(SERVICE_NAME.try_into().unwrap())
                    .await
                    .unwrap()
            })
        });
        if !setup.without_modem {
            wait_for("the modem", || {
                let reply = phone.call("Network", &()).unwrap();
                let network: (i32, String, u32, u32, u32) = reply.body().deserialize().unwrap();
                network.0 >= 0
            });
        }
        phone
    }

    async fn simulate(fake: &Connection, log: &Log, setup: &Setup) -> zbus::Result<()> {
        let server = fake.object_server();
        server.at(ROOT, fdo::ObjectManager).await?;
        if !setup.without_modem {
            let mut waiting = Vec::new();
            if setup.waiting_message {
                let sms = FakeSms {
                    log: log.clone(),
                    state: 3,
                    number: "+905550000000".into(),
                    text: "kapalıyken geldi".into(),
                };
                server.at(MESSAGE, sms).await?;
                waiting.push(ObjectPath::try_from(MESSAGE).unwrap().into());
            }
            let messaging = FakeMessaging {
                log: log.clone(),
                waiting,
            };
            server.at(MODEM, messaging).await?;
            server.at(MODEM, FakeRadio).await?;
            server.at(MODEM, FakeUssd).await?;
            server.at(MODEM, FakeVoice(log.clone())).await?;
            server.at(SIM, FakeSim(log.clone())).await?;
            let modem = FakeModem {
                log: log.clone(),
                state: if setup.disabled { 3 } else { 8 },
                lock: 1,
            };
            server.at(MODEM, modem).await?;
        }
        let notifications = FakeNotifications(log.clone());
        server
            .at("/org/freedesktop/Notifications", notifications)
            .await?;
        server
            .at("/org/sigxcpu/Feedback", FakeFeedback(log.clone()))
            .await?;
        fake.request_name("org.freedesktop.ModemManager1").await?;
        fake.request_name("org.freedesktop.Notifications").await?;
        fake.request_name("org.sigxcpu.Feedback").await
    }

    fn call<B>(&self, method: &str, body: &B) -> Result<zbus::Message, String>
    where
        B: serde::Serialize + DynamicType,
    {
        let reply = block_on(self.client.call_method(
            Some(SERVICE_NAME),
            SERVICE_PATH,
            Some(SERVICE_NAME),
            method,
            body,
        ));
        reply.map_err(|error| match error {
            zbus::Error::MethodError(name, _, _) => {
                name.rsplit('.').next().unwrap_or_default().to_string()
            }
            other => panic!("{method}: {other}"),
        })
    }

    fn current(&self) -> (String, String, String, bool, u32) {
        let reply = self.call("CurrentCall", &()).unwrap();
        reply.body().deserialize().unwrap()
    }

    fn logged(&self, entry: &str) -> bool {
        self.log.lock().unwrap().iter().any(|line| line == entry)
    }

    fn wait_logged(&self, entry: &str) {
        wait_for(entry, || self.logged(entry));
    }

    fn opened(&self) -> String {
        std::fs::read_to_string(self.dir.join("opened")).unwrap_or_default()
    }

    /// The other side of the call does something.
    fn network_sets(&self, state: i32) {
        block_on(async {
            let call = self
                .fake
                .object_server()
                .interface::<_, FakeCall>(CALL)
                .await?;
            call.get_mut().await.state = state;
            FakeCall::phase_changed(call.signal_emitter(), 0, state, 0).await
        })
        .unwrap();
    }

    fn ring(&self, number: &str) {
        let call = FakeCall {
            log: self.log.clone(),
            state: 3,
            direction: 1,
            number: number.into(),
        };
        block_on(async {
            self.fake.object_server().at(CALL, call).await?;
            let emitter = SignalEmitter::new(&self.fake, MODEM)?;
            FakeVoice::call_added(&emitter, ObjectPath::try_from(CALL)?).await
        })
        .unwrap();
        wait_for("ringing", || self.current().0 == "incoming");
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
        if std::thread::panicking() {
            eprintln!("bus {}: {:#?}", self.address, self.log.lock().unwrap());
        }
    }
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn log_of(dir: &Path) -> Vec<(CallKind, String)> {
    history::calls(dir)
        .unwrap()
        .into_iter()
        .map(|call| (call.kind, call.number))
        .collect()
}

#[test]
fn outgoing_call_from_dialling_to_the_log() {
    let phone = Phone::start("out", &Setup::default());
    assert_eq!(phone.current().0, "none");
    phone.call("Dial", &("0555 000 00 00",)).unwrap();
    assert!(phone.logged("start 05550000000"));
    assert_eq!(phone.current().0, "dialing");
    assert_eq!(phone.call("Dial", &("05550000001",)).unwrap_err(), "Busy");

    phone.network_sets(2);
    wait_for("alerting", || phone.current().0 == "alerting");
    phone.network_sets(4);
    wait_for("active", || phone.current().0 == "active");
    phone.call("SendTone", &("5",)).unwrap();
    assert!(phone.logged("tone 5"));
    assert_eq!(
        phone.call("SendTone", &("55",)).unwrap_err(),
        "InvalidNumber"
    );

    phone.call("HangUp", &()).unwrap();
    wait_for("the end", || phone.current().0 == "none");
    phone.wait_logged("delete call");
    let expected = [(CallKind::Outgoing, "05550000000".to_string())];
    assert_eq!(log_of(&phone.dir), expected);
    wait_for("the call window", || phone.opened() == "--call\n");
    assert!(!phone.logged("feedback phone-incoming-call 0"));
}

#[test]
fn failed_call_reports_the_error_and_leaves_no_call_behind() {
    let phone = Phone::start("fail", &Setup::default());
    assert_eq!(phone.call("Dial", &("05559999999",)).unwrap_err(), "Failed");
    assert_eq!(phone.current().0, "none");
    assert_eq!(
        phone.call("Dial", &("*123#",)).unwrap_err(),
        "InvalidNumber"
    );
    assert_eq!(phone.call("HangUp", &()).unwrap_err(), "NoCall");
}

#[test]
fn incoming_call_rings_until_it_is_answered() {
    let phone = Phone::start("answer", &Setup::default());
    phone.ring("+905550000000");
    phone.wait_logged("feedback phone-incoming-call 0");
    wait_for("the call window", || phone.opened() == "--call\n");
    phone.call("Answer", &()).unwrap();
    phone.wait_logged("end feedback 5");
    assert_eq!(phone.current().0, "active");
    phone.network_sets(7);
    wait_for("the end", || phone.current().0 == "none");
    let expected = [(CallKind::Incoming, "+905550000000".to_string())];
    assert_eq!(log_of(&phone.dir), expected);
}

#[test]
fn missed_call_is_announced_but_a_declined_one_is_not() {
    let setup = Setup {
        contacts: "BEGIN:VCARD\nFN:Örnek Kişi\nTEL:0555 000 00 00\nEND:VCARD\n",
        ..Default::default()
    };
    let phone = Phone::start("missed", &setup);
    phone.ring("+905550000000");
    assert_eq!(phone.current().2, "Örnek Kişi");
    phone.network_sets(7);
    phone.wait_logged("notify Cevapsız arama: Örnek Kişi");
    phone.wait_logged("end feedback 5");

    phone.log.lock().unwrap().clear();
    phone.ring("");
    phone.call("HangUp", &()).unwrap();
    wait_for("the end", || log_of(&phone.dir).len() == 2);
    phone.wait_logged("delete call");
    let kinds: Vec<_> = log_of(&phone.dir).into_iter().map(|c| c.0).collect();
    assert_eq!(kinds, [CallKind::Incoming, CallKind::Missed]);
    assert!(!phone
        .log
        .lock()
        .unwrap()
        .iter()
        .any(|l| l.starts_with("notify")));
}

#[test]
fn emergency_call_switches_the_radio_on() {
    let phone = Phone::start("112", &Setup::default());
    block_on(async {
        let server = phone.fake.object_server();
        let modem = server.interface::<_, FakeModem>(MODEM).await.unwrap();
        modem.get_mut().await.state = 3;
    });
    phone.call("Dial", &("112",)).unwrap();
    let log = phone.log.lock().unwrap().clone();
    let position = |entry: &str| log.iter().position(|line| line == entry);
    assert!(position("enable true").unwrap() < position("start 112").unwrap());
    // A second emergency call goes through although one is in progress
    phone.call("Dial", &("112",)).unwrap();
    assert!(phone.logged("hangup all"));
}

#[test]
fn messages_reach_the_disk_before_they_leave_the_modem() {
    let setup = Setup {
        waiting_message: true,
        disabled: true,
        ..Default::default()
    };
    let phone = Phone::start("sms", &setup);
    phone.wait_logged("enable true");
    phone.wait_logged("delete message");
    phone.wait_logged("notify 0555 000 00 00: kapalıyken geldi");
    phone.wait_logged("feedback message-new-sms -1");

    // A long message: the parts arrive one by one
    let partial = FakeSms {
        log: phone.log.clone(),
        state: 2,
        number: "BANKA".into(),
        text: String::new(),
    };
    block_on(async {
        let server = phone.fake.object_server();
        server.at(MESSAGE, partial).await?;
        let emitter = SignalEmitter::new(&phone.fake, MODEM)?;
        FakeMessaging::added(&emitter, ObjectPath::try_from(MESSAGE)?, true).await
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(history::conversations(&phone.dir).unwrap().len(), 1);
    block_on(async {
        let server = phone.fake.object_server();
        let sms = server.interface::<_, FakeSms>(MESSAGE).await?;
        let mut content = sms.get_mut().await;
        content.text = "tam metin".into();
        content.state = 3;
        content.state_changed(sms.signal_emitter()).await
    })
    .unwrap();
    phone.wait_logged("notify BANKA: tam metin");

    let list = history::conversations(&phone.dir).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list.iter().map(|c| c.unread).sum::<usize>(), 2);

    // A tap opens the conversation; reading it removes the notification
    block_on(async {
        let emitter = SignalEmitter::new(&phone.fake, "/org/freedesktop/Notifications")?;
        FakeNotifications::action_invoked(&emitter, 41, "default").await
    })
    .unwrap();
    wait_for("the conversation", || {
        phone.opened() == "--conversation BANKA\n"
    });
    phone.call("MarkRead", &("BANKA",)).unwrap();
    phone
        .call("DeleteConversation", &("+905550000000",))
        .unwrap();
    let list = history::conversations(&phone.dir).unwrap();
    assert_eq!((list.len(), list[0].unread), (1, 0));
}

#[test]
fn sent_messages_are_kept_only_when_the_network_took_them() {
    let phone = Phone::start("send", &Setup::default());
    phone
        .call("SendMessage", &("0555 000 00 00", "Merhaba ığş"))
        .unwrap();
    assert!(phone.logged("send 05550000000 Merhaba ığş"));
    phone.wait_logged("delete message");
    let sent = &history::conversations(&phone.dir).unwrap()[0].messages[0];
    assert!(sent.outgoing && sent.read);
    let refused = phone.call("SendMessage", &("05550000000", "fail"));
    assert_eq!(refused.unwrap_err(), "Failed");
    let to_name = phone.call("SendMessage", &("BANKA", "x"));
    assert_eq!(to_name.unwrap_err(), "InvalidNumber");
    assert_eq!(
        history::conversations(&phone.dir).unwrap()[0]
            .messages
            .len(),
        1
    );
}

#[test]
fn network_facts_codes_and_sim_pin() {
    let phone = Phone::start("network", &Setup::default());
    let network = || -> (i32, String, u32, u32, u32) {
        let reply = phone.call("Network", &()).unwrap();
        reply.body().deserialize().unwrap()
    };
    assert_eq!(network(), (8, "Test".into(), 72, 0, 0));
    block_on(async {
        let server = phone.fake.object_server();
        let modem = server.interface::<_, FakeModem>(MODEM).await.unwrap();
        modem.get_mut().await.lock = 2;
    });
    assert_eq!(network(), (8, "Test".into(), 72, 2, 3));

    let reply = phone.call("RunCode", &("*123#",)).unwrap();
    let answer: String = reply.body().deserialize().unwrap();
    assert_eq!(answer, "reply to *123#");
    assert_eq!(
        phone.call("RunCode", &("112",)).unwrap_err(),
        "InvalidNumber"
    );

    // An impossible PIN must not cost one of the three attempts
    assert_eq!(
        phone.call("UnlockSim", &("12",)).unwrap_err(),
        "InvalidNumber"
    );
    assert!(!phone.logged("sim pin 12"));
    assert_eq!(phone.call("UnlockSim", &("0000",)).unwrap_err(), "Failed");
    phone.call("UnlockSim", &("1234",)).unwrap();
}

#[test]
fn phone_without_a_modem_says_so() {
    let setup = Setup {
        without_modem: true,
        ..Default::default()
    };
    let phone = Phone::start("none", &setup);
    assert_eq!(phone.call("Dial", &("112",)).unwrap_err(), "NoModem");
    let sent = phone.call("SendMessage", &("05550000000", "x"));
    assert_eq!(sent.unwrap_err(), "NoModem");
}
