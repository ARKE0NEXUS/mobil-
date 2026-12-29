use std::collections::{HashMap, HashSet};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_io::Timer;
use futures_lite::{future, StreamExt};
use mobil_core::alerts::{self, Level};
use mobil_core::blocked::Blocked;
use mobil_core::history::{self, CallKind, Message as TextMessage};
use mobil_core::phone::{self, Dial};
use mobil_core::replies::Replies;
use mobil_core::sims::{Purpose, Sims};
use mobil_core::telephony::{CallState, SERVICE_NAME, SERVICE_PATH};
use mobil_core::{contacts, history::Call as LoggedCall};
use zbus::message::Type;
use zbus::zvariant::{DynamicType, OwnedObjectPath, Value};
use zbus::{Connection, MatchRule, Message, MessageStream};

use crate::modem::{self, Broadcast, Phase, Sim};
use crate::Config;

const APP_ID: &str = "io.github.arke0nexus.mobil.Phone";
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
/// Of the notification specification. A critical one stays until it is closed and is readable
/// on the lock screen.
const URGENCY_CRITICAL: u8 = 2;
/// Our shell fills the screen with notifications of this category
const EMERGENCY_CATEGORY: &str = "x-mobil.emergency";
/// Seconds after which a warning that is still broadcast is shown again
const WARN_AGAIN: u64 = 24 * 60 * 60;
/// Seconds the warning sound lasts
const WARNING_SOUND: i32 = 10;
const FEEDBACK: &str = "org.sigxcpu.Feedback";
const FEEDBACK_PATH: &str = "/org/sigxcpu/Feedback";
/// GSM limit for a long message; also bounds what one call can write to disk
/// Characters that fit into one answer to an operator's menu
const MAX_ANSWER: usize = 182;
const MAX_TEXT: usize = 10 * 153;
/// Some modems announce a call before they know its number
const NUMBER_DELAY: Duration = Duration::from_millis(1500);
/// How long a new call window needs at most to appear
const WINDOW_STARTS: Duration = Duration::from_secs(2);
/// After an emergency call help may call back from any number, or a hidden one
const HELP_CALLS_BACK: u64 = 48 * 60 * 60;

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "io.github.arke0nexus.mobil.Telephony.Error")]
enum Error {
    #[zbus(error)]
    ZBus(zbus::Error),
    NoModem(String),
    /// The chosen SIM card is not in the phone, or its slot is not in use
    NoSim(String),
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

/// (state, number, name, incoming, seconds since the answer, SIM when several are in use)
#[derive(serde::Serialize, zbus::zvariant::Type)]
struct CurrentCall(String, String, String, bool, u32, String);

#[derive(serde::Serialize, zbus::zvariant::Type)]
struct SimInfo {
    id: String,
    name: String,
    slot: u32,
    operator: String,
    /// False for a card whose slot is switched off because its modem uses the other one
    in_use: bool,
    /// MMModemState
    state: i32,
    /// Percent
    signal: u32,
    /// MMModemLock, 0 when usable
    lock: u32,
    /// Attempts left for that lock
    retries: u32,
    for_calls: bool,
    for_messages: bool,
}

impl Default for CurrentCall {
    fn default() -> Self {
        let none = CallState::None.as_str().into();
        Self(none, String::new(), String::new(), false, 0, String::new())
    }
}

struct Call {
    path: OwnedObjectPath,
    modem: OwnedObjectPath,
    /// Id of the card
    sim: String,
    number: String,
    incoming: bool,
    phase: Phase,
    begun: u64,
    answered: Option<Instant>,
    declined: bool,
}

impl Call {
    fn for_help(&self) -> bool {
        !self.incoming && phone::is_emergency(&self.number)
    }

    fn seconds(&self) -> u32 {
        self.answered.map_or(0, |since| {
            u32::try_from(since.elapsed().as_secs()).unwrap_or(u32::MAX)
        })
    }
}

#[derive(Default)]
struct State {
    modems: Vec<OwnedObjectPath>,
    sims: Vec<Sim>,
    /// Oldest first; `ranked` tells which one is shown
    calls: Vec<Call>,
    /// Shows all calls; kept after its end until the next one replaces it
    call_window: Option<Child>,
    /// Blocked calls that are being ended
    rejected: HashSet<OwnedObjectPath>,
    /// Feedback id of the ring tone
    ring: Option<u32>,
    /// Being stored, or stored but not deleted because the modem refused
    messages: HashSet<OwnedObjectPath>,
    /// Modem of each message whose parts are still arriving
    partial: HashMap<OwnedObjectPath, OwnedObjectPath>,
    /// Warnings that were shown, and when
    warnings: HashMap<Broadcast, u64>,
    /// The last thing the operator said without being asked
    operator_text: Option<OperatorText>,
    /// What a tap on each notification opens
    notifications: HashMap<u32, Target>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    CallLog,
    Conversation(String),
    OperatorText,
}

impl Target {
    fn conversation(key: impl Into<String>) -> Self {
        Self::Conversation(key.into())
    }
}

#[derive(Debug, Clone, Default)]
struct OperatorText {
    text: String,
    /// It is a menu that waits for `AnswerCode`
    waits: bool,
    sim: String,
}

impl State {
    /// The most urgent call first: that one is shown, answered and ended. A ringing call goes
    /// before the current one, but nothing covers a call for help.
    fn ranked(&self) -> Vec<&Call> {
        let mut calls: Vec<&Call> = self.calls.iter().collect();
        calls.sort_by_key(|call| match call.phase {
            _ if call.for_help() => 0,
            Phase::Incoming => 1,
            Phase::Dialing | Phase::Alerting => 2,
            Phase::Active => 3,
            Phase::Held | Phase::Ended => 4,
        });
        calls
    }

    fn shown(&self) -> Option<&Call> {
        self.ranked().first().copied()
    }

    /// Marks the shown call as declined by the user.
    fn decline(&mut self, path: &OwnedObjectPath) {
        if let Some(call) = self.calls.iter_mut().find(|call| call.path == *path) {
            call.declined = true;
        }
    }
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

    fn settings(&self) -> Sims {
        Sims::load(&self.config.data_dir).unwrap_or_else(|error| {
            eprintln!("SIM settings not read: {error}");
            Sims::default()
        })
    }

    fn change_settings(&self, change: impl FnOnce(&mut Sims) -> Result<()>) -> Result<()> {
        // An unreadable file must not be replaced by an empty one
        let mut settings = Sims::load(&self.config.data_dir).map_err(failed)?;
        change(&mut settings)?;
        settings.save(&self.config.data_dir).map_err(failed)
    }

    fn blocked(&self) -> Blocked {
        Blocked::load(&self.config.data_dir).unwrap_or_else(|error| {
            eprintln!("block list not read: {error}");
            Blocked::default()
        })
    }

    async fn change_blocked(&self, change: impl FnOnce(&mut Blocked) -> Result<()>) -> Result<()> {
        // An unreadable file must not be replaced by an empty one
        let mut blocked = Blocked::load(&self.config.data_dir).map_err(failed)?;
        change(&mut blocked)?;
        blocked.save(&self.config.data_dir).map_err(failed)?;
        self.emit("HistoryChanged", &()).await;
        Ok(())
    }

    fn is_blocked(&self, address: &str) -> bool {
        let contacts = contacts::load(&self.config.data_dir).unwrap_or_default();
        let known = contacts::name_of(&contacts, address).is_some();
        self.blocked().matches(address, known) && !self.expects_help()
    }

    fn expects_help(&self) -> bool {
        if self.state().calls.iter().any(Call::for_help) {
            return true;
        }
        let since = now().saturating_sub(HELP_CALLS_BACK);
        let calls = history::calls(&self.config.data_dir).unwrap_or_default();
        calls.iter().any(|call| {
            call.time >= since
                && call.kind == CallKind::Outgoing
                && phone::is_emergency(&call.number)
        })
    }

    fn sim(&self, id: &str) -> Result<Sim> {
        self.state()
            .sims
            .iter()
            .find(|sim| sim.id() == id)
            .cloned()
            .ok_or_else(|| Error::NoSim("this SIM card is not in the phone".into()))
    }

    /// The card with this id, or the user's choice for `purpose` when it is "".
    fn choose_sim(&self, id: &str, purpose: Purpose) -> Result<Sim> {
        if !id.is_empty() {
            // Never another card instead: it could cost money or show the wrong number
            return self.sim(id).and_then(|sim| {
                if sim.in_use {
                    Ok(sim)
                } else {
                    Err(Error::NoSim("this SIM card is not in use".into()))
                }
            });
        }
        let sims: Vec<Sim> = self.sims_in_use();
        preferred(&sims, &self.settings(), purpose)
            .cloned()
            .ok_or_else(|| Error::NoModem("no SIM card found".into()))
    }

    fn sims_in_use(&self) -> Vec<Sim> {
        let state = self.state();
        state.sims.iter().filter(|s| s.in_use).cloned().collect()
    }

    /// Id of the card a modem uses now.
    fn sim_of(&self, modem: &OwnedObjectPath) -> String {
        self.state()
            .sims
            .iter()
            .find(|sim| sim.in_use && sim.modem == *modem)
            .map(Sim::id)
            .unwrap_or_default()
    }

    /// Name of the card, or "" while there is nothing to tell apart.
    fn sim_label(&self, id: &str) -> String {
        let sims = self.sims_in_use();
        if sims.len() < 2 {
            return String::new();
        }
        sims.iter()
            .find(|sim| sim.id() == id)
            .map_or_else(String::new, |sim| self.settings().label(id, sim.slot))
    }

    fn with_sim(&self, text: String, id: &str) -> String {
        match self.sim_label(id) {
            label if label.is_empty() => text,
            label => format!("{text} · {label}"),
        }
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

    /// The call to show (0), or the one behind it (1).
    fn call_info(&self, rank: usize) -> CurrentCall {
        let (state, number, incoming, seconds, sim) = {
            let state = self.state();
            let ranked = state.ranked();
            let Some(call) = ranked.get(rank) else {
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
            (
                shown,
                call.number.clone(),
                call.incoming,
                call.seconds(),
                call.sim.clone(),
            )
        };
        let name = self.caller_name(&number);
        let sim = self.sim_label(&sim);
        CurrentCall(state.as_str().into(), number, name, incoming, seconds, sim)
    }

    /// Tells the apps about the current call and rings when it has to.
    async fn publish_call(&self) {
        let current = self.call_info(0);
        // Not into the ear of someone who is talking: `update_call` gives a short sign then
        let rings = {
            let state = self.state();
            let mut calls = state.calls.iter();
            !state.calls.is_empty() && calls.all(|call| call.phase == Phase::Incoming)
        };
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
        self.feedback_with(event, timeout, HashMap::new()).await
    }

    async fn feedback_with(
        &self,
        event: &str,
        timeout: i32,
        hints: HashMap<&str, Value<'_>>,
    ) -> Option<u32> {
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

    async fn notify(&self, title: &str, body: &str, target: Target) {
        self.notify_with(title, body, target, HashMap::new()).await;
    }

    async fn notify_with(
        &self,
        title: &str,
        body: &str,
        target: Target,
        mut hints: HashMap<&str, Value<'_>>,
    ) {
        hints.insert("desktop-entry", Value::from(APP_ID));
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
                self.state().notifications.insert(id, target);
            }
            Err(error) => eprintln!("notification not shown: {error}"),
        }
    }

    async fn close_notifications(&self, target: &Target) {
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

    /// A new window comes to the front, so it replaces the one of an earlier call.
    fn open_call_window(&self) {
        let window = Command::new(&self.config.phone_app).arg("--call").spawn();
        let window = window.inspect_err(|error| eprintln!("call window not opened: {error}"));
        let Ok(window) = window else { return };
        if let Some(mut old) = self.state().call_window.replace(window) {
            std::thread::spawn(move || {
                // Until the new one is on the screen
                std::thread::sleep(WINDOW_STARTS);
                let _ = old.kill();
                let _ = old.wait();
            });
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

    /// Looks which cards are where, and remembers new ones.
    async fn look_at_sims(&self) {
        let sims = modem::sims(&self.system).await;
        if self.state().sims == sims {
            return;
        }
        self.state().sims.clone_from(&sims);
        let stored = Sims::load(&self.config.data_dir).and_then(|mut settings| {
            let mut news = false;
            for sim in sims.iter().filter(|sim| !sim.iccid.is_empty()) {
                news |= settings.saw(&sim.iccid, sim.slot);
            }
            if news {
                settings.save(&self.config.data_dir)?;
            }
            Ok(())
        });
        if let Err(error) = stored {
            eprintln!("SIM cards not remembered: {error}");
        }
    }

    async fn use_modems(&self) {
        let found = modem::list(&self.system).await;
        let found: Vec<_> = found.into_iter().map(|modem| modem.path).collect();
        self.look_at_sims().await;
        let (added, lost_calls) = {
            let mut state = self.state();
            let before = std::mem::replace(&mut state.modems, found.clone());
            if before == found {
                return;
            }
            let gone = |modem: &OwnedObjectPath| !found.contains(modem);
            state.partial.retain(|_, modem| !gone(modem));
            if before.iter().any(gone) {
                // Their paths may be used again; what is still stored is announced again
                state.messages.clear();
            }
            let calls = state.calls.iter().filter(|call| gone(&call.modem));
            let lost: Vec<_> = calls.map(|call| call.path.clone()).collect();
            let added = found.iter().filter(|modem| !before.contains(modem));
            (added.cloned().collect::<Vec<_>>(), lost)
        };
        eprintln!("modems: {}", found.len());
        for path in lost_calls {
            self.end_call(&path).await;
        }
        for modem in added {
            if let Err(error) = modem::enable_if_off(&self.system, &modem).await {
                eprintln!("modem not enabled: {error}");
            }
            self.catch_up(&modem).await;
        }
        self.emit("NetworkChanged", &()).await;
    }

    /// Calls and messages that arrived before this service or the modem was ready.
    async fn catch_up(&self, modem: &OwnedObjectPath) {
        for path in modem::calls(&self.system, modem).await.unwrap_or_default() {
            self.update_call(modem, &path).await;
        }
        let waiting = modem::messages(&self.system, modem).await;
        for path in waiting.unwrap_or_default() {
            self.take_message(modem, &path).await;
        }
        let channels = alerts::channels(self.config.turkish);
        match modem::listen_to_channels(&self.system, modem, channels).await {
            Ok(()) => {
                let waiting = modem::broadcasts(&self.system, modem).await;
                for path in waiting.unwrap_or_default() {
                    self.take_warning(modem, &path).await;
                }
            }
            Err(error) => eprintln!("no emergency warnings from this modem: {error}"),
        }
    }

    async fn update_call(&self, modem: &OwnedObjectPath, path: &OwnedObjectPath) {
        if self.state().rejected.contains(path) {
            return;
        }
        let Ok(mut facts) = modem::call_facts(&self.system, path).await else {
            self.end_call(path).await;
            return;
        };
        let undecided = {
            let state = self.state();
            let known = state.calls.iter().find(|call| call.path == *path);
            facts.phase == Phase::Incoming && known.is_none_or(|call| call.number.is_empty())
        };
        if undecided {
            if facts.number.is_empty() && self.blocked().hidden {
                Timer::after(NUMBER_DELAY).await;
                if let Ok(later) = modem::call_facts(&self.system, path).await {
                    facts = later;
                }
            }
            if self.is_blocked(&facts.number) {
                self.reject(modem, path, facts.number).await;
                return;
            }
        }
        if facts.phase == Phase::Ended {
            self.end_call(path).await;
            return;
        }
        let sim = self.sim_of(modem);
        let is_new = {
            let mut state = self.state();
            let position = state.calls.iter().position(|call| call.path == *path);
            let index = position.unwrap_or_else(|| {
                state.calls.push(Call {
                    path: path.clone(),
                    modem: modem.clone(),
                    sim,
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
            let talking = {
                let state = self.state();
                let mut calls = state.calls.iter();
                calls.any(|call| call.phase != Phase::Incoming && !call.for_help())
            };
            if facts.phase == Phase::Incoming && talking {
                self.feedback("message-new-instant", -1).await;
            }
            self.open_call_window();
        }
    }

    /// Ends a blocked call without a sound or a notification; only the call log shows it.
    async fn reject(&self, modem: &OwnedObjectPath, path: &OwnedObjectPath, number: String) {
        let shown = {
            let mut state = self.state();
            if !state.rejected.insert(path.clone()) {
                return;
            }
            let position = state.calls.iter().position(|call| call.path == *path);
            position.map(|index| state.calls.remove(index)).is_some()
        };
        if shown {
            // It rang until the modem told the number
            self.publish_call().await;
        }
        if let Err(error) = modem::control_call(&self.system, path, "Hangup").await {
            eprintln!("blocked call not ended: {error}");
        }
        let record = LoggedCall {
            time: now(),
            kind: CallKind::Blocked,
            number,
            seconds: 0,
            sim: self.sim_of(modem),
        };
        if let Err(error) = history::add_call(&self.config.data_dir, &record) {
            eprintln!("call not logged: {error}");
        }
        modem::delete_call(&self.system, modem, path).await;
        self.state().rejected.remove(path);
        self.emit("HistoryChanged", &()).await;
    }

    async fn end_call(&self, path: &OwnedObjectPath) {
        let call = {
            let mut state = self.state();
            let Some(index) = state.calls.iter().position(|call| call.path == *path) else {
                return;
            };
            state.calls.remove(index)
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
            sim: call.sim.clone(),
        };
        if let Err(error) = history::add_call(&self.config.data_dir, &record) {
            eprintln!("call not logged: {error}");
        }
        self.publish_call().await;
        self.emit("HistoryChanged", &()).await;
        modem::delete_call(&self.system, &call.modem, path).await;
        if kind == CallKind::Missed {
            let name = self.with_sim(self.caller_name(&call.number), &call.sim);
            self.notify(
                self.say("Missed call", "Cevapsız arama"),
                &name,
                Target::CallLog,
            )
            .await;
        }
    }

    async fn take_message(&self, modem: &OwnedObjectPath, path: &OwnedObjectPath) {
        // Two signals can announce the same message
        if !self.state().messages.insert(path.clone()) {
            return;
        }
        if self.store_message(modem, path).await {
            // The modem may use the path again
            self.state().messages.remove(path);
        }
    }

    /// False when a stored message could not be deleted from the modem.
    async fn store_message(&self, modem: &OwnedObjectPath, path: &OwnedObjectPath) -> bool {
        let (number, text) = match modem::received_message(&self.system, path).await {
            Ok(Some(message)) => message,
            // Parts are still missing, or it is one of our own
            Ok(None) => {
                let mut state = self.state();
                state.partial.insert(path.clone(), modem.clone());
                return true;
            }
            Err(error) => {
                eprintln!("message not read: {error}");
                return true;
            }
        };
        self.state().partial.remove(path);
        let sim = self.sim_of(modem);
        // Kept, so that a wrong entry in the list loses nothing
        let silent = !number.is_empty() && self.is_blocked(&number);
        let message = TextMessage {
            time: now(),
            outgoing: false,
            read: silent,
            number,
            text,
            sim,
        };
        // Deleted from the modem only once it is safely on disk
        if let Err(error) = history::add_message(&self.config.data_dir, &message) {
            eprintln!("message not stored, stays on the modem: {error}");
            return true;
        }
        let removed = modem::delete_message(&self.system, modem, path).await;
        if let Err(error) = &removed {
            eprintln!("message stays on the modem: {error}");
        }
        self.emit("HistoryChanged", &()).await;
        if silent {
            return removed.is_ok();
        }
        let title = self.with_sim(self.caller_name(&message.number), &message.sim);
        let target = Target::conversation(phone::key(&message.number));
        self.notify(&title, &message.text, target).await;
        self.feedback("message-new-sms", -1).await;
        removed.is_ok()
    }

    /// A text or a menu that no code of the user asked for.
    async fn operator_says(&self, modem: &OwnedObjectPath, text: &str, waits: bool) {
        if text.is_empty() {
            return;
        }
        let sim = self.sim_of(modem);
        let title = self.say("Operator message", "Operatör mesajı");
        let title = self.with_sim(title.into(), &sim);
        self.close_notifications(&Target::OperatorText).await;
        self.state().operator_text = Some(OperatorText {
            text: text.into(),
            waits,
            sim,
        });
        self.notify(&title, text, Target::OperatorText).await;
        self.feedback("message-new-instant", -1).await;
    }

    /// The menu was answered or closed; a plain text stays readable.
    async fn forget_operator_menu(&self) {
        let menu = {
            let mut state = self.state();
            let open = state.operator_text.as_ref().is_some_and(|said| said.waits);
            open.then(|| state.operator_text.take()).flatten()
        };
        if menu.is_some() {
            self.close_notifications(&Target::OperatorText).await;
        }
    }

    async fn take_warning(&self, modem: &OwnedObjectPath, path: &OwnedObjectPath) {
        let warning = match modem::received_broadcast(&self.system, path).await {
            Ok(Some(warning)) => warning,
            Ok(None) => {
                let mut state = self.state();
                state.partial.insert(path.clone(), modem.clone());
                return;
            }
            Err(error) => {
                eprintln!("broadcast not read: {error}");
                return;
            }
        };
        self.state().partial.remove(path);
        if let Some(level) = alerts::level(warning.channel) {
            if self.is_new(&warning) {
                self.warn(level, warning.text, self.sim_of(modem)).await;
            }
        }
        if let Err(error) = modem::delete_broadcast(&self.system, modem, path).await {
            eprintln!("broadcast stays on the modem: {error}");
        }
    }

    /// The network repeats a warning, and a second SIM card receives it too.
    fn is_new(&self, warning: &Broadcast) -> bool {
        let now = now();
        let shown = &mut self.state().warnings;
        shown.retain(|_, time| now.saturating_sub(*time) < WARN_AGAIN);
        shown.insert(warning.clone(), now).is_none()
    }

    /// Shown first and stored later: a full disk must not hide a warning.
    async fn warn(&self, level: Level, text: String, sim: String) {
        let title = match level {
            Level::National => self.say("Emergency alert", "Acil durum uyarısı"),
            Level::Danger => self.say("Danger to life", "Hayati uyarı"),
            Level::Missing => self.say("Missing person alert", "Kayıp kişi uyarısı"),
        };
        let mut hints = HashMap::from([("urgency", Value::from(URGENCY_CRITICAL))]);
        if level.is_urgent() {
            hints.insert("category", Value::from(EMERGENCY_CATEGORY));
        }
        self.notify_with(title, &text, Target::conversation(title), hints)
            .await;
        if self.state().calls.iter().any(Call::for_help) {
            // Nothing may drown out the call for help
        } else if level.is_urgent() {
            // The sound theme has no sound for "message-new-cellbroadcast"
            let hints = HashMap::from([("important", Value::from(true))]);
            self.feedback_with("alarm-clock-elapsed", WARNING_SOUND, hints)
                .await;
        } else {
            self.feedback("message-new-sms", -1).await;
        }
        let message = TextMessage {
            time: now(),
            outgoing: false,
            read: false,
            number: title.to_string(),
            text,
            sim,
        };
        if let Err(error) = history::add_message(&self.config.data_dir, &message) {
            eprintln!("warning not stored: {error}");
        }
        self.emit("HistoryChanged", &()).await;
    }

    /// A call that is not listed yet is announced by `CallAdded`.
    async fn refresh_call(&self, path: &OwnedObjectPath) {
        let modem = {
            let state = self.state();
            let mut calls = state.calls.iter();
            calls.find(|c| c.path == *path).map(|c| c.modem.clone())
        };
        if let Some(modem) = modem {
            self.update_call(&modem, path).await;
        }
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
        let object = || body.deserialize::<OwnedObjectPath>();
        let path: OwnedObjectPath = path.clone().into();
        match (interface.as_str(), member.as_str()) {
            (modem::VOICE, "CallAdded") => {
                if let Ok(call) = object() {
                    self.update_call(&path, &call).await;
                }
            }
            (modem::VOICE, "CallDeleted") => {
                if let Ok(call) = object() {
                    self.end_call(&call).await;
                }
            }
            (modem::CALL, "StateChanged") => self.refresh_call(&path).await,
            (modem::MESSAGING, "Added") => {
                // The flag is false for messages created on this phone
                if let Ok((message, true)) = body.deserialize::<(OwnedObjectPath, bool)>() {
                    self.take_message(&path, &message).await;
                }
            }
            (modem::CELL_BROADCAST, "Added") => {
                if let Ok(warning) = object() {
                    self.take_warning(&path, &warning).await;
                }
            }
            ("org.freedesktop.DBus.Properties", "PropertiesChanged") => {
                let (changed, facts, _) = body
                    .deserialize::<(String, HashMap<String, Value<'_>>, Vec<String>)>()
                    .unwrap_or_default();
                match changed.as_str() {
                    modem::USSD => {
                        for (name, waits) in
                            [("NetworkNotification", false), ("NetworkRequest", true)]
                        {
                            if let Some(Value::Str(text)) = facts.get(name) {
                                self.operator_says(&path, text, waits).await;
                            }
                        }
                    }
                    // The number may come after the first ring
                    modem::CALL => self.refresh_call(&path).await,
                    modem::SMS => {
                        let owner = self.state().partial.get(&path).cloned();
                        if let Some(modem) = owner {
                            self.take_message(&modem, &path).await;
                        }
                    }
                    modem::CBM => {
                        let owner = self.state().partial.get(&path).cloned();
                        if let Some(modem) = owner {
                            self.take_warning(&modem, &path).await;
                        }
                    }
                    modem::MODEM | modem::MODEM_3GPP => {
                        self.look_at_sims().await;
                        self.emit("NetworkChanged", &()).await;
                    }
                    _ => {}
                }
            }
            ("org.freedesktop.DBus.ObjectManager", _) => {
                self.use_modems().await;
                // The SIM was unlocked: calls and messages exist from now on
                let modems = self.state().modems.clone();
                for modem in modems {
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
        match target {
            None => {}
            Some(Target::CallLog) => self.open_app(&["--history"]),
            Some(Target::Conversation(key)) => self.open_app(&["--conversation", &key]),
            Some(Target::OperatorText) => self.open_app(&["--operator-text"]),
        }
    }
}

/// The user's choice if it is in use, else the first card that is ready.
fn preferred<'a>(in_use: &'a [Sim], settings: &Sims, purpose: Purpose) -> Option<&'a Sim> {
    let choice = settings.preferred(purpose);
    in_use
        .iter()
        .find(|sim| !choice.is_empty() && sim.iccid == choice)
        .or_else(|| in_use.iter().find(|sim| sim.network.lock == 0))
        .or_else(|| in_use.first())
}

impl Telephony {
    async fn call(&self, modem: &OwnedObjectPath, number: &str) -> Result<()> {
        let path = modem::create_call(&self.system, modem, number)
            .await
            .map_err(failed)?;
        self.update_call(modem, &path).await;
        if let Err(error) = modem::control_call(&self.system, &path, "Start").await {
            self.end_call(&path).await;
            return Err(failed(error));
        }
        Ok(())
    }

    /// Any modem will do: the one with the best service first, then the others.
    async fn call_emergency(&self, number: &str) -> Result<()> {
        eprintln!("emergency call requested");
        let mut modems = modem::list(&self.system).await;
        modems.sort_by_key(|modem| (!modem.voice, std::cmp::Reverse(modem.state)));
        let busy: HashSet<_> = {
            let state = self.state();
            state.calls.iter().map(|call| call.modem.clone()).collect()
        };
        for modem in &busy {
            if let Err(error) = modem::hang_up_all(&self.system, modem).await {
                eprintln!("other calls not ended: {error}");
            }
        }
        let mut outcome = Err(Error::NoModem("no modem found".into()));
        for modem in modems {
            modem::force_on(&self.system, &modem.path).await;
            outcome = self.call(&modem.path, number).await;
            match &outcome {
                Ok(()) => break,
                Err(error) => eprintln!("emergency call failed on one modem: {error}"),
            }
        }
        outcome
    }

    /// Returns once the network has accepted the message. `sim` is the card's id.
    async fn send(
        &self,
        modem: &OwnedObjectPath,
        sim: String,
        number: String,
        text: String,
    ) -> Result<()> {
        modem::send_message(&self.system, modem, &number, &text)
            .await
            .map_err(failed)?;
        let message = TextMessage {
            time: now(),
            outgoing: true,
            read: true,
            number,
            text,
            sim,
        };
        // The message is out: an error here must not make anyone send it twice
        if let Err(error) = history::add_message(&self.config.data_dir, &message) {
            eprintln!("sent message not stored: {error}");
        }
        self.emit("HistoryChanged", &()).await;
        Ok(())
    }

    /// The card with this id, as the modem describes it now.
    async fn fresh_sim(&self, id: &str) -> Result<Sim> {
        self.look_at_sims().await;
        let sim = self.sim(id)?;
        if sim.in_use {
            Ok(sim)
        } else {
            Err(Error::NoSim("this SIM card is not in use".into()))
        }
    }

    /// The modem whose call has to be put on hold before another number is called.
    fn call_to_hold(&self) -> Result<Option<OwnedObjectPath>> {
        match self.state().calls.as_slice() {
            [] => Ok(None),
            [call] if call.phase == Phase::Held => Ok(None),
            [call] if call.phase == Phase::Active && !call.for_help() => {
                Ok(Some(call.modem.clone()))
            }
            _ => Err(Error::Busy("another call is in progress".into())),
        }
    }

    async fn dial(&self, number: &str, sim: &str) -> Result<()> {
        match phone::dial_target(number) {
            Some(Dial::Emergency(number)) => self.call_emergency(&number).await,
            Some(Dial::Call(number)) => {
                let to_hold = self.call_to_hold()?;
                let sim = self.choose_sim(sim, Purpose::Calls)?;
                if let Some(modem) = &to_hold {
                    modem::hold_and_accept(&self.system, modem)
                        .await
                        .map_err(failed)?;
                }
                let outcome = self.call(&sim.modem, &number).await;
                if let (Err(_), Some(modem)) = (&outcome, &to_hold) {
                    // Back to the person who was put on hold for nothing
                    if let Err(error) = modem::hold_and_accept(&self.system, modem).await {
                        eprintln!("first call not resumed: {error}");
                    }
                }
                outcome
            }
            Some(Dial::Ussd(_)) | None => Err(Error::InvalidNumber("not a number to call".into())),
        }
    }
}

fn check_text(text: &str) -> Result<()> {
    if text.is_empty() || text.chars().count() > MAX_TEXT {
        return Err(Error::Failed("text is empty or too long".into()));
    }
    Ok(())
}

/// An impossible PIN is not sent: every wrong one brings the SIM closer to its PUK lock.
fn check_pin(pin: &str) -> Result<()> {
    if !(4..=8).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::InvalidNumber("a SIM PIN has 4 to 8 digits".into()));
    }
    Ok(())
}

struct Interface(Arc<Telephony>);

#[zbus::interface(name = "io.github.arke0nexus.mobil.Telephony")]
impl Interface {
    /// Calls a number with the preferred SIM. Emergency numbers end other calls,
    /// switch the radio on and use whichever modem works.
    async fn dial(&self, number: String) -> Result<()> {
        self.0.dial(&number, "").await
    }

    async fn dial_from(&self, number: String, sim: String) -> Result<()> {
        self.0.dial(&number, &sim).await
    }

    async fn answer(&self) -> Result<()> {
        let system = &self.0.system;
        let (path, to_hold, waits) = {
            let state = self.0.state();
            let call = state
                .shown()
                .filter(|call| call.phase == Phase::Incoming)
                .ok_or_else(|| Error::NoCall("nothing rings".into()))?;
            let mut others = state.calls.iter().filter(|c| c.phase != Phase::Incoming);
            let other = others.next();
            // Networks keep one call on hold, not two, and none that is not answered yet
            if others.next().is_some()
                || other.is_some_and(|c| !matches!(c.phase, Phase::Active | Phase::Held))
            {
                return Err(Error::Busy("the other calls cannot be put on hold".into()));
            }
            // ModemManager refuses `Accept` for a call that waits behind another one
            let waits = other.is_some_and(|other| other.modem == call.modem);
            let to_hold = other
                .filter(|other| waits || other.phase == Phase::Active)
                .map(|other| other.modem.clone());
            (call.path.clone(), to_hold, waits)
        };
        if let Some(modem) = to_hold {
            modem::hold_and_accept(system, &modem)
                .await
                .map_err(failed)?;
        }
        if waits {
            return Ok(());
        }
        modem::control_call(system, &path, "Accept")
            .await
            .map_err(failed)
    }

    /// Changes between two calls. A single call is put on hold, or resumed.
    async fn switch_calls(&self) -> Result<()> {
        let modems = {
            let state = self.0.state();
            let settled = |call: &Call| matches!(call.phase, Phase::Active | Phase::Held);
            if state.calls.is_empty() {
                return Err(Error::NoCall("no call".into()));
            }
            if !state.calls.iter().all(settled) || state.calls.iter().any(Call::for_help) {
                return Err(Error::Busy("this call cannot be put on hold".into()));
            }
            // The active call first, so that nobody hears the other one
            let ranked = state.ranked().into_iter();
            let mut modems: Vec<_> = ranked.map(|call| call.modem.clone()).collect();
            modems.dedup();
            modems
        };
        for modem in &modems {
            modem::hold_and_accept(&self.0.system, modem)
                .await
                .map_err(failed)?;
        }
        Ok(())
    }

    /// Ends or declines the current call.
    async fn hang_up(&self) -> Result<()> {
        let path = {
            let mut state = self.0.state();
            let call = state.shown();
            let path = call.map(|call| call.path.clone());
            let path = path.ok_or_else(|| Error::NoCall("no call".into()))?;
            state.decline(&path);
            path
        };
        modem::control_call(&self.0.system, &path, "Hangup")
            .await
            .map_err(failed)
    }

    /// Declines the ringing call and answers it with a message from the same SIM.
    /// The call window is gone by then, so a failure is shown as a notification.
    async fn decline_with(&self, text: String) -> Result<()> {
        check_text(&text)?;
        let phone = &self.0;
        let (path, modem, sim, number) = {
            let mut state = phone.state();
            let call = state
                .shown()
                .filter(|call| call.phase == Phase::Incoming)
                .ok_or_else(|| Error::NoCall("nothing rings".into()))?;
            let Some(Dial::Call(number)) = phone::dial_target(&call.number) else {
                return Err(Error::InvalidNumber("not a number to write to".into()));
            };
            let (path, modem) = (call.path.clone(), call.modem.clone());
            let sim = call.sim.clone();
            state.decline(&path);
            (path, modem, sim, number)
        };
        modem::control_call(&phone.system, &path, "Hangup")
            .await
            .map_err(failed)?;
        let sent = phone.send(&modem, sim, number.clone(), text).await;
        if sent.is_err() {
            let title = phone.say("Message not sent", "Mesaj gönderilemedi");
            let name = phone.caller_name(&number);
            let target = Target::conversation(phone::key(&number));
            phone.notify(title, &name, target).await;
        }
        sent
    }

    async fn send_tone(&self, tone: String) -> Result<()> {
        if tone.len() != 1 || !tone.contains(|c: char| c.is_ascii_digit() || c == '*' || c == '#') {
            return Err(Error::InvalidNumber("not a tone".into()));
        }
        let path = self
            .0
            .state()
            .shown()
            .map(|call| call.path.clone())
            .ok_or_else(|| Error::NoCall("no call".into()))?;
        modem::send_tone(&self.0.system, &path, &tone)
            .await
            .map_err(failed)
    }

    #[zbus(out_args("state", "number", "name", "incoming", "seconds", "sim"))]
    fn current_call(&self) -> (String, String, String, bool, u32, String) {
        let CurrentCall(state, number, name, incoming, seconds, sim) = self.0.call_info(0);
        (state, number, name, incoming, seconds, sim)
    }

    /// The call that waits behind the current one; `CallChanged` also announces its changes.
    #[zbus(out_args("state", "number", "name", "incoming", "seconds", "sim"))]
    fn other_call(&self) -> (String, String, String, bool, u32, String) {
        let CurrentCall(state, number, name, incoming, seconds, sim) = self.0.call_info(1);
        (state, number, name, incoming, seconds, sim)
    }

    /// Returns once the network has accepted the message. `sim` may be "".
    async fn send_message(&self, number: String, text: String, sim: String) -> Result<()> {
        let phone = &self.0;
        let number = match phone::dial_target(&number) {
            Some(Dial::Call(number) | Dial::Emergency(number)) => number,
            _ => return Err(Error::InvalidNumber("not a number to write to".into())),
        };
        check_text(&text)?;
        let sim = phone.choose_sim(&sim, Purpose::Messages)?;
        phone.send(&sim.modem, sim.id(), number, text).await
    }

    /// Messages of a backup: time, sent by the user, read, number, text. Returns how many
    /// were not here yet.
    async fn import_messages(
        &self,
        messages: Vec<(u64, bool, bool, String, String)>,
    ) -> Result<u32> {
        let messages = messages
            .into_iter()
            .map(|(time, outgoing, read, number, text)| TextMessage {
                time,
                outgoing,
                read,
                number,
                text,
                sim: String::new(),
            });
        let added = history::import_messages(&self.0.config.data_dir, messages.collect())
            .map_err(failed)?;
        if added > 0 {
            self.0.emit("HistoryChanged", &()).await;
        }
        Ok(u32::try_from(added).unwrap_or(u32::MAX))
    }

    async fn mark_read(&self, conversation: String) -> Result<()> {
        history::mark_read(&self.0.config.data_dir, &conversation).map_err(failed)?;
        self.0
            .close_notifications(&Target::conversation(&conversation))
            .await;
        self.0.emit("HistoryChanged", &()).await;
        Ok(())
    }

    async fn delete_conversation(&self, conversation: String) -> Result<()> {
        history::delete_conversation(&self.0.config.data_dir, &conversation).map_err(failed)?;
        self.0
            .close_notifications(&Target::conversation(&conversation))
            .await;
        self.0.emit("HistoryChanged", &()).await;
        Ok(())
    }

    /// A number, a sender name, or the start of numbers such as `0850*`.
    async fn block(&self, address: String) -> Result<()> {
        let change = |blocked: &mut Blocked| {
            if blocked.add(&address) {
                Ok(())
            } else {
                Err(Error::InvalidNumber("this cannot be blocked".into()))
            }
        };
        self.0.change_blocked(change).await?;
        let target = Target::conversation(phone::key(&address));
        self.0.close_notifications(&target).await;
        Ok(())
    }

    async fn unblock(&self, entry: String) -> Result<()> {
        let change = |blocked: &mut Blocked| {
            blocked.remove(&entry);
            Ok(())
        };
        self.0.change_blocked(change).await
    }

    /// Calls that do not show their number
    async fn block_hidden(&self, on: bool) -> Result<()> {
        let change = |blocked: &mut Blocked| {
            blocked.hidden = on;
            Ok(())
        };
        self.0.change_blocked(change).await
    }

    /// The texts offered for `DeclineWith`
    fn ready_messages(&self) -> Vec<String> {
        let replies = Replies::load(&self.0.config.data_dir).unwrap_or_else(|error| {
            eprintln!("ready messages not read: {error}");
            Replies::default()
        });
        replies.texts(self.0.config.turkish)
    }

    /// An empty text brings the original one back.
    fn set_ready_message(&self, index: u32, text: &str) -> Result<()> {
        let dir = &self.0.config.data_dir;
        // An unreadable file must not be replaced by an empty one
        let mut replies = Replies::load(dir).map_err(failed)?;
        if !replies.set(index as usize, text) {
            return Err(Error::Failed("text is too long".into()));
        }
        replies.save(dir).map_err(failed)
    }

    /// Runs a network code such as `*123#`. Returns the operator's text and whether it is a
    /// menu that waits for `AnswerCode` or `CancelCode`.
    #[zbus(out_args("text", "waits"))]
    async fn run_code(&self, code: String, sim: String) -> Result<(String, bool)> {
        let Some(Dial::Ussd(code)) = phone::dial_target(&code) else {
            return Err(Error::InvalidNumber("not a network code".into()));
        };
        let sim = self.0.choose_sim(&sim, Purpose::Calls)?;
        self.0.forget_operator_menu().await;
        modem::ussd(&self.0.system, &sim.modem, &code)
            .await
            .map_err(failed)
    }

    /// What the operator said last without being asked; empty when there is nothing.
    #[zbus(out_args("text", "waits", "sim"))]
    fn operator_text(&self) -> (String, bool, String) {
        let said = self.0.state().operator_text.clone().unwrap_or_default();
        (said.text, said.waits, said.sim)
    }

    #[zbus(out_args("text", "waits"))]
    async fn answer_code(&self, text: String, sim: String) -> Result<(String, bool)> {
        let length = text.chars().count();
        if !(1..=MAX_ANSWER).contains(&length) || text.contains(char::is_control) {
            return Err(Error::Failed("not an answer".into()));
        }
        let sim = self.0.choose_sim(&sim, Purpose::Calls)?;
        self.0.forget_operator_menu().await;
        modem::answer_ussd(&self.0.system, &sim.modem, &text)
            .await
            .map_err(failed)
    }

    async fn cancel_code(&self, sim: String) -> Result<()> {
        let sim = self.0.choose_sim(&sim, Purpose::Calls)?;
        self.0.forget_operator_menu().await;
        modem::cancel_ussd(&self.0.system, &sim.modem)
            .await
            .map_err(failed)
    }

    /// The operator keeps this setting, so both calls need the network.
    async fn call_waiting(&self, sim: String) -> Result<bool> {
        let sim = self.0.choose_sim(&sim, Purpose::Calls)?;
        modem::call_waiting(&self.0.system, &sim.modem)
            .await
            .map_err(failed)
    }

    async fn set_call_waiting(&self, on: bool, sim: String) -> Result<()> {
        let sim = self.0.choose_sim(&sim, Purpose::Calls)?;
        modem::set_call_waiting(&self.0.system, &sim.modem, on)
            .await
            .map_err(failed)
    }

    /// Every card in the phone, by slot.
    async fn sims(&self) -> Vec<SimInfo> {
        self.0.look_at_sims().await;
        let settings = self.0.settings();
        let in_use = self.0.sims_in_use();
        let chosen = |purpose| preferred(&in_use, &settings, purpose).map(Sim::id);
        let (calls, messages) = (chosen(Purpose::Calls), chosen(Purpose::Messages));
        let sims = self.0.state().sims.clone();
        sims.into_iter()
            .map(|sim| {
                let id = sim.id();
                SimInfo {
                    name: settings.label(&id, sim.slot),
                    slot: sim.slot,
                    operator: sim.network.operator,
                    in_use: sim.in_use,
                    state: sim.network.state,
                    signal: sim.network.signal,
                    lock: sim.network.lock,
                    retries: sim.network.retries,
                    for_calls: calls.as_ref() == Some(&id),
                    for_messages: messages.as_ref() == Some(&id),
                    id,
                }
            })
            .collect()
    }

    /// An empty name brings the automatic one back.
    async fn set_sim_name(&self, sim: String, name: String) -> Result<()> {
        self.0.sim(&sim)?;
        self.0.change_settings(|settings| {
            if settings.rename(&sim, &name) {
                Ok(())
            } else {
                Err(Error::NoSim("this SIM card has no number".into()))
            }
        })?;
        self.0.emit("NetworkChanged", &()).await;
        self.0.emit("HistoryChanged", &()).await;
        Ok(())
    }

    /// `purpose`: "calls" or "messages"
    async fn set_default_sim(&self, purpose: String, sim: String) -> Result<()> {
        let purpose =
            Purpose::parse(&purpose).ok_or_else(|| Error::Failed("unknown purpose".into()))?;
        self.0.sim(&sim)?;
        self.0.change_settings(|settings| {
            settings.set_preferred(purpose, &sim);
            Ok(())
        })?;
        self.0.emit("NetworkChanged", &()).await;
        Ok(())
    }

    /// Makes a modem with two slots use this card instead of the other one. The
    /// modem restarts, so there is no network for a while.
    async fn use_sim(&self, sim: String) -> Result<()> {
        let sim = self.0.sim(&sim)?;
        if sim.in_use {
            return Ok(());
        }
        if !self.0.state().calls.is_empty() {
            return Err(Error::Busy("a call is in progress".into()));
        }
        modem::use_slot(&self.0.system, &sim.modem, sim.modem_slot)
            .await
            .map_err(failed)
    }

    async fn unlock_sim(&self, pin: String, sim: String) -> Result<()> {
        check_pin(&pin)?;
        // The PIN of one card must never cost an attempt on the other
        let sim = self.0.fresh_sim(&sim).await?;
        modem::unlock_sim(&self.0.system, &sim.modem, &pin)
            .await
            .map_err(failed)?;
        if let Err(error) = modem::enable_if_off(&self.0.system, &sim.modem).await {
            eprintln!("modem not enabled after the SIM PIN: {error}");
        }
        Ok(())
    }

    /// For a card that waits for its PUK: unlocks it and sets a new PIN.
    async fn reset_sim_pin(&self, puk: String, pin: String, sim: String) -> Result<()> {
        // Ten wrong PUKs destroy the card, so nothing doubtful is sent
        if puk.len() != 8 || !puk.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::InvalidNumber("a PUK has 8 digits".into()));
        }
        check_pin(&pin)?;
        let sim = self.0.fresh_sim(&sim).await?;
        if sim.network.lock != modem::LOCK_PUK {
            return Err(Error::Failed("this SIM card does not ask for a PUK".into()));
        }
        modem::reset_pin(&self.0.system, &sim.modem, &puk, &pin)
            .await
            .map_err(failed)?;
        if let Err(error) = modem::enable_if_off(&self.0.system, &sim.modem).await {
            eprintln!("modem not enabled after the PUK: {error}");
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
            telephony.use_modems().await;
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
                telephony.use_modems().await;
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
