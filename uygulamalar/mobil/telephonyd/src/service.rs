use std::collections::{HashMap, HashSet};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use futures_lite::{future, StreamExt};
use mobil_core::history::{self, CallKind, Message as TextMessage};
use mobil_core::phone::{self, Dial};
use mobil_core::telephony::{CallState, SERVICE_NAME, SERVICE_PATH};
use mobil_core::{contacts, history::Call as LoggedCall};
use zbus::message::Type;
use zbus::zvariant::{DynamicType, OwnedObjectPath, Value};
use zbus::{Connection, MatchRule, Message, MessageStream};

use crate::modem::{self, Phase};
use crate::Config;

const APP_ID: &str = "io.github.arke0nexus.mobil.Phone";
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
const FEEDBACK: &str = "org.sigxcpu.Feedback";
const FEEDBACK_PATH: &str = "/org/sigxcpu/Feedback";
/// GSM limit for a long message; also bounds what one call can write to disk
const MAX_TEXT: usize = 10 * 153;

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "io.github.arke0nexus.mobil.Telephony.Error")]
enum Error {
    #[zbus(error)]
    ZBus(zbus::Error),
    NoModem(String),
    InvalidNumber(String),
    /// Another call is in progress
    Busy(String),
    NoCall(String),
    Failed(String),
}

type Result<T> = std::result::Result<T, Error>;

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Failed(error.to_string())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// (state, number, name, incoming, seconds since the answer)
#[derive(serde::Serialize, zbus::zvariant::Type)]
struct CurrentCall(String, String, String, bool, u32);

impl Default for CurrentCall {
    fn default() -> Self {
        let none = CallState::None.as_str().into();
        Self(none, String::new(), String::new(), false, 0)
    }
}

struct Call {
    path: OwnedObjectPath,
    number: String,
    incoming: bool,
    phase: Phase,
    begun: u64,
    answered: Option<Instant>,
    declined: bool,
}

impl Call {
    fn seconds(&self) -> u32 {
        self.answered.map_or(0, |since| {
            u32::try_from(since.elapsed().as_secs()).unwrap_or(u32::MAX)
        })
    }
}

#[derive(Default)]
struct State {
    modem: Option<OwnedObjectPath>,
    /// Oldest first; the first one is shown
    calls: Vec<Call>,
    /// Feedback id of the ring tone
    ring: Option<u32>,
    /// Being stored, or stored but not deleted because the modem refused
    messages: HashSet<OwnedObjectPath>,
    /// Notification id to conversation; "" stands for the call log
    notifications: HashMap<u32, String>,
}

struct Telephony {
    /// Separate from the connection that receives signals: a full signal queue
    /// would otherwise hold back the replies the signal handler waits for
    system: Connection,
    session: Connection,
    config: Config,
    state: Mutex<State>,
}

impl Telephony {
    /// Never held across an await.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn modem(&self) -> Result<OwnedObjectPath> {
        self.state()
            .modem
            .clone()
            .ok_or_else(|| Error::NoModem("no modem found".into()))
    }

    fn say(&self, english: &'static str, turkish: &'static str) -> &'static str {
        if self.config.turkish {
            turkish
        } else {
            english
        }
    }

    async fn emit<B>(&self, signal: &str, body: &B)
    where
        B: serde::Serialize + DynamicType,
    {
        let sent = self
            .session
            .emit_signal(None::<&str>, SERVICE_PATH, SERVICE_NAME, signal, body)
            .await;
        if let Err(error) = sent {
            eprintln!("{signal} not sent: {error}");
        }
    }

    /// The call to show. The name is empty when there is no call.
    fn current(&self) -> CurrentCall {
        let (state, number, incoming, seconds) = {
            let state = self.state();
            let Some(call) = state.calls.first() else {
                return CurrentCall::default();
            };
            let shown = match call.phase {
                Phase::Dialing => CallState::Dialing,
                Phase::Alerting => CallState::Alerting,
                Phase::Incoming => CallState::Incoming,
                Phase::Active => CallState::Active,
                Phase::Held => CallState::Held,
                Phase::Ended => CallState::None,
            };
            (shown, call.number.clone(), call.incoming, call.seconds())
        };
        let name = self.caller_name(&number);
        CurrentCall(state.as_str().into(), number, name, incoming, seconds)
    }

    /// Tells the apps about the current call and rings when it has to.
    async fn publish_call(&self) {
        let current = self.current();
        let rings = current.0 == CallState::Incoming.as_str();
        self.emit("CallChanged", &current).await;
        let ring = self.state().ring;
        match (rings, ring) {
            (true, None) => {
                // Timeout 0 repeats until it is ended
                let id = self.feedback("phone-incoming-call", 0).await;
                self.state().ring = id;
            }
            (false, Some(id)) => {
                self.state().ring = None;
                let _ = self
                    .session
                    .call_method(
                        Some(FEEDBACK),
                        FEEDBACK_PATH,
                        Some(FEEDBACK),
                        "EndFeedback",
                        &(id,),
                    )
                    .await;
            }
            _ => {}
        }
    }

    async fn feedback(&self, event: &str, timeout: i32) -> Option<u32> {
        let hints: HashMap<&str, Value<'_>> = HashMap::new();
        let reply = self
            .session
            .call_method(
                Some(FEEDBACK),
                FEEDBACK_PATH,
                Some(FEEDBACK),
                "TriggerFeedback",
                &(APP_ID, event, hints, timeout),
            )
            .await;
        match reply.and_then(|reply| reply.body().deserialize()) {
            Ok(id) => Some(id),
            Err(error) => {
                eprintln!("no sound or vibration for {event}: {error}");
                None
            }
        }
    }

    /// `target`: conversation to open on tap, or "" for the call log
    async fn notify(&self, title: &str, body: &str, target: &str) {
        let hints = HashMap::from([("desktop-entry", Value::from(APP_ID))]);
        let actions = ["default", self.say("Open", "Aç")];
        let reply = self
            .session
            .call_method(
                Some(NOTIFICATIONS),
                NOTIFICATIONS_PATH,
                Some(NOTIFICATIONS),
                "Notify",
                &(
                    self.say("Phone", "Telefon"),
                    0_u32,
                    APP_ID,
                    title,
                    body,
                    &actions[..],
                    hints,
                    -1_i32,
                ),
            )
            .await;
        match reply.and_then(|reply| reply.body().deserialize::<u32>()) {
            Ok(id) => {
                self.state().notifications.insert(id, target.to_string());
            }
            Err(error) => eprintln!("notification not shown: {error}"),
        }
    }

    async fn close_notifications(&self, target: &str) {
        let ids: Vec<u32> = self
            .state()
            .notifications
            .extract_if(|_, shown| shown == target)
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            let _ = self
                .session
                .call_method(
                    Some(NOTIFICATIONS),
                    NOTIFICATIONS_PATH,
                    Some(NOTIFICATIONS),
                    "CloseNotification",
                    &(id,),
                )
                .await;
        }
    }

    fn open_app(&self, arguments: &[&str]) {
        match Command::new(&self.config.phone_app).args(arguments).spawn() {
            Ok(mut child) => {
                // Collects the exit status, so no zombie stays behind
                std::thread::spawn(move || child.wait());
            }
            Err(error) => eprintln!("phone app not started: {error}"),
        }
    }

    /// The name from the contacts, else the number in its usual spelling.
    fn caller_name(&self, number: &str) -> String {
        if number.is_empty() {
            return self.say("Hidden number", "Gizli numara").into();
        }
        let contacts = contacts::load(&self.config.data_dir).unwrap_or_default();
        contacts::name_of(&contacts, number)
            .map_or_else(|| phone::display(number), ToString::to_string)
    }

    async fn use_modem(&self) {
        let found = modem::find(&self.system).await;
        {
            let mut state = self.state();
            if state.modem == found {
                return;
            }
            state.modem.clone_from(&found);
            state.messages.clear();
        }
        eprintln!("modem: {}", found.as_deref().map_or("none", |path| path));
        let Some(modem) = found else {
            let lost: Vec<_> = self.state().calls.iter().map(|c| c.path.clone()).collect();
            for path in lost {
                self.end_call(&path).await;
            }
            self.emit("NetworkChanged", &()).await;
            return;
        };
        if let Err(error) = modem::enable_if_off(&self.system, &modem).await {
            eprintln!("modem not enabled: {error}");
        }
        self.catch_up(&modem).await;
        self.emit("NetworkChanged", &()).await;
    }

    /// Calls and messages that arrived before this service or the modem was ready.
    async fn catch_up(&self, modem: &OwnedObjectPath) {
        for path in modem::calls(&self.system, modem).await.unwrap_or_default() {
            self.update_call(&path).await;
        }
        let waiting = modem::messages(&self.system, modem).await;
        for path in waiting.unwrap_or_default() {
            self.take_message(&path).await;
        }
    }

    async fn update_call(&self, path: &OwnedObjectPath) {
        let Ok(facts) = modem::call_facts(&self.system, path).await else {
            self.end_call(path).await;
            return;
        };
        if facts.phase == Phase::Ended {
            self.end_call(path).await;
            return;
        }
        let is_new = {
            let mut state = self.state();
            let position = state.calls.iter().position(|call| call.path == *path);
            let index = position.unwrap_or_else(|| {
                state.calls.push(Call {
                    path: path.clone(),
                    number: facts.number.clone(),
                    incoming: facts.incoming,
                    phase: facts.phase,
                    begun: now(),
                    answered: None,
                    declined: false,
                });
                state.calls.len() - 1
            });
            let call = &mut state.calls[index];
            call.phase = facts.phase;
            if call.number.is_empty() {
                call.number = facts.number;
            }
            if facts.phase == Phase::Active && call.answered.is_none() {
                call.answered = Some(Instant::now());
            }
            position.is_none()
        };
        self.publish_call().await;
        if is_new {
            self.open_app(&["--call"]);
        }
    }

    async fn end_call(&self, path: &OwnedObjectPath) {
        let (call, modem) = {
            let mut state = self.state();
            let Some(index) = state.calls.iter().position(|call| call.path == *path) else {
                return;
            };
            (state.calls.remove(index), state.modem.clone())
        };
        let kind = match (call.incoming, call.answered.is_some() || call.declined) {
            (false, _) => CallKind::Outgoing,
            (true, true) => CallKind::Incoming,
            (true, false) => CallKind::Missed,
        };
        let record = LoggedCall {
            time: call.begun,
            kind,
            number: call.number.clone(),
            seconds: call.seconds(),
        };
        if let Err(error) = history::add_call(&self.config.data_dir, &record) {
            eprintln!("call not logged: {error}");
        }
        self.publish_call().await;
        self.emit("HistoryChanged", &()).await;
        if let Some(modem) = modem {
            modem::delete_call(&self.system, &modem, path).await;
        }
        if kind == CallKind::Missed {
            let name = self.caller_name(&call.number);
            self.notify(self.say("Missed call", "Cevapsız arama"), &name, "")
                .await;
        }
    }

    async fn take_message(&self, path: &OwnedObjectPath) {
        // Two signals can announce the same message
        if !self.state().messages.insert(path.clone()) {
            return;
        }
        if self.store_message(path).await {
            // The modem may use the path again
            self.state().messages.remove(path);
        }
    }

    /// False when a stored message could not be deleted from the modem.
    async fn store_message(&self, path: &OwnedObjectPath) -> bool {
        let (number, text) = match modem::received_message(&self.system, path).await {
            Ok(Some(message)) => message,
            // Parts are still missing, or it is one of our own
            Ok(None) => return true,
            Err(error) => {
                eprintln!("message not read: {error}");
                return true;
            }
        };
        let message = TextMessage {
            time: now(),
            outgoing: false,
            read: false,
            number,
            text,
        };
        // Deleted from the modem only once it is safely on disk
        if let Err(error) = history::add_message(&self.config.data_dir, &message) {
            eprintln!("message not stored, stays on the modem: {error}");
            return true;
        }
        let modem = self.state().modem.clone();
        let mut deleted = true;
        if let Some(modem) = modem {
            if let Err(error) = modem::delete_message(&self.system, &modem, path).await {
                eprintln!("message stays on the modem: {error}");
                deleted = false;
            }
        }
        self.emit("HistoryChanged", &()).await;
        let title = self.caller_name(&message.number);
        self.notify(&title, &message.text, &phone::key(&message.number))
            .await;
        self.feedback("message-new-sms", -1).await;
        deleted
    }

    /// The values always come from ModemManager itself, never from the signal.
    async fn on_modem_signal(&self, message: &Message) {
        let header = message.header();
        let (Some(interface), Some(member), Some(path)) =
            (header.interface(), header.member(), header.path())
        else {
            return;
        };
        let body = message.body();
        let object = || {
            body.deserialize::<OwnedObjectPath>()
                .or_else(|_| body.deserialize::<(OwnedObjectPath, bool)>().map(|b| b.0))
        };
        match (interface.as_str(), member.as_str()) {
            (modem::VOICE, "CallAdded") => {
                if let Ok(call) = object() {
                    self.update_call(&call).await;
                }
            }
            (modem::VOICE, "CallDeleted") => {
                if let Ok(call) = object() {
                    self.end_call(&call).await;
                }
            }
            (modem::CALL, "StateChanged") => self.update_call(&path.clone().into()).await,
            (modem::MESSAGING, "Added") => {
                if let Ok(message) = object() {
                    self.take_message(&message).await;
                }
            }
            ("org.freedesktop.DBus.Properties", "PropertiesChanged") => {
                let changed = body
                    .deserialize::<(String, HashMap<String, Value<'_>>, Vec<String>)>()
                    .map(|(interface, _, _)| interface)
                    .unwrap_or_default();
                match changed.as_str() {
                    modem::SMS => self.take_message(&path.clone().into()).await,
                    modem::MODEM | modem::MODEM_3GPP => self.emit("NetworkChanged", &()).await,
                    _ => {}
                }
            }
            ("org.freedesktop.DBus.ObjectManager", _) => {
                self.use_modem().await;
                // The SIM was unlocked: calls and messages exist from now on
                if let Ok(modem) = self.modem() {
                    self.catch_up(&modem).await;
                }
            }
            _ => {}
        }
    }

    fn on_notification_action(&self, message: &Message) {
        let Ok((id, _)) = message.body().deserialize::<(u32, String)>() else {
            return;
        };
        let target = self.state().notifications.remove(&id);
        match target.as_deref() {
            None => {}
            Some("") => self.open_app(&["--history"]),
            Some(conversation) => self.open_app(&["--conversation", conversation]),
        }
    }
}

struct Interface(Arc<Telephony>);

#[zbus::interface(name = "io.github.arke0nexus.mobil.Telephony")]
impl Interface {
    /// Calls a number. Emergency numbers end other calls and switch the radio on.
    async fn dial(&self, number: String) -> Result<()> {
        let phone = &self.0;
        let target = phone::dial_target(&number);
        if matches!(target, Some(Dial::Emergency(_))) {
            eprintln!("emergency call requested");
            if phone.modem().is_err() {
                phone.use_modem().await;
            }
        }
        let modem = phone.modem()?;
        let number = match target {
            Some(Dial::Emergency(number)) => {
                modem::force_on(&phone.system, &modem).await;
                if !phone.state().calls.is_empty() {
                    if let Err(error) = modem::hang_up_all(&phone.system, &modem).await {
                        eprintln!("other calls not ended: {error}");
                    }
                }
                number
            }
            Some(Dial::Call(number)) => {
                if !phone.state().calls.is_empty() {
                    return Err(Error::Busy("another call is in progress".into()));
                }
                number
            }
            Some(Dial::Ussd(_)) | None => {
                return Err(Error::InvalidNumber("not a number to call".into()))
            }
        };
        let path = modem::create_call(&phone.system, &modem, &number)
            .await
            .map_err(failed)?;
        phone.update_call(&path).await;
        if let Err(error) = modem::control_call(&phone.system, &path, "Start").await {
            phone.end_call(&path).await;
            return Err(failed(error));
        }
        Ok(())
    }

    async fn answer(&self) -> Result<()> {
        let path = self
            .0
            .state()
            .calls
            .first()
            .filter(|call| call.phase == Phase::Incoming)
            .map(|call| call.path.clone())
            .ok_or_else(|| Error::NoCall("nothing rings".into()))?;
        modem::control_call(&self.0.system, &path, "Accept")
            .await
            .map_err(failed)
    }

    /// Ends or declines the current call.
    async fn hang_up(&self) -> Result<()> {
        let path = {
            let mut state = self.0.state();
            let call = state
                .calls
                .first_mut()
                .ok_or_else(|| Error::NoCall("no call".into()))?;
            call.declined = true;
            call.path.clone()
        };
        modem::control_call(&self.0.system, &path, "Hangup")
            .await
            .map_err(failed)
    }

    async fn send_tone(&self, tone: String) -> Result<()> {
        if tone.len() != 1 || !tone.contains(|c: char| c.is_ascii_digit() || c == '*' || c == '#') {
            return Err(Error::InvalidNumber("not a tone".into()));
        }
        let path = self
            .0
            .state()
            .calls
            .first()
            .map(|call| call.path.clone())
            .ok_or_else(|| Error::NoCall("no call".into()))?;
        modem::send_tone(&self.0.system, &path, &tone)
            .await
            .map_err(failed)
    }

    #[zbus(out_args("state", "number", "name", "incoming", "seconds"))]
    fn current_call(&self) -> (String, String, String, bool, u32) {
        let CurrentCall(state, number, name, incoming, seconds) = self.0.current();
        (state, number, name, incoming, seconds)
    }

    /// Returns once the network has accepted the message.
    async fn send_message(&self, number: String, text: String) -> Result<()> {
        let phone = &self.0;
        let number = match phone::dial_target(&number) {
            Some(Dial::Call(number) | Dial::Emergency(number)) => number,
            _ => return Err(Error::InvalidNumber("not a number to write to".into())),
        };
        if text.is_empty() || text.chars().count() > MAX_TEXT {
            return Err(Error::Failed("text is empty or too long".into()));
        }
        let modem = phone.modem()?;
        modem::send_message(&phone.system, &modem, &number, &text)
            .await
            .map_err(failed)?;
        let message = TextMessage {
            time: now(),
            outgoing: true,
            read: true,
            number,
            text,
        };
        // The message is out: an error here must not make anyone send it twice
        if let Err(error) = history::add_message(&phone.config.data_dir, &message) {
            eprintln!("sent message not stored: {error}");
        }
        phone.emit("HistoryChanged", &()).await;
        Ok(())
    }

    async fn mark_read(&self, conversation: String) -> Result<()> {
        history::mark_read(&self.0.config.data_dir, &conversation).map_err(failed)?;
        self.0.close_notifications(&conversation).await;
        self.0.emit("HistoryChanged", &()).await;
        Ok(())
    }

    async fn delete_conversation(&self, conversation: String) -> Result<()> {
        history::delete_conversation(&self.0.config.data_dir, &conversation).map_err(failed)?;
        self.0.close_notifications(&conversation).await;
        self.0.emit("HistoryChanged", &()).await;
        Ok(())
    }

    /// Runs a network code such as `*123#` and returns the operator's answer.
    async fn run_code(&self, code: String) -> Result<String> {
        let Some(Dial::Ussd(code)) = phone::dial_target(&code) else {
            return Err(Error::InvalidNumber("not a network code".into()));
        };
        let modem = self.0.modem()?;
        modem::ussd(&self.0.system, &modem, &code)
            .await
            .map_err(failed)
    }

    /// (modem state, operator, signal percent, SIM lock, attempts left)
    async fn network(&self) -> (i32, String, u32, u32, u32) {
        let facts = match self.0.modem() {
            Ok(modem) => modem::network(&self.0.system, &modem).await.ok(),
            Err(_) => None,
        };
        facts.map_or((-1, String::new(), 0, 0, 0), |n| {
            (n.state, n.operator, n.signal, n.lock, n.retries)
        })
    }

    async fn unlock_sim(&self, pin: String) -> Result<()> {
        if !(4..=8).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
            // Not sent: every wrong PIN brings the SIM closer to its PUK lock
            return Err(Error::InvalidNumber("a SIM PIN has 4 to 8 digits".into()));
        }
        let modem = self.0.modem()?;
        modem::unlock_sim(&self.0.system, &modem, &pin)
            .await
            .map_err(failed)?;
        if let Err(error) = modem::enable_if_off(&self.0.system, &modem).await {
            eprintln!("modem not enabled after the SIM PIN: {error}");
        }
        Ok(())
    }
}

async fn connect(address: Option<&str>, system: bool) -> zbus::Result<Connection> {
    match (address, system) {
        (Some(address), _) => zbus::connection::Builder::address(address)?.build().await,
        (None, true) => Connection::system().await,
        (None, false) => Connection::session().await,
    }
}

fn signals<'a>() -> zbus::match_rule::Builder<'a> {
    MatchRule::builder().msg_type(Type::Signal)
}

/// Runs until the bus goes away. `address` replaces both buses in tests.
pub fn run(config: Config, address: Option<&str>) -> zbus::Result<()> {
    zbus::block_on(async {
        let events = connect(address, true).await?;
        let session_events = connect(address, false).await?;
        let session = connect(address, false).await?;
        let telephony = Arc::new(Telephony {
            system: connect(address, true).await?,
            session: session.clone(),
            config,
            state: Mutex::default(),
        });

        // Listen first, then look: nothing falls between the two
        let modem_rule = signals().path_namespace(modem::ROOT)?.build();
        let mut modem_signals =
            MessageStream::for_match_rule(modem_rule, &events, Some(256)).await?;
        let owner_rule = signals()
            .sender("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .add_arg(modem::NAME)?
            .build();
        let mut owner_changes =
            MessageStream::for_match_rule(owner_rule, &events, Some(16)).await?;
        let action_rule = signals()
            .interface(NOTIFICATIONS)?
            .member("ActionInvoked")?
            .build();
        let mut actions =
            MessageStream::for_match_rule(action_rule, &session_events, Some(16)).await?;

        session
            .object_server()
            .at(SERVICE_PATH, Interface(telephony.clone()))
            .await?;
        // ModemManager can take long to start; the lock screen must reach us meanwhile
        session.request_name(SERVICE_NAME).await?;
        let first_look = async {
            telephony.use_modem().await;
            future::pending::<zbus::Result<()>>().await
        };

        let modem_loop = async {
            while let Some(message) = modem_signals.next().await {
                telephony.on_modem_signal(&message?).await;
            }
            zbus::Result::Ok(())
        };
        let owner_loop = async {
            while let Some(message) = owner_changes.next().await {
                message?;
                telephony.use_modem().await;
            }
            zbus::Result::Ok(())
        };
        let action_loop = async {
            while let Some(message) = actions.next().await {
                telephony.on_notification_action(&message?);
            }
            zbus::Result::Ok(())
        };
        let loops = future::or(modem_loop, future::or(owner_loop, action_loop));
        future::or(first_look, loops).await
    })
}
