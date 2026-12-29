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
const SIM_2: &str = "/org/freedesktop/ModemManager1/SIM/1";
const MODEM_2: &str = "/org/freedesktop/ModemManager1/Modem/1";
const CALL: &str = "/org/freedesktop/ModemManager1/Call/7";
const CALL_2: &str = "/org/freedesktop/ModemManager1/Call/8";
const MESSAGE: &str = "/org/freedesktop/ModemManager1/SMS/3";
const WARNING: &str = "/org/freedesktop/ModemManager1/CBM/0";

/// Everything the simulated programs were asked to do, in order
type Log = Arc<Mutex<Vec<String>>>;

fn note(log: &Log, entry: impl Into<String>) {
    log.lock().unwrap().push(entry.into());
}

fn path(path: &str) -> OwnedObjectPath {
    ObjectPath::try_from(path).unwrap().into()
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
    sim: &'static str,
    /// Empty when the modem does not know about slots
    slots: Vec<&'static str>,
    primary: u32,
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
        path(self.sim)
    }
    #[zbus(property)]
    fn sim_slots(&self) -> Vec<OwnedObjectPath> {
        self.slots.iter().map(|slot| path(slot)).collect()
    }
    #[zbus(property)]
    fn primary_sim_slot(&self) -> u32 {
        self.primary
    }
    async fn set_primary_sim_slot(
        &mut self,
        slot: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        note(&self.log, format!("slot {slot}"));
        self.primary = slot;
        self.sim = self.slots[slot as usize - 1];
        Ok(self.sim_changed(&emitter).await?)
    }
}

struct FakeSim {
    log: Log,
    iccid: &'static str,
}

#[zbus::interface(name = "org.freedesktop.ModemManager1.Sim")]
impl FakeSim {
    fn send_pin(&self, pin: &str) -> fdo::Result<()> {
        note(&self.log, format!("sim pin {pin} {}", self.iccid));
        if pin == "1234" {
            Ok(())
        } else {
            Err(fdo::Error::Failed("incorrect password".into()))
        }
    }
    fn send_puk(&self, puk: &str, pin: &str) -> fdo::Result<()> {
        note(&self.log, format!("sim puk {puk} {pin} {}", self.iccid));
        if puk == "12345678" {
            Ok(())
        } else {
            Err(fdo::Error::Failed("incorrect password".into()))
        }
    }
    #[zbus(property)]
    fn sim_identifier(&self) -> &str {
        self.iccid
    }
    #[zbus(property)]
    fn operator_name(&self) -> &str {
        "Test"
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

/// Log, number of the modem, session state, and what the operator said unasked
struct FakeUssd(Log, u32, u32, String);

#[zbus::interface(name = "org.freedesktop.ModemManager1.Modem.Modem3gpp.Ussd")]
impl FakeUssd {
    fn initiate(&mut self, command: &str) -> fdo::Result<String> {
        if self.2 == 3 {
            return Err(fdo::Error::Failed("a session is already active".into()));
        }
        if command == "*100#" {
            self.2 = 3;
            return Ok("1 Kalan\n2 Paketler".into());
        }
        Ok(format!("reply to {command} from {}", self.1))
    }
    fn respond(&mut self, response: &str) -> fdo::Result<String> {
        if self.2 != 3 {
            return Err(fdo::Error::Failed("nothing was asked".into()));
        }
        // "2" opens another menu
        self.2 = if response == "2" { 3 } else { 1 };
        Ok(format!("reply to {response}"))
    }
    fn cancel(&mut self) {
        note(&self.0, "cancel code");
        self.2 = 1;
    }
    #[zbus(property)]
    fn state(&self) -> u32 {
        self.2
    }
    #[zbus(property)]
    fn network_request(&self) -> &str {
        &self.3
    }
    #[zbus(property)]
    fn network_notification(&self) -> &str {
        &self.3
    }
}

struct FakeCall {
    log: Log,
    /// Which modem it is on, from 1
    modem: u32,
    state: i32,
    direction: i32,
    number: String,
}

#[zbus::interface(name = "org.freedesktop.ModemManager1.Call")]
impl FakeCall {
    fn start(&self) -> fdo::Result<()> {
        note(
            &self.log,
            format!("start {} on {}", self.number, self.modem),
        );
        if self.number == "05559999999" || (self.number == "155" && self.modem == 1) {
            return Err(fdo::Error::Failed("no network".into()));
        }
        Ok(())
    }
    async fn accept(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        if self.state != 3 {
            return Err(fdo::Error::Failed("this call was not ringing".into()));
        }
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

/// The last field is the call waiting setting that the network keeps
struct FakeVoice(Log, u32, bool);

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
            modem: self.1,
            state: 0,
            direction: 2,
            number: text(&properties, "number"),
        };
        let first = server.interface::<_, FakeCall>(CALL).await.is_err();
        let target = if first { CALL } else { CALL_2 };
        server.at(target, call).await.unwrap();
        path(target)
    }
    async fn hold_and_accept(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> fdo::Result<()> {
        note(&self.0, format!("hold and accept on {}", self.1));
        let mut calls = Vec::new();
        for path in [CALL, CALL_2] {
            if let Ok(call) = server.interface::<_, FakeCall>(path).await {
                let (modem, state) = {
                    let content = call.get().await;
                    (content.modem, content.state)
                };
                if modem == self.1 {
                    calls.push((call, state));
                }
            }
        }
        let waiting = calls.iter().any(|(_, state)| matches!(state, 3 | 6));
        for (call, old) in calls {
            let new = match old {
                4 => 5,
                5 if waiting => 5,
                _ => 4,
            };
            call.get_mut().await.state = new;
            FakeCall::phase_changed(call.signal_emitter(), old, new, 0).await?;
        }
        Ok(())
    }
    fn call_waiting_query(&self) -> bool {
        self.2
    }
    fn call_waiting_setup(&mut self, enable: bool) -> fdo::Result<()> {
        if self.1 == 2 {
            return Err(fdo::Error::NotSupported("not by this network".into()));
        }
        self.2 = enable;
        Ok(())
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
    modem: u32,
    state: u32,
    number: String,
    text: String,
}

#[zbus::interface(name = "org.freedesktop.ModemManager1.Sms")]
impl FakeSms {
    fn send(&mut self) -> fdo::Result<()> {
        note(
            &self.log,
            format!("send {} {} on {}", self.number, self.text, self.modem),
        );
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
    modem: u32,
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
            modem: self.modem,
            state: 0,
            number: text(&properties, "number"),
            text: text(&properties, "text"),
        };
        server.at(MESSAGE, sms).await.unwrap();
        path(MESSAGE)
    }
    async fn delete(
        &mut self,
        path: OwnedObjectPath,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) {
        server.remove::<FakeSms, _>(&path).await.unwrap();
        self.waiting.retain(|waiting| *waiting != path);
        note(&self.log, format!("delete message on {}", self.modem));
    }
    #[zbus(signal)]
    async fn added(
        emitter: &SignalEmitter<'_>,
        path: ObjectPath<'_>,
        received: bool,
    ) -> zbus::Result<()>;
}

struct FakeCbm {
    state: u32,
    channel: u32,
    code: u32,
    text: String,
}

#[zbus::interface(name = "org.freedesktop.ModemManager1.Cbm")]
impl FakeCbm {
    #[zbus(property)]
    fn state(&self) -> u32 {
        self.state
    }
    #[zbus(property)]
    fn channel(&self) -> u32 {
        self.channel
    }
    #[zbus(property)]
    fn message_code(&self) -> u32 {
        self.code
    }
    #[zbus(property)]
    fn update(&self) -> u32 {
        0
    }
    #[zbus(property)]
    fn text(&self) -> &str {
        &self.text
    }
}

struct FakeBroadcasts(Log, Vec<(u32, u32)>);

#[zbus::interface(name = "org.freedesktop.ModemManager1.Modem.CellBroadcast")]
impl FakeBroadcasts {
    fn list(&self) -> Vec<OwnedObjectPath> {
        Vec::new()
    }
    async fn delete(
        &self,
        path: OwnedObjectPath,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) {
        server.remove::<FakeCbm, _>(&path).await.unwrap();
        note(&self.0, "delete warning");
    }
    fn set_channels(&mut self, channels: Vec<(u32, u32)>) {
        note(&self.0, format!("channels {channels:?}"));
        self.1 = channels;
    }
    #[zbus(property)]
    fn channels(&self) -> Vec<(u32, u32)> {
        self.1.clone()
    }
    #[zbus(signal)]
    async fn added(emitter: &SignalEmitter<'_>, path: ObjectPath<'_>) -> zbus::Result<()>;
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
        hints: HashMap<String, OwnedValue>,
        _timeout: i32,
    ) -> u32 {
        let full_screen = hints
            .get("category")
            .is_some_and(|kind| **kind == Value::from("x-mobil.emergency"));
        let urgent = hints.get("urgency") == Some(&OwnedValue::from(2_u8));
        let kind = match (urgent, full_screen) {
            (true, true) => "full screen",
            (true, false) => "urgent",
            _ => "notify",
        };
        note(&self.0, format!("{kind} {summary}: {body}"));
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
        hints: HashMap<String, OwnedValue>,
        timeout: i32,
    ) -> u32 {
        let loud = hints.get("important") == Some(&OwnedValue::from(true));
        let kind = if loud { "loud" } else { "feedback" };
        note(&self.0, format!("{kind} {event} {timeout}"));
        5
    }
    fn end_feedback(&self, id: u32) {
        note(&self.0, format!("end feedback {id}"));
    }
}

/// The answer of `Sims`, field by field
#[derive(Debug, Clone, PartialEq, serde::Deserialize, zbus::zvariant::Type)]
struct Sim {
    id: String,
    name: String,
    slot: u32,
    operator: String,
    in_use: bool,
    state: i32,
    signal: u32,
    lock: u32,
    retries: u32,
    for_calls: bool,
    for_messages: bool,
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
    /// Both cards work at the same time
    second_modem: bool,
    /// The second card is in another slot of the only modem
    second_slot: bool,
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
            wait_for("the modem", || !phone.sims().is_empty());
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
                    modem: 1,
                    state: 3,
                    number: "+905550000000".into(),
                    text: "kapalıyken geldi".into(),
                };
                server.at(MESSAGE, sms).await?;
                waiting.push(path(MESSAGE));
            }
            let messaging = FakeMessaging {
                log: log.clone(),
                modem: 1,
                waiting,
            };
            server.at(MODEM, messaging).await?;
            server.at(MODEM, FakeRadio).await?;
            server
                .at(MODEM, FakeBroadcasts(log.clone(), Vec::new()))
                .await?;
            server
                .at(MODEM, FakeUssd(log.clone(), 1, 1, String::new()))
                .await?;
            server.at(MODEM, FakeVoice(log.clone(), 1, true)).await?;
            let sim = |iccid| FakeSim {
                log: log.clone(),
                iccid,
            };
            server.at(SIM, sim("8990A")).await?;
            if setup.second_modem || setup.second_slot {
                server.at(SIM_2, sim("8990B")).await?;
            }
            let modem = FakeModem {
                log: log.clone(),
                state: if setup.disabled { 3 } else { 8 },
                lock: 1,
                sim: SIM,
                slots: if setup.second_slot {
                    vec![SIM, SIM_2]
                } else {
                    Vec::new()
                },
                primary: u32::from(setup.second_slot),
            };
            server.at(MODEM, modem).await?;
        }
        if setup.second_modem {
            let messaging = FakeMessaging {
                log: log.clone(),
                modem: 2,
                waiting: Vec::new(),
            };
            server.at(MODEM_2, messaging).await?;
            server.at(MODEM_2, FakeRadio).await?;
            server
                .at(MODEM_2, FakeUssd(log.clone(), 2, 1, String::new()))
                .await?;
            server.at(MODEM_2, FakeVoice(log.clone(), 2, false)).await?;
            let modem = FakeModem {
                log: log.clone(),
                state: 8,
                lock: 1,
                sim: SIM_2,
                slots: Vec::new(),
                primary: 0,
            };
            server.at(MODEM_2, modem).await?;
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

    fn sims(&self) -> Vec<Sim> {
        let reply = self.call("Sims", &()).unwrap();
        reply.body().deserialize().unwrap()
    }

    fn current(&self) -> (String, String, String, bool, u32, String) {
        let reply = self.call("CurrentCall", &()).unwrap();
        reply.body().deserialize().unwrap()
    }

    /// State and number of the current call and of the one behind it
    fn both(&self) -> [(String, String); 2] {
        ["CurrentCall", "OtherCall"].map(|method| {
            let reply = self.call(method, &()).unwrap();
            let body = reply.body();
            let call: (String, String, String, bool, u32, String) = body.deserialize().unwrap();
            (call.0, call.1)
        })
    }

    fn wait_both(&self, current: (&str, &str), other: (&str, &str)) {
        let expected = [current, other].map(|(a, b)| (a.to_string(), b.to_string()));
        wait_for(&format!("{expected:?}"), || self.both() == expected);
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
        self.ring_on(MODEM, number);
    }

    fn ring_on(&self, modem: &str, number: &str) {
        self.announce_call(modem, number);
        wait_for("ringing", || self.current().0 == "incoming");
    }

    fn announce_call(&self, modem: &str, number: &str) {
        self.announce(CALL, modem, number, 3);
    }

    fn announce(&self, path: &'static str, modem: &str, number: &str, state: i32) {
        let call = FakeCall {
            log: self.log.clone(),
            modem: 1 + u32::from(modem == MODEM_2),
            state,
            direction: 1,
            number: number.into(),
        };
        block_on(async {
            self.fake.object_server().at(path, call).await?;
            let emitter = SignalEmitter::new(&self.fake, modem)?;
            FakeVoice::call_added(&emitter, ObjectPath::try_from(path)?).await
        })
        .unwrap();
    }

    /// The modem learns the number of a call that it has already announced.
    fn number_arrives(&self, number: &str) {
        block_on(async {
            let server = self.fake.object_server();
            let call = server.interface::<_, FakeCall>(CALL).await?;
            let mut content = call.get_mut().await;
            content.number = number.into();
            content.number_changed(call.signal_emitter()).await
        })
        .unwrap();
    }

    fn message_arrives(&self, number: &str, text: &str) {
        let sms = FakeSms {
            log: self.log.clone(),
            modem: 1,
            state: 3,
            number: number.into(),
            text: text.into(),
        };
        block_on(async {
            self.fake.object_server().at(MESSAGE, sms).await?;
            let emitter = SignalEmitter::new(&self.fake, MODEM)?;
            FakeMessaging::added(&emitter, ObjectPath::try_from(MESSAGE)?, true).await
        })
        .unwrap();
    }

    fn warning_arrives(&self, state: u32, channel: u32, code: u32, text: &str) {
        let warning = FakeCbm {
            state,
            channel,
            code,
            text: text.into(),
        };
        block_on(async {
            self.fake.object_server().at(WARNING, warning).await?;
            let emitter = SignalEmitter::new(&self.fake, MODEM)?;
            FakeBroadcasts::added(&emitter, ObjectPath::try_from(WARNING)?).await
        })
        .unwrap();
    }

    fn count(&self, line: &str) -> usize {
        let log = self.log.lock().unwrap();
        log.iter().filter(|noted| *noted == line).count()
    }

    fn sim_waits_for(&self, lock: u32) {
        block_on(async {
            let server = self.fake.object_server();
            let modem = server.interface::<_, FakeModem>(MODEM).await.unwrap();
            modem.get_mut().await.lock = lock;
        });
    }

    fn logged_start(&self, start: &str) -> bool {
        self.log
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with(start))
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
    assert!(phone.logged("start 05550000000 on 1"));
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
    assert!(position("enable true").unwrap() < position("start 112 on 1").unwrap());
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
    phone.wait_logged("delete message on 1");
    phone.wait_logged("notify 0555 000 00 00: kapalıyken geldi");
    phone.wait_logged("feedback message-new-sms -1");

    // A long message: the parts arrive one by one
    let partial = FakeSms {
        log: phone.log.clone(),
        modem: 1,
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
        .call("SendMessage", &("0555 000 00 00", "Merhaba ığş", ""))
        .unwrap();
    assert!(phone.logged("send 05550000000 Merhaba ığş on 1"));
    phone.wait_logged("delete message on 1");
    let sent = &history::conversations(&phone.dir).unwrap()[0].messages[0];
    assert!(sent.outgoing && sent.read);
    let refused = phone.call("SendMessage", &("05550000000", "fail", ""));
    assert_eq!(refused.unwrap_err(), "Failed");
    let to_name = phone.call("SendMessage", &("BANKA", "x", ""));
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
    let mut expected = Sim {
        id: "8990A".into(),
        name: "SIM 1".into(),
        slot: 1,
        operator: "Test".into(),
        in_use: true,
        state: 8,
        signal: 72,
        lock: 0,
        retries: 0,
        for_calls: true,
        for_messages: true,
    };
    assert_eq!(phone.sims(), [expected.clone()]);
    phone.sim_waits_for(2);
    (expected.lock, expected.retries) = (2, 3);
    assert_eq!(phone.sims(), [expected]);

    let reply = phone.call("RunCode", &("*123#", "")).unwrap();
    let (answer, waits): (String, bool) = reply.body().deserialize().unwrap();
    assert_eq!((answer.as_str(), waits), ("reply to *123# from 1", false));
    assert_eq!(
        phone.call("RunCode", &("112", "")).unwrap_err(),
        "InvalidNumber"
    );

    // An impossible PIN must not cost one of the three attempts
    assert_eq!(
        phone.call("UnlockSim", &("12", "8990A")).unwrap_err(),
        "InvalidNumber"
    );
    assert!(!phone.logged("sim pin 12 8990A"));
    assert_eq!(
        phone.call("UnlockSim", &("0000", "8990A")).unwrap_err(),
        "Failed"
    );
    phone.call("UnlockSim", &("1234", "8990A")).unwrap();
}

#[test]
fn phone_without_a_modem_says_so() {
    let setup = Setup {
        without_modem: true,
        ..Default::default()
    };
    let phone = Phone::start("none", &setup);
    assert!(phone.sims().is_empty());
    assert_eq!(phone.call("Dial", &("112",)).unwrap_err(), "NoModem");
    let sent = phone.call("SendMessage", &("05550000000", "x", ""));
    assert_eq!(sent.unwrap_err(), "NoModem");
}

#[test]
fn two_modems_use_the_card_that_was_chosen() {
    let setup = Setup {
        second_modem: true,
        ..Default::default()
    };
    let phone = Phone::start("dual", &setup);
    let ids = |phone: &Phone| -> Vec<_> { phone.sims().into_iter().map(|s| s.id).collect() };
    assert_eq!(ids(&phone), ["8990A", "8990B"]);

    // Without a choice the first card is used
    phone.call("Dial", &("05550000000",)).unwrap();
    assert!(phone.logged("start 05550000000 on 1"));
    assert_eq!(phone.current().5, "SIM 1");
    phone.call("HangUp", &()).unwrap();
    wait_for("the end", || phone.current().0 == "none");
    phone.wait_logged("delete call");

    phone.call("DialFrom", &("05550000001", "8990B")).unwrap();
    assert!(phone.logged("start 05550000001 on 2"));
    assert_eq!(phone.current().5, "SIM 2");
    phone.call("HangUp", &()).unwrap();
    wait_for("the log", || log_of(&phone.dir).len() == 2);
    let used: Vec<_> = history::calls(&phone.dir)
        .unwrap()
        .into_iter()
        .map(|call| call.sim)
        .collect();
    assert_eq!(used, ["8990B", "8990A"]);

    let wrong = phone.call("DialFrom", &("05550000002", "8990C"));
    assert_eq!(wrong.unwrap_err(), "NoSim");
    let wrong = phone.call("SendMessage", &("05550000002", "x", "8990C"));
    assert_eq!(wrong.unwrap_err(), "NoSim");
    assert!(!phone.logged("start 05550000002 on 1"));

    // Calls and messages have their own default, and a name replaces the number
    phone.call("SetSimName", &("8990B", "İş")).unwrap();
    phone.call("SetDefaultSim", &("messages", "8990B")).unwrap();
    let sims = phone.sims();
    assert_eq!((sims[0].for_calls, sims[0].for_messages), (true, false));
    assert_eq!((sims[1].for_calls, sims[1].for_messages), (false, true));
    assert_eq!(sims[1].name, "İş");
    phone
        .call("SendMessage", &("05550000000", "Selam", ""))
        .unwrap();
    assert!(phone.logged("send 05550000000 Selam on 2"));
    phone.wait_logged("delete message on 2");
    let sent = &history::conversations(&phone.dir).unwrap()[0].messages[0];
    assert_eq!(sent.sim, "8990B");

    let reply = phone.call("RunCode", &("*123#", "8990B")).unwrap();
    let (answer, _): (String, bool) = reply.body().deserialize().unwrap();
    assert_eq!(answer, "reply to *123# from 2");
    phone.call("UnlockSim", &("1234", "8990B")).unwrap();
    assert!(phone.logged("sim pin 1234 8990B"));
}

#[test]
fn incoming_calls_and_messages_say_which_card_they_reached() {
    let setup = Setup {
        second_modem: true,
        ..Default::default()
    };
    let phone = Phone::start("dual-in", &setup);
    phone.ring_on(MODEM_2, "+905550000000");
    assert_eq!(phone.current().5, "SIM 2");
    phone.network_sets(7);
    phone.wait_logged("notify Cevapsız arama: 0555 000 00 00 · SIM 2");
    assert_eq!(history::calls(&phone.dir).unwrap()[0].sim, "8990B");

    let sms = FakeSms {
        log: phone.log.clone(),
        modem: 2,
        state: 3,
        number: "BANKA".into(),
        text: "kod".into(),
    };
    block_on(async {
        phone.fake.object_server().at(MESSAGE, sms).await?;
        let emitter = SignalEmitter::new(&phone.fake, MODEM_2)?;
        FakeMessaging::added(&emitter, ObjectPath::try_from(MESSAGE)?, true).await
    })
    .unwrap();
    phone.wait_logged("notify BANKA · SIM 2: kod");
    // Deleted from the modem it is on, not from the first one
    assert!(phone.logged("delete message on 2"));
    let stored = &history::conversations(&phone.dir).unwrap()[0].messages[0];
    assert_eq!(stored.sim, "8990B");
}

#[test]
fn emergency_call_tries_the_other_modem() {
    let setup = Setup {
        second_modem: true,
        ..Default::default()
    };
    let phone = Phone::start("dual-155", &setup);
    // The first modem refuses this number
    phone.call("Dial", &("155",)).unwrap();
    assert!(phone.logged("start 155 on 1"));
    assert!(phone.logged("start 155 on 2"));
    assert_eq!(phone.current().0, "dialing");
    phone.log.lock().unwrap().clear();
    phone.call("HangUp", &()).unwrap();
    phone.wait_logged("delete call");

    // The modem with service goes first
    block_on(async {
        let server = phone.fake.object_server();
        let modem = server.interface::<_, FakeModem>(MODEM).await.unwrap();
        modem.get_mut().await.state = 3;
    });
    phone.call("Dial", &("112",)).unwrap();
    assert!(phone.logged("start 112 on 2"));
    assert!(!phone.logged("start 112 on 1"));
}

#[test]
fn one_modem_with_two_slots_switches_between_the_cards() {
    let setup = Setup {
        second_slot: true,
        ..Default::default()
    };
    let phone = Phone::start("slots", &setup);
    let in_use = || -> Vec<_> { phone.sims().iter().map(|sim| sim.in_use).collect() };
    assert_eq!(in_use(), [true, false]);
    let refused = phone.call("DialFrom", &("05550000000", "8990B"));
    assert_eq!(refused.unwrap_err(), "NoSim");

    phone.call("Dial", &("05550000000",)).unwrap();
    // Only one card works, so there is nothing to tell apart
    assert_eq!(phone.current().5, "");
    assert_eq!(phone.call("UseSim", &("8990B",)).unwrap_err(), "Busy");
    phone.call("HangUp", &()).unwrap();
    wait_for("the end", || phone.current().0 == "none");

    phone.call("UseSim", &("8990B",)).unwrap();
    assert!(phone.logged("slot 2"));
    assert_eq!(in_use(), [false, true]);
    phone
        .call("SendMessage", &("05550000000", "x", ""))
        .unwrap();
    let sent = &history::conversations(&phone.dir).unwrap()[0].messages[0];
    assert_eq!(sent.sim, "8990B");
}

/// What a modem does after its slot was switched, or after a crash
#[test]
fn a_restarted_modem_is_used_under_its_new_path() {
    let phone = Phone::start("restart", &Setup::default());
    phone.call("Dial", &("05550000000",)).unwrap();
    block_on(async {
        let server = phone.fake.object_server();
        server.remove::<FakeMessaging, _>(MODEM).await?;
        server.remove::<FakeRadio, _>(MODEM).await?;
        server.remove::<FakeUssd, _>(MODEM).await?;
        server.remove::<FakeVoice, _>(MODEM).await?;
        server.remove::<FakeModem, _>(MODEM).await
    })
    .unwrap();
    wait_for("the lost call", || phone.current().0 == "none");
    wait_for("the log", || log_of(&phone.dir).len() == 1);
    assert!(phone.sims().is_empty());
    let refused = phone.call("SendMessage", &("05550000000", "x", ""));
    assert_eq!(refused.unwrap_err(), "NoModem");

    block_on(async {
        let server = phone.fake.object_server();
        let messaging = FakeMessaging {
            log: phone.log.clone(),
            modem: 2,
            waiting: Vec::new(),
        };
        server.at(MODEM_2, messaging).await?;
        let modem = FakeModem {
            log: phone.log.clone(),
            state: 3,
            lock: 1,
            sim: SIM,
            slots: Vec::new(),
            primary: 0,
        };
        server.at(MODEM_2, modem).await
    })
    .unwrap();
    phone.wait_logged("enable true");
    phone
        .call("SendMessage", &("05550000000", "x", ""))
        .unwrap();
    assert!(phone.logged("send 05550000000 x on 2"));
}

const BLOCKED_NUMBER: &str = "+905550000000";

#[test]
fn a_blocked_call_ends_without_ringing() {
    let setup = Setup {
        contacts: "BEGIN:VCARD\nFN:Örnek Kurum\nTEL:0850 000 00 01\nEND:VCARD\n",
        ..Default::default()
    };
    let phone = Phone::start("block", &setup);
    phone.call("Block", &("0555 000 00 00",)).unwrap();
    phone.call("Block", &("0850*",)).unwrap();
    assert_eq!(phone.call("Block", &("112",)).unwrap_err(), "InvalidNumber");

    for number in [BLOCKED_NUMBER, "08500000000"] {
        phone.log.lock().unwrap().clear();
        phone.announce_call(MODEM, number);
        phone.wait_logged("hangup");
        phone.wait_logged("delete call");
    }
    let expected = [
        (CallKind::Blocked, "08500000000".to_string()),
        (CallKind::Blocked, BLOCKED_NUMBER.to_string()),
    ];
    wait_for("the log", || log_of(&phone.dir) == expected);
    assert_eq!(phone.current().0, "none");
    assert_eq!(phone.opened(), "");
    assert!(!phone.logged_start("feedback") && !phone.logged_start("notify"));

    // A contact is reachable although its number starts like the blocked ones
    phone.log.lock().unwrap().clear();
    phone.ring("08500000001");
    phone.network_sets(7);
    phone.wait_logged("delete call");
    phone.wait_logged("notify Cevapsız arama: Örnek Kurum");

    phone.call("Unblock", &(BLOCKED_NUMBER,)).unwrap();
    phone.ring(BLOCKED_NUMBER);
}

#[test]
fn a_number_that_comes_late_is_still_screened() {
    let phone = Phone::start("block-late", &Setup::default());
    phone.call("Block", &(BLOCKED_NUMBER,)).unwrap();
    phone.ring("");
    phone.wait_logged("feedback phone-incoming-call 0");
    phone.number_arrives(BLOCKED_NUMBER);
    phone.wait_logged("end feedback 5");
    phone.wait_logged("delete call");
    wait_for("the log", || log_of(&phone.dir).len() == 1);
    assert_eq!(log_of(&phone.dir)[0].0, CallKind::Blocked);

    // Hidden calls are blocked too: this one only looks hidden at first
    phone.call("BlockHidden", &(true,)).unwrap();
    phone.announce_call(MODEM, "");
    phone.number_arrives("+905550000001");
    wait_for("ringing", || phone.current().0 == "incoming");
    assert_eq!(phone.current().1, "+905550000001");
    phone.log.lock().unwrap().clear();
    phone.call("HangUp", &()).unwrap();
    phone.wait_logged("delete call");

    phone.log.lock().unwrap().clear();
    phone.announce_call(MODEM, "");
    phone.wait_logged("delete call");
    wait_for("the log", || log_of(&phone.dir).len() == 3);
    assert_eq!(log_of(&phone.dir)[0], (CallKind::Blocked, String::new()));
    assert!(!phone.logged_start("feedback"));
}

#[test]
fn nobody_is_blocked_after_an_emergency_call() {
    let phone = Phone::start("block-112", &Setup::default());
    phone.call("Block", &(BLOCKED_NUMBER,)).unwrap();
    phone.call("BlockHidden", &(true,)).unwrap();
    phone.call("Dial", &("112",)).unwrap();
    phone.call("HangUp", &()).unwrap();
    phone.wait_logged("delete call");
    phone.log.lock().unwrap().clear();
    phone.ring(BLOCKED_NUMBER);
    phone.call("HangUp", &()).unwrap();
    phone.wait_logged("delete call");
    phone.ring("");
}

#[test]
fn a_blocked_message_is_kept_but_stays_silent() {
    let phone = Phone::start("block-sms", &Setup::default());
    phone.call("Block", &("REKLAM",)).unwrap();
    phone.message_arrives("REKLAM", "indirim");
    phone.wait_logged("delete message on 1");
    let kept = &history::conversations(&phone.dir).unwrap()[0];
    assert_eq!(
        (kept.messages[0].text.as_str(), kept.unread),
        ("indirim", 0)
    );

    phone.message_arrives("BANKA", "kod");
    phone.wait_logged("notify BANKA: kod");
    assert!(!phone.logged_start("notify REKLAM"));
}

#[test]
fn warnings_of_the_network_are_shown_once_and_heard_in_silence() {
    let phone = Phone::start("warning", &Setup::default());
    wait_for("the channels", || phone.logged("channels [(4370, 4379)]"));
    let gone = |times| {
        wait_for("the end", || phone.count("delete warning") == times);
    };

    // The parts of a long warning arrive one by one
    phone.warning_arrives(1, 4370, 7, "");
    std::thread::sleep(Duration::from_millis(200));
    assert!(!phone.logged("delete warning"));
    block_on(async {
        let server = phone.fake.object_server();
        let warning = server.interface::<_, FakeCbm>(WARNING).await?;
        let mut facts = warning.get_mut().await;
        (facts.state, facts.text) = (2, "Deprem".into());
        facts.state_changed(warning.signal_emitter()).await
    })
    .unwrap();
    gone(1);
    assert_eq!(phone.count("full screen Acil durum uyarısı: Deprem"), 1);
    assert_eq!(phone.count("loud alarm-clock-elapsed 10"), 1);

    // Repeated by the network, then a new one with the same words
    phone.warning_arrives(2, 4370, 7, "Deprem");
    gone(2);
    assert_eq!(phone.count("full screen Acil durum uyarısı: Deprem"), 1);
    phone.warning_arrives(2, 4370, 8, "Deprem");
    gone(3);
    assert_eq!(phone.count("full screen Acil durum uyarısı: Deprem"), 2);
    assert_eq!(phone.count("loud alarm-clock-elapsed 10"), 2);

    phone.warning_arrives(2, 4379, 1, "Kayıp");
    gone(4);
    assert!(phone.logged("urgent Kayıp kişi uyarısı: Kayıp"));
    assert_eq!(phone.count("loud alarm-clock-elapsed 10"), 2);
    // Not a warning
    phone.warning_arrives(2, 50, 1, "Hava");
    gone(5);

    let list = history::conversations(&phone.dir).unwrap();
    let stored: usize = list.iter().map(|kept| kept.messages.len()).sum();
    assert_eq!((list.len(), stored), (2, 3));
}

#[test]
fn a_backup_joins_the_messages() {
    let phone = Phone::start("import", &Setup::default());
    phone.message_arrives("+905550000000", "yeni");
    wait_for("the message", || {
        !history::messages(&phone.dir).unwrap().is_empty()
    });
    let backup = vec![
        (5_u64, false, true, "0555 000 00 00", "eski"),
        (6, true, true, "0555 000 00 00", "yanıt"),
    ];
    for expected in [2_u32, 0] {
        let reply = phone.call("ImportMessages", &(&backup,)).unwrap();
        assert_eq!(reply.body().deserialize::<u32>().unwrap(), expected);
    }
    let list = history::conversations(&phone.dir).unwrap();
    assert_eq!(
        (list.len(), list[0].messages.len(), list[0].unread),
        (1, 3, 1)
    );
}

#[test]
fn the_operator_can_speak_first() {
    let phone = Phone::start("operator", &Setup::default());
    let says = |text: &str, waits: bool| {
        block_on(async {
            let server = phone.fake.object_server();
            let ussd = server.interface::<_, FakeUssd>(MODEM).await?;
            let mut facts = ussd.get_mut().await;
            (facts.2, facts.3) = (if waits { 3 } else { 1 }, text.into());
            if waits {
                facts.network_request_changed(ussd.signal_emitter()).await
            } else {
                facts
                    .network_notification_changed(ussd.signal_emitter())
                    .await
            }
        })
        .unwrap();
        phone.wait_logged(&format!("notify Operatör mesajı: {text}"));
    };
    let said = || -> (String, bool, String) {
        let reply = phone.call("OperatorText", &()).unwrap();
        reply.body().deserialize().unwrap()
    };
    assert_eq!(said().0, "");
    says("Paketiniz bitti", false);
    assert_eq!(said(), ("Paketiniz bitti".into(), false, "8990A".into()));
    says("1 Yenile", true);
    assert_eq!(said(), ("1 Yenile".into(), true, "8990A".into()));

    block_on(async {
        let emitter = SignalEmitter::new(&phone.fake, "/org/freedesktop/Notifications")?;
        FakeNotifications::action_invoked(&emitter, 41, "default").await
    })
    .unwrap();
    wait_for("the text", || phone.opened() == "--operator-text\n");
    let reply = phone.call("AnswerCode", &("1", "8990A")).unwrap();
    let (answer, waits): (String, bool) = reply.body().deserialize().unwrap();
    assert_eq!((answer.as_str(), waits), ("reply to 1", false));
    assert_eq!(said().0, "");
}

#[test]
fn an_operator_menu_can_be_answered() {
    let phone = Phone::start("menu", &Setup::default());
    let ask = |method: &str, text: &str| -> Result<(String, bool), String> {
        let reply = phone.call(method, &(text, ""))?;
        Ok(reply.body().deserialize().unwrap())
    };
    assert_eq!(ask("AnswerCode", "1").unwrap_err(), "Failed");
    assert!(ask("RunCode", "*100#").unwrap().1);
    assert_eq!(ask("AnswerCode", "").unwrap_err(), "Failed");
    assert_eq!(ask("AnswerCode", "2").unwrap(), ("reply to 2".into(), true));
    assert_eq!(
        ask("AnswerCode", "1").unwrap(),
        ("reply to 1".into(), false)
    );
    assert!(!phone.logged("cancel code"));

    // A menu that was left open does not block the next code
    assert!(ask("RunCode", "*100#").unwrap().1);
    assert!(!ask("RunCode", "*123#").unwrap().1);
    assert!(phone.logged("cancel code"));
    assert!(ask("RunCode", "*100#").unwrap().1);
    phone.call("CancelCode", &("",)).unwrap();
    assert_eq!(ask("AnswerCode", "1").unwrap_err(), "Failed");
}

#[test]
fn call_waiting_is_set_for_each_card() {
    let setup = Setup {
        second_modem: true,
        ..Default::default()
    };
    let phone = Phone::start("waiting-set", &setup);
    let on = |sim: &str| -> bool {
        let reply = phone.call("CallWaiting", &(sim,)).unwrap();
        reply.body().deserialize().unwrap()
    };
    assert!(on("8990A"));
    assert!(!on("8990B"));
    phone.call("SetCallWaiting", &(false, "8990A")).unwrap();
    assert!(!on("8990A"));
    let refused = phone.call("SetCallWaiting", &(true, "8990B"));
    assert_eq!(refused.unwrap_err(), "Failed");
    assert!(!on("8990B"));
    assert_eq!(phone.call("CallWaiting", &("8990C",)).unwrap_err(), "NoSim");
}

#[test]
fn ready_messages_can_be_changed() {
    let phone = Phone::start("ready", &Setup::default());
    let texts = || -> Vec<String> {
        let reply = phone.call("ReadyMessages", &()).unwrap();
        reply.body().deserialize().unwrap()
    };
    assert_eq!(texts()[1], "Yoldayım.");
    let set = |index: u32, text: &str| phone.call("SetReadyMessage", &(index, text)).map(drop);
    set(1, "Dersteyim.").unwrap();
    assert_eq!(texts()[1], "Dersteyim.");
    assert_eq!(set(4, "x").unwrap_err(), "Failed");
    assert_eq!(set(1, &"x".repeat(101)).unwrap_err(), "Failed");
    set(1, "").unwrap();
    assert_eq!(texts()[1], "Yoldayım.");
}

#[test]
fn a_puk_is_only_sent_when_the_card_asks_for_it() {
    let phone = Phone::start("puk", &Setup::default());
    let reset = |puk: &str, pin: &str| phone.call("ResetSimPin", &(puk, pin, "8990A"));
    phone.sim_waits_for(2);
    assert_eq!(reset("12345678", "4321").unwrap_err(), "Failed");

    phone.sim_waits_for(4);
    let sim = &phone.sims()[0];
    assert_eq!((sim.lock, sim.retries), (4, 10));
    for (puk, pin) in [("1234567", "4321"), ("1234567a", "4321"), ("12345678", "1")] {
        assert_eq!(reset(puk, pin).unwrap_err(), "InvalidNumber");
    }
    assert!(!phone.logged_start("sim puk"));
    assert_eq!(reset("00000000", "4321").unwrap_err(), "Failed");
    reset("12345678", "4321").unwrap();
    assert!(phone.logged("sim puk 12345678 4321 8990A"));

    // The second PIN does not keep anyone from calling
    for lock in [3, 5] {
        phone.sim_waits_for(lock);
        assert_eq!(phone.sims()[0].lock, 0);
    }
}

#[test]
fn a_call_can_be_declined_with_a_message() {
    let setup = Setup {
        second_modem: true,
        ..Default::default()
    };
    let phone = Phone::start("decline", &setup);
    let decline = |text: &str| phone.call("DeclineWith", &(text,));
    assert_eq!(decline("Sonra ararım").unwrap_err(), "NoCall");

    phone.ring_on(MODEM_2, "+905550000000");
    assert_eq!(decline("").unwrap_err(), "Failed");
    assert_eq!(phone.current().0, "incoming");
    decline("Sonra ararım").unwrap();
    // From the card that was called, although the other one is the usual one
    assert!(phone.logged("send +905550000000 Sonra ararım on 2"));
    phone.wait_logged("delete call");
    wait_for("the log", || log_of(&phone.dir).len() == 1);
    assert_eq!(log_of(&phone.dir)[0].0, CallKind::Incoming);
    let sent = &history::conversations(&phone.dir).unwrap()[0].messages[0];
    assert!(sent.outgoing && sent.sim == "8990B");
    assert!(!phone.logged_start("notify"));

    phone.log.lock().unwrap().clear();
    phone.ring("+905550000000");
    assert_eq!(decline("fail").unwrap_err(), "Failed");
    phone.wait_logged("notify Mesaj gönderilemedi: 0555 000 00 00");
    phone.wait_logged("delete call");

    // Nobody to write to: the call goes on ringing
    for number in ["", "112"] {
        phone.log.lock().unwrap().clear();
        phone.ring(number);
        assert_eq!(decline("Sonra ararım").unwrap_err(), "InvalidNumber");
        assert!(!phone.logged("hangup"));
        phone.call("HangUp", &()).unwrap();
        phone.wait_logged("delete call");
    }
}

const FIRST: &str = "+905550000000";
const SECOND: &str = "+905550000001";

#[test]
fn a_waiting_call_is_answered_while_the_first_one_is_held() {
    let phone = Phone::start("waiting", &Setup::default());
    phone.ring(FIRST);
    phone.call("Answer", &()).unwrap();
    phone.wait_both(("active", FIRST), ("none", ""));
    phone.wait_logged("end feedback 5");
    phone.log.lock().unwrap().clear();

    phone.announce(CALL_2, MODEM, SECOND, 6);
    phone.wait_both(("incoming", SECOND), ("active", FIRST));
    // A short sign instead of the ring tone
    phone.wait_logged("feedback message-new-instant -1");
    assert!(!phone.logged("feedback phone-incoming-call 0"));
    assert_eq!(phone.call("SwitchCalls", &()).unwrap_err(), "Busy");

    phone.call("Answer", &()).unwrap();
    phone.wait_both(("active", SECOND), ("held", FIRST));
    assert!(!phone.logged("accept"));
    phone.call("SwitchCalls", &()).unwrap();
    phone.wait_both(("active", FIRST), ("held", SECOND));
    phone.call("HangUp", &()).unwrap();
    phone.wait_both(("held", SECOND), ("none", ""));
    phone.call("SwitchCalls", &()).unwrap();
    phone.wait_both(("active", SECOND), ("none", ""));
}

#[test]
fn declining_a_waiting_call_keeps_the_first_one() {
    let phone = Phone::start("wait-decline", &Setup::default());
    phone.ring(FIRST);
    phone.call("Answer", &()).unwrap();
    phone.wait_both(("active", FIRST), ("none", ""));
    phone.announce(CALL_2, MODEM, SECOND, 6);
    phone.wait_both(("incoming", SECOND), ("active", FIRST));
    phone.call("HangUp", &()).unwrap();
    phone.wait_both(("active", FIRST), ("none", ""));
    wait_for("the log", || {
        log_of(&phone.dir) == [(CallKind::Incoming, SECOND.to_string())]
    });
}

#[test]
fn calls_on_two_cards_take_turns() {
    let setup = Setup {
        second_modem: true,
        ..Default::default()
    };
    let phone = Phone::start("wait-cards", &setup);
    phone.ring(FIRST);
    phone.call("Answer", &()).unwrap();
    phone.wait_both(("active", FIRST), ("none", ""));
    phone.log.lock().unwrap().clear();
    phone.announce(CALL_2, MODEM_2, SECOND, 3);
    phone.wait_both(("incoming", SECOND), ("active", FIRST));
    phone.call("Answer", &()).unwrap();
    phone.wait_both(("active", SECOND), ("held", FIRST));
    // The first call is silent before the second one can hear it
    let log = phone.log.lock().unwrap().clone();
    let position = |entry: &str| log.iter().position(|line| line == entry).unwrap();
    assert!(position("hold and accept on 1") < position("accept"));

    phone.log.lock().unwrap().clear();
    phone.call("SwitchCalls", &()).unwrap();
    phone.wait_both(("active", FIRST), ("held", SECOND));
    let log = phone.log.lock().unwrap().clone();
    let position = |entry: &str| log.iter().position(|line| line == entry).unwrap();
    assert!(position("hold and accept on 2") < position("hold and accept on 1"));
}

#[test]
fn nothing_covers_or_holds_an_emergency_call() {
    let phone = Phone::start("wait-112", &Setup::default());
    phone.call("Dial", &("112",)).unwrap();
    phone.network_sets(4);
    phone.wait_both(("active", "112"), ("none", ""));
    assert_eq!(phone.call("SwitchCalls", &()).unwrap_err(), "Busy");
    phone.announce(CALL_2, MODEM, SECOND, 6);
    phone.wait_both(("active", "112"), ("incoming", SECOND));
    assert_eq!(phone.call("Answer", &()).unwrap_err(), "NoCall");
    assert_eq!(phone.call("SwitchCalls", &()).unwrap_err(), "Busy");
    assert!(!phone.logged_start("hold and accept"));
}

#[test]
fn a_second_number_is_called_while_the_first_call_is_held() {
    let phone = Phone::start("wait-dial", &Setup::default());
    phone.ring(FIRST);
    assert_eq!(phone.call("Dial", &(SECOND,)).unwrap_err(), "Busy");
    phone.call("Answer", &()).unwrap();
    phone.wait_both(("active", FIRST), ("none", ""));

    // Nobody stays on hold for a call that could not be made
    assert_eq!(phone.call("Dial", &("05559999999",)).unwrap_err(), "Failed");
    phone.wait_both(("active", FIRST), ("none", ""));

    phone.log.lock().unwrap().clear();
    phone.call("Dial", &(SECOND,)).unwrap();
    phone.wait_both(("dialing", SECOND), ("held", FIRST));
    let log = phone.log.lock().unwrap().clone();
    let position = |start: &str| log.iter().position(|line| line.starts_with(start)).unwrap();
    assert!(position("hold and accept on 1") < position("start"));
    assert_eq!(phone.call("Dial", &(FIRST,)).unwrap_err(), "Busy");
    phone.call("HangUp", &()).unwrap();
    phone.wait_both(("held", FIRST), ("none", ""));
    phone.call("Dial", &(SECOND,)).unwrap();
    phone.wait_both(("dialing", SECOND), ("held", FIRST));
}

#[test]
fn a_new_call_replaces_the_window_of_the_first_one() {
    let phone = Phone::start("wait-window", &Setup::default());
    let app = phone.dir.join("phone-app");
    let windows = phone.dir.join("windows");
    let script = format!(
        "#!/bin/sh\necho $$ >> {}\nexec sleep 60\n",
        windows.display()
    );
    std::fs::write(&app, script).unwrap();
    let alive = || {
        let known = std::fs::read_to_string(&windows).unwrap_or_default();
        let runs = |id: &&str| Path::new("/proc").join(id).exists();
        (known.lines().count(), known.lines().filter(runs).count())
    };
    phone.ring(FIRST);
    wait_for("the first window", || alive() == (1, 1));
    phone.call("Answer", &()).unwrap();
    phone.announce(CALL_2, MODEM, SECOND, 6);
    wait_for("the second window alone", || alive() == (2, 1));
    let last = std::fs::read_to_string(&windows).unwrap();
    let last = last.lines().last().unwrap();
    assert!(Path::new("/proc").join(last).exists());
    let _ = Command::new("kill").arg(last).status();
}
