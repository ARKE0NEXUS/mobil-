//! Calls to the telephony service on the session bus, and its signals.

use mobil_core::telephony::CallState;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Call {
    pub state: CallState,
    pub number: String,
    pub name: String,
    pub seconds: u32,
    /// Name of the card, when several are in use
    pub sim: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(unix, derive(serde::Deserialize, zbus::zvariant::Type))]
pub struct Sim {
    pub id: String,
    pub name: String,
    pub slot: u32,
    pub operator: String,
    /// False for a card in a slot that its modem does not use now
    pub in_use: bool,
    /// MMModemState
    pub state: i32,
    pub signal: u32,
    /// MMModemLock, 0 when the SIM is usable
    pub lock: u32,
    pub retries: u32,
    pub for_calls: bool,
    pub for_messages: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Calls,
    History,
    Sims,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceError {
    Unavailable,
    NoModem,
    NoSim,
    InvalidNumber,
    Busy,
    NoCall,
    Failed(String),
}

/// Maps a D-Bus error name and message to what the UI can explain.
#[cfg_attr(not(unix), allow(dead_code))]
fn classify(name: &str, message: &str) -> ServiceError {
    let own = name
        .strip_prefix(mobil_core::telephony::SERVICE_NAME)
        .and_then(|rest| rest.strip_prefix(".Error."));
    match own.or_else(|| name.rsplit('.').next()) {
        Some("NoModem") => ServiceError::NoModem,
        Some("NoSim") => ServiceError::NoSim,
        Some("InvalidNumber") => ServiceError::InvalidNumber,
        Some("Busy") => ServiceError::Busy,
        Some("NoCall") => ServiceError::NoCall,
        Some("ServiceUnknown" | "NameHasNoOwner" | "NoReply") => ServiceError::Unavailable,
        _ => ServiceError::Failed(format!("{name}: {message}")),
    }
}

#[cfg(unix)]
mod platform {
    use super::{classify, Call, CallState, Event, ServiceError, Sim};
    use mobil_core::telephony::{SERVICE_NAME, SERVICE_PATH};
    use zbus::blocking::{Connection, MessageIterator};
    use zbus::message::Type;
    use zbus::zvariant::DynamicType;
    use zbus::MatchRule;

    fn explain(error: zbus::Error) -> ServiceError {
        match error {
            zbus::Error::MethodError(name, message, _) => {
                classify(name.as_str(), message.as_deref().unwrap_or_default())
            }
            // No bus at all, e.g. on a development machine
            zbus::Error::InputOutput(_) | zbus::Error::Address(_) => ServiceError::Unavailable,
            other => ServiceError::Failed(other.to_string()),
        }
    }

    pub fn call<B>(method: &str, body: &B) -> Result<zbus::Message, ServiceError>
    where
        B: serde::Serialize + DynamicType,
    {
        Connection::session()
            .and_then(|bus| {
                bus.call_method(
                    Some(SERVICE_NAME),
                    SERVICE_PATH,
                    Some(SERVICE_NAME),
                    method,
                    body,
                )
            })
            .map_err(explain)
    }

    fn read_call(message: &zbus::Message) -> zbus::Result<Call> {
        let body = message.body();
        let (state, number, name, _incoming, seconds, sim) =
            body.deserialize::<(String, String, String, bool, u32, String)>()?;
        Ok(Call {
            state: CallState::parse(&state),
            number,
            name,
            seconds,
            sim,
        })
    }

    pub fn current_call() -> Result<Call, ServiceError> {
        read_call(&call("CurrentCall", &())?).map_err(explain)
    }

    pub fn other_call() -> Result<Call, ServiceError> {
        read_call(&call("OtherCall", &())?).map_err(explain)
    }

    pub fn sims() -> Result<Vec<Sim>, ServiceError> {
        call("Sims", &())?.body().deserialize().map_err(explain)
    }

    pub fn call_waiting(sim: &str) -> Result<bool, ServiceError> {
        call("CallWaiting", &(sim,))?
            .body()
            .deserialize()
            .map_err(explain)
    }

    /// Time, sent by the user, read, number, text. Returns how many were new
    pub fn import_messages(
        messages: &[(u64, bool, bool, &str, &str)],
    ) -> Result<u32, ServiceError> {
        call("ImportMessages", &(messages,))?
            .body()
            .deserialize()
            .map_err(explain)
    }

    /// Text, whether it waits for an answer, and the card it came to
    pub fn operator_text() -> Result<(String, bool, String), ServiceError> {
        call("OperatorText", &())?
            .body()
            .deserialize()
            .map_err(explain)
    }

    /// `RunCode` or `AnswerCode`: the operator's text, and whether it waits for an answer
    pub fn ask_operator(
        method: &str,
        text: &str,
        sim: &str,
    ) -> Result<(String, bool), ServiceError> {
        call(method, &(text, sim))?
            .body()
            .deserialize()
            .map_err(explain)
    }

    /// Blocks while the bus is there.
    pub fn listen(mut handle: impl FnMut(Event)) -> Result<(), ServiceError> {
        let mut run = || -> zbus::Result<()> {
            let bus = Connection::session()?;
            let rule = MatchRule::builder()
                .msg_type(Type::Signal)
                .interface(SERVICE_NAME)?
                .path(SERVICE_PATH)?
                .build();
            for message in MessageIterator::for_match_rule(rule, &bus, Some(64))? {
                let message = message?;
                let header = message.header();
                match header.member().map(|member| member.as_str()) {
                    Some("CallChanged") => handle(Event::Calls),
                    Some("HistoryChanged") => handle(Event::History),
                    Some("NetworkChanged") => handle(Event::Sims),
                    _ => {}
                }
            }
            Ok(())
        };
        run().map_err(explain)
    }
}

#[cfg(not(unix))]
mod platform {
    use super::{Call, Event, ServiceError, Sim};

    pub fn call<B>(_method: &str, _body: &B) -> Result<(), ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn current_call() -> Result<Call, ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn other_call() -> Result<Call, ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn sims() -> Result<Vec<Sim>, ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn call_waiting(_sim: &str) -> Result<bool, ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn import_messages(
        _messages: &[(u64, bool, bool, &str, &str)],
    ) -> Result<u32, ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn operator_text() -> Result<(String, bool, String), ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn ask_operator(
        _method: &str,
        _text: &str,
        _sim: &str,
    ) -> Result<(String, bool), ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn listen(_handle: impl FnMut(Event)) -> Result<(), ServiceError> {
        Err(ServiceError::Unavailable)
    }
}

pub use platform::{
    ask_operator, call, call_waiting, current_call, import_messages, listen, operator_text,
    other_call, sims,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_errors_are_told_apart() {
        let own = |name: &str| format!("{}.Error.{name}", mobil_core::telephony::SERVICE_NAME);
        assert_eq!(classify(&own("NoModem"), ""), ServiceError::NoModem);
        assert_eq!(classify(&own("NoSim"), ""), ServiceError::NoSim);
        assert_eq!(classify(&own("Busy"), ""), ServiceError::Busy);
        assert_eq!(
            classify("org.freedesktop.DBus.Error.ServiceUnknown", ""),
            ServiceError::Unavailable
        );
        assert!(matches!(
            classify(&own("Failed"), "x"),
            ServiceError::Failed(_)
        ));
    }
}
