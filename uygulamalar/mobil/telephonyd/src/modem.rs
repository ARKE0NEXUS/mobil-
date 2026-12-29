//! The parts of the ModemManager D-Bus API that calls and messages need.

use std::collections::HashMap;
use zbus::zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Message, Result};

pub const NAME: &str = "org.freedesktop.ModemManager1";
pub const ROOT: &str = "/org/freedesktop/ModemManager1";
pub const MODEM: &str = "org.freedesktop.ModemManager1.Modem";
pub const MODEM_3GPP: &str = "org.freedesktop.ModemManager1.Modem.Modem3gpp";
pub const VOICE: &str = "org.freedesktop.ModemManager1.Modem.Voice";
pub const MESSAGING: &str = "org.freedesktop.ModemManager1.Modem.Messaging";
pub const CALL: &str = "org.freedesktop.ModemManager1.Call";
pub const SMS: &str = "org.freedesktop.ModemManager1.Sms";
const USSD: &str = "org.freedesktop.ModemManager1.Modem.Modem3gpp.Ussd";
const SIM: &str = "org.freedesktop.ModemManager1.Sim";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const OBJECTS: &str = "org.freedesktop.DBus.ObjectManager";

/// MMModemState
const DISABLED: i32 = 3;
const ENABLED: i32 = 6;
/// MMModemLock
const LOCK_NONE: u32 = 1;
/// MMSmsState
const SMS_RECEIVED: u32 = 3;

type Properties = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

/// MMCallState, limited to what the service tells apart
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Dialing,
    Alerting,
    /// Rings here, also while another call is active
    Incoming,
    Active,
    Held,
    Ended,
}

pub struct CallFacts {
    pub phase: Phase,
    pub incoming: bool,
    pub number: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Network {
    /// MMModemState; -1 also when there is no modem
    pub state: i32,
    pub operator: String,
    /// Percent
    pub signal: u32,
    /// MMModemLock the SIM waits for, 0 when it is usable
    pub lock: u32,
    /// Attempts left for that lock
    pub retries: u32,
}

fn text(properties: &Properties, name: &str) -> String {
    match properties.get(name).map(|value| &**value) {
        Some(Value::Str(text)) => text.to_string(),
        _ => String::new(),
    }
}

fn signed(properties: &Properties, name: &str) -> i32 {
    match properties.get(name).map(|value| &**value) {
        Some(Value::I32(number)) => *number,
        _ => 0,
    }
}

fn unsigned(properties: &Properties, name: &str) -> u32 {
    match properties.get(name).map(|value| &**value) {
        Some(Value::U32(number)) => *number,
        _ => 0,
    }
}

async fn call<B>(
    bus: &Connection,
    path: &ObjectPath<'_>,
    interface: &str,
    method: &str,
    body: &B,
) -> Result<Message>
where
    B: serde::Serialize + DynamicType,
{
    bus.call_method(Some(NAME), path, Some(interface), method, body)
        .await
}

async fn properties(
    bus: &Connection,
    path: &ObjectPath<'_>,
    interface: &str,
) -> Result<Properties> {
    call(bus, path, PROPERTIES, "GetAll", &(interface,))
        .await?
        .body()
        .deserialize()
}

/// The first modem, preferring one that can make calls.
pub async fn find(bus: &Connection) -> Option<OwnedObjectPath> {
    let root = ObjectPath::from_static_str_unchecked(ROOT);
    let reply = call(bus, &root, OBJECTS, "GetManagedObjects", &()).await;
    let objects: Objects = match reply.and_then(|reply| reply.body().deserialize()) {
        Ok(objects) => objects,
        Err(error) => {
            eprintln!("modem list unavailable: {error}");
            return None;
        }
    };
    let mut modems: Vec<_> = objects
        .into_iter()
        .filter(|(_, interfaces)| interfaces.contains_key(MODEM))
        .collect();
    modems.sort_by_key(|(path, interfaces)| (!interfaces.contains_key(VOICE), path.to_string()));
    modems.into_iter().next().map(|(path, _)| path)
}

pub async fn network(bus: &Connection, modem: &OwnedObjectPath) -> Result<Network> {
    let facts = properties(bus, modem, MODEM).await?;
    // Missing until the SIM is unlocked
    let radio = properties(bus, modem, MODEM_3GPP).await.unwrap_or_default();
    let lock = match unsigned(&facts, "UnlockRequired") {
        LOCK_NONE => 0,
        other => other,
    };
    let retries: HashMap<u32, u32> = facts
        .get("UnlockRetries")
        .and_then(|value| value.try_clone().ok()?.try_into().ok())
        .unwrap_or_default();
    let signal: (u32, bool) = facts
        .get("SignalQuality")
        .and_then(|value| value.try_clone().ok()?.try_into().ok())
        .unwrap_or_default();
    Ok(Network {
        state: signed(&facts, "State"),
        operator: text(&radio, "OperatorName"),
        signal: signal.0,
        lock,
        retries: retries.get(&lock).copied().unwrap_or_default(),
    })
}

async fn enable(bus: &Connection, modem: &OwnedObjectPath) -> Result<()> {
    call(bus, modem, MODEM, "Enable", &(true,)).await.map(drop)
}

/// Switches a modem on that nothing has switched on yet.
pub async fn enable_if_off(bus: &Connection, modem: &OwnedObjectPath) -> Result<()> {
    let state = signed(&properties(bus, modem, MODEM).await?, "State");
    if state == DISABLED {
        enable(bus, modem).await?;
    }
    Ok(())
}

/// For emergency calls: the radio may be off (airplane mode) or still starting.
pub async fn force_on(bus: &Connection, modem: &OwnedObjectPath) {
    let state = properties(bus, modem, MODEM)
        .await
        .map_or(0, |facts| signed(&facts, "State"));
    if state < ENABLED {
        if let Err(error) = enable(bus, modem).await {
            // The call is tried anyway: some modems allow it without a usable SIM
            eprintln!("modem not enabled before the emergency call: {error}");
        }
    }
}

pub async fn unlock_sim(bus: &Connection, modem: &OwnedObjectPath, pin: &str) -> Result<()> {
    let facts = properties(bus, modem, MODEM).await?;
    let sim: OwnedObjectPath = facts
        .get("Sim")
        .ok_or(zbus::Error::MissingField)?
        .try_clone()
        .map_err(zbus::Error::from)?
        .try_into()
        .map_err(zbus::Error::from)?;
    call(bus, &sim, SIM, "SendPin", &(pin,)).await.map(drop)
}

pub async fn calls(bus: &Connection, modem: &OwnedObjectPath) -> Result<Vec<OwnedObjectPath>> {
    call(bus, modem, VOICE, "ListCalls", &())
        .await?
        .body()
        .deserialize()
}

pub async fn call_facts(bus: &Connection, path: &OwnedObjectPath) -> Result<CallFacts> {
    let facts = properties(bus, path, CALL).await?;
    let incoming = signed(&facts, "Direction") == 1;
    Ok(CallFacts {
        phase: match signed(&facts, "State") {
            2 => Phase::Alerting,
            3 | 6 => Phase::Incoming,
            4 => Phase::Active,
            5 => Phase::Held,
            7 => Phase::Ended,
            // Unknown and dialing; an incoming call may start as unknown
            _ if incoming => Phase::Incoming,
            _ => Phase::Dialing,
        },
        incoming,
        number: text(&facts, "Number"),
    })
}

pub async fn create_call(
    bus: &Connection,
    modem: &OwnedObjectPath,
    number: &str,
) -> Result<OwnedObjectPath> {
    let request = HashMap::from([("number", Value::from(number))]);
    call(bus, modem, VOICE, "CreateCall", &(request,))
        .await?
        .body()
        .deserialize()
}

/// `Start`, `Accept` or `Hangup`
pub async fn control_call(bus: &Connection, path: &OwnedObjectPath, method: &str) -> Result<()> {
    call(bus, path, CALL, method, &()).await.map(drop)
}

pub async fn send_tone(bus: &Connection, path: &OwnedObjectPath, tone: &str) -> Result<()> {
    call(bus, path, CALL, "SendDtmf", &(tone,)).await.map(drop)
}

pub async fn hang_up_all(bus: &Connection, modem: &OwnedObjectPath) -> Result<()> {
    call(bus, modem, VOICE, "HangupAll", &()).await.map(drop)
}

pub async fn delete_call(bus: &Connection, modem: &OwnedObjectPath, path: &OwnedObjectPath) {
    // Already gone on most modems
    let _ = call(bus, modem, VOICE, "DeleteCall", &(path,)).await;
}

pub async fn messages(bus: &Connection, modem: &OwnedObjectPath) -> Result<Vec<OwnedObjectPath>> {
    call(bus, modem, MESSAGING, "List", &())
        .await?
        .body()
        .deserialize()
}

/// Sender and text once every part has arrived.
pub async fn received_message(
    bus: &Connection,
    path: &OwnedObjectPath,
) -> Result<Option<(String, String)>> {
    let facts = properties(bus, path, SMS).await?;
    Ok((unsigned(&facts, "State") == SMS_RECEIVED)
        .then(|| (text(&facts, "Number"), text(&facts, "Text"))))
}

pub async fn delete_message(
    bus: &Connection,
    modem: &OwnedObjectPath,
    path: &OwnedObjectPath,
) -> Result<()> {
    call(bus, modem, MESSAGING, "Delete", &(path,))
        .await
        .map(drop)
}

/// Returns when the network has accepted the message.
pub async fn send_message(
    bus: &Connection,
    modem: &OwnedObjectPath,
    number: &str,
    message: &str,
) -> Result<()> {
    let request = HashMap::from([
        ("number", Value::from(number)),
        ("text", Value::from(message)),
    ]);
    let path: OwnedObjectPath = call(bus, modem, MESSAGING, "Create", &(request,))
        .await?
        .body()
        .deserialize()?;
    let sent = call(bus, &path, SMS, "Send", &()).await.map(drop);
    if let Err(error) = delete_message(bus, modem, &path).await {
        eprintln!("sent message stays on the modem: {error}");
    }
    sent
}

pub async fn ussd(bus: &Connection, modem: &OwnedObjectPath, code: &str) -> Result<String> {
    call(bus, modem, USSD, "Initiate", &(code,))
        .await?
        .body()
        .deserialize()
}
