//! Calls to the telephony service on the session bus, and its signals.

use mobil_core::telephony::CallState;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Call {
    pub state: CallState,
    pub number: String,
    pub name: String,
    pub seconds: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Network {
    pub has_modem: bool,
    /// MMModemLock, 0 when the SIM is usable
    pub sim_lock: u32,
    pub sim_retries: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Call(Call),
    History,
    Network,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceError {
    Unavailable,
    NoModem,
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
        Some("InvalidNumber") => ServiceError::InvalidNumber,
        Some("Busy") => ServiceError::Busy,
        Some("NoCall") => ServiceError::NoCall,
        Some("ServiceUnknown" | "NameHasNoOwner" | "NoReply") => ServiceError::Unavailable,
        _ => ServiceError::Failed(format!("{name}: {message}")),
    }
}

#[cfg(unix)]
mod platform {
    use super::{classify, Call, CallState, Event, Network, ServiceError};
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
        let (state, number, name, _incoming, seconds): (String, String, String, bool, u32) =
            message.body().deserialize()?;
        Ok(Call {
            state: CallState::parse(&state),
            number,
            name,
            seconds,
        })
    }

    pub fn current_call() -> Result<Call, ServiceError> {
        read_call(&call("CurrentCall", &())?).map_err(explain)
    }

    pub fn network() -> Result<Network, ServiceError> {
        let reply = call("Network", &())?;
        let (state, _operator, _signal, sim_lock, sim_retries): (i32, String, u32, u32, u32) =
            reply.body().deserialize().map_err(explain)?;
        Ok(Network {
            has_modem: state >= 0,
            sim_lock,
            sim_retries,
        })
    }

    pub fn run_code(code: &str) -> Result<String, ServiceError> {
        call("RunCode", &(code,))?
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
                    Some("CallChanged") => handle(Event::Call(read_call(&message)?)),
                    Some("HistoryChanged") => handle(Event::History),
                    Some("NetworkChanged") => handle(Event::Network),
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
    use super::{Call, Event, Network, ServiceError};

    pub fn call<B>(_method: &str, _body: &B) -> Result<(), ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn current_call() -> Result<Call, ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn network() -> Result<Network, ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn run_code(_code: &str) -> Result<String, ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn listen(_handle: impl FnMut(Event)) -> Result<(), ServiceError> {
        Err(ServiceError::Unavailable)
    }
}

pub use platform::{call, current_call, listen, network, run_code};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_errors_are_told_apart() {
        let own = |name: &str| format!("{}.Error.{name}", mobil_core::telephony::SERVICE_NAME);
        assert_eq!(classify(&own("NoModem"), ""), ServiceError::NoModem);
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
