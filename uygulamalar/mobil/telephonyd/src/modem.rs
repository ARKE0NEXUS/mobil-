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
pub const CELL_BROADCAST: &str = "org.freedesktop.ModemManager1.Modem.CellBroadcast";
pub const CBM: &str = "org.freedesktop.ModemManager1.Cbm";
pub const CALL: &str = "org.freedesktop.ModemManager1.Call";
pub const SMS: &str = "org.freedesktop.ModemManager1.Sms";
pub const USSD: &str = "org.freedesktop.ModemManager1.Modem.Modem3gpp.Ussd";
/// MMModem3gppUssdSessionState: the operator waits for the user
const USSD_WAITS: u32 = 3;
const SIM: &str = "org.freedesktop.ModemManager1.Sim";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const OBJECTS: &str = "org.freedesktop.DBus.ObjectManager";

/// MMModemState
const DISABLED: i32 = 3;
const ENABLED: i32 = 6;
/// MMModemLock
const LOCK_NONE: u32 = 1;
const LOCK_PIN2: u32 = 3;
pub const LOCK_PUK: u32 = 4;
const LOCK_PUK2: u32 = 5;
/// MMSmsState
const SMS_RECEIVED: u32 = 3;
/// MMCbmState
const CBM_RECEIVED: u32 = 2;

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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Network {
    /// MMModemState; -1 when the modem failed or the card is not in use
    pub state: i32,
    pub operator: String,
    /// Percent
    pub signal: u32,
    /// MMModemLock the SIM waits for, 0 when it is usable
    pub lock: u32,
    /// Attempts left for that lock
    pub retries: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Modem {
    pub path: OwnedObjectPath,
    /// MMModemState
    pub state: i32,
    pub voice: bool,
}

/// A card in the phone. Two modems use one card each at the same time; one modem
/// with two slots uses only the card in its primary slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sim {
    pub modem: OwnedObjectPath,
    /// Position in the phone, from 1, counted over all modems
    pub slot: u32,
    /// Position in its modem, from 1
    pub modem_slot: u32,
    /// Empty when the modem does not tell
    pub iccid: String,
    pub in_use: bool,
    pub network: Network,
}

impl Sim {
    /// Names the card on the service's bus interface
    pub fn id(&self) -> String {
        if self.iccid.is_empty() {
            format!("slot-{}", self.slot)
        } else {
            self.iccid.clone()
        }
    }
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

fn paths(properties: &Properties, name: &str) -> Vec<OwnedObjectPath> {
    properties
        .get(name)
        .and_then(|value| value.try_clone().ok()?.try_into().ok())
        .unwrap_or_default()
}

/// In an order that survives a restart of a modem: its path changes, its device does not.
async fn objects(bus: &Connection) -> Vec<(OwnedObjectPath, HashMap<String, Properties>)> {
    let root = ObjectPath::from_static_str_unchecked(ROOT);
    let reply = call(bus, &root, OBJECTS, "GetManagedObjects", &()).await;
    let objects: Objects = match reply.and_then(|reply| reply.body().deserialize()) {
        Ok(objects) => objects,
        Err(error) => {
            eprintln!("modem list unavailable: {error}");
            return Vec::new();
        }
    };
    let mut modems: Vec<_> = objects
        .into_iter()
        .filter(|(_, interfaces)| interfaces.contains_key(MODEM))
        .collect();
    modems.sort_by_key(|(path, interfaces)| (text(&interfaces[MODEM], "Device"), path.to_string()));
    modems
}

pub async fn list(bus: &Connection) -> Vec<Modem> {
    objects(bus)
        .await
        .into_iter()
        .map(|(path, interfaces)| Modem {
            path,
            state: signed(&interfaces[MODEM], "State"),
            voice: interfaces.contains_key(VOICE),
        })
        .collect()
}

fn network(facts: &Properties, radio: Option<&Properties>) -> Network {
    let lock = match unsigned(facts, "UnlockRequired") {
        // The second PIN only guards a few settings: calls work without it
        LOCK_NONE | LOCK_PIN2 | LOCK_PUK2 => 0,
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
    Network {
        state: signed(facts, "State"),
        // The radio is missing until the SIM is unlocked
        operator: radio.map_or_else(String::new, |radio| text(radio, "OperatorName")),
        signal: signal.0,
        lock,
        retries: retries.get(&lock).copied().unwrap_or_default(),
    }
}

/// Every card in the phone, by slot.
pub async fn sims(bus: &Connection) -> Vec<Sim> {
    let mut sims = Vec::new();
    let mut slots_before = 0;
    for (modem, interfaces) in objects(bus).await {
        let facts = &interfaces[MODEM];
        let mut cards = paths(facts, "SimSlots");
        let mut primary = unsigned(facts, "PrimarySimSlot");
        if cards.is_empty() || primary == 0 {
            // The modem does not know about slots
            primary = 1;
            cards = facts
                .get("Sim")
                .and_then(|value| value.try_clone().ok()?.try_into().ok())
                .into_iter()
                .collect();
        }
        for (modem_slot, card) in (1..).zip(&cards) {
            if card.as_str() == "/" {
                continue;
            }
            let about = properties(bus, card, SIM).await.unwrap_or_default();
            let in_use = modem_slot == primary;
            sims.push(Sim {
                modem: modem.clone(),
                slot: slots_before + modem_slot,
                modem_slot,
                iccid: text(&about, "SimIdentifier"),
                in_use,
                network: if in_use {
                    network(facts, interfaces.get(MODEM_3GPP))
                } else {
                    Network {
                        state: -1,
                        operator: text(&about, "OperatorName"),
                        ..Default::default()
                    }
                },
            });
        }
        slots_before += u32::try_from(cards.len()).unwrap_or(0).max(1);
    }
    sims
}

/// The modem restarts with the card in that slot and gets a new path.
pub async fn use_slot(bus: &Connection, modem: &OwnedObjectPath, slot: u32) -> Result<()> {
    call(bus, modem, MODEM, "SetPrimarySimSlot", &(slot,))
        .await
        .map(drop)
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

async fn active_sim(bus: &Connection, modem: &OwnedObjectPath) -> Result<OwnedObjectPath> {
    properties(bus, modem, MODEM)
        .await?
        .get("Sim")
        .ok_or(zbus::Error::MissingField)?
        .try_clone()
        .map_err(zbus::Error::from)?
        .try_into()
        .map_err(zbus::Error::from)
}

pub async fn unlock_sim(bus: &Connection, modem: &OwnedObjectPath, pin: &str) -> Result<()> {
    let sim = active_sim(bus, modem).await?;
    call(bus, &sim, SIM, "SendPin", &(pin,)).await.map(drop)
}

/// Unlocks a card that had too many wrong PINs, and gives it a new PIN.
pub async fn reset_pin(
    bus: &Connection,
    modem: &OwnedObjectPath,
    puk: &str,
    pin: &str,
) -> Result<()> {
    let sim = active_sim(bus, modem).await?;
    call(bus, &sim, SIM, "SendPuk", &(puk, pin)).await.map(drop)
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

/// Puts the active call of this modem on hold and takes the waiting one, or else the one
/// that was on hold. With a single call it only holds or resumes it.
pub async fn hold_and_accept(bus: &Connection, modem: &OwnedObjectPath) -> Result<()> {
    call(bus, modem, VOICE, "HoldAndAccept", &())
        .await
        .map(drop)
}

/// Asks the network whether a second caller is announced during a call.
pub async fn call_waiting(bus: &Connection, modem: &OwnedObjectPath) -> Result<bool> {
    call(bus, modem, VOICE, "CallWaitingQuery", &())
        .await?
        .body()
        .deserialize()
}

pub async fn set_call_waiting(bus: &Connection, modem: &OwnedObjectPath, on: bool) -> Result<()> {
    call(bus, modem, VOICE, "CallWaitingSetup", &(on,))
        .await
        .map(drop)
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

/// A warning that the network broadcasts. It is repeated with the same numbers for as long
/// as it is valid.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Broadcast {
    pub channel: u32,
    pub code: u32,
    pub update: u32,
    pub text: String,
}

/// Fails when the modem cannot receive broadcasts.
pub async fn listen_to_channels(
    bus: &Connection,
    modem: &OwnedObjectPath,
    wanted: &[(u32, u32)],
) -> Result<()> {
    let facts = properties(bus, modem, CELL_BROADCAST).await?;
    let current: Vec<(u32, u32)> = facts
        .get("Channels")
        .and_then(|value| value.try_clone().ok()?.try_into().ok())
        .unwrap_or_default();
    let heard = |(first, last): &(u32, u32)| {
        let mut ranges = current.iter();
        ranges.any(|(from, to)| from <= first && last <= to)
    };
    if wanted.iter().all(heard) {
        return Ok(());
    }
    call(bus, modem, CELL_BROADCAST, "SetChannels", &(wanted,))
        .await
        .map(drop)
}

pub async fn broadcasts(bus: &Connection, modem: &OwnedObjectPath) -> Result<Vec<OwnedObjectPath>> {
    call(bus, modem, CELL_BROADCAST, "List", &())
        .await?
        .body()
        .deserialize()
}

/// `None` while parts are missing.
pub async fn received_broadcast(
    bus: &Connection,
    path: &OwnedObjectPath,
) -> Result<Option<Broadcast>> {
    let facts = properties(bus, path, CBM).await?;
    Ok(
        (unsigned(&facts, "State") == CBM_RECEIVED).then(|| Broadcast {
            channel: unsigned(&facts, "Channel"),
            code: unsigned(&facts, "MessageCode"),
            update: unsigned(&facts, "Update"),
            text: text(&facts, "Text"),
        }),
    )
}

pub async fn delete_broadcast(
    bus: &Connection,
    modem: &OwnedObjectPath,
    path: &OwnedObjectPath,
) -> Result<()> {
    call(bus, modem, CELL_BROADCAST, "Delete", &(path,))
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

/// The operator's text, and whether it waits for an answer.
async fn ussd_reply(
    bus: &Connection,
    modem: &OwnedObjectPath,
    method: &str,
    text: &str,
) -> Result<(String, bool)> {
    let reply = call(bus, modem, USSD, method, &(text,)).await?;
    let state = unsigned(&properties(bus, modem, USSD).await?, "State");
    Ok((reply.body().deserialize()?, state == USSD_WAITS))
}

pub async fn ussd(bus: &Connection, modem: &OwnedObjectPath, code: &str) -> Result<(String, bool)> {
    // A menu that nobody closed would refuse the new code
    if unsigned(&properties(bus, modem, USSD).await?, "State") == USSD_WAITS {
        cancel_ussd(bus, modem).await?;
    }
    ussd_reply(bus, modem, "Initiate", code).await
}

pub async fn answer_ussd(
    bus: &Connection,
    modem: &OwnedObjectPath,
    text: &str,
) -> Result<(String, bool)> {
    ussd_reply(bus, modem, "Respond", text).await
}

pub async fn cancel_ussd(bus: &Connection, modem: &OwnedObjectPath) -> Result<()> {
    call(bus, modem, USSD, "Cancel", &()).await.map(drop)
}
