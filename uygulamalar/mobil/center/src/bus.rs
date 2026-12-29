//! Calls to the settings service (system bus) and the shell (session bus).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub factory_pin: bool,
    pub firewall: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceError {
    Unavailable,
    WrongPin,
    WeakPin,
    /// Seconds until the next attempt
    Blocked(u64),
    Failed(String),
}

/// Maps a D-Bus error name and message to what the UI can explain.
#[cfg_attr(not(unix), allow(dead_code))]
fn classify(name: &str, message: &str) -> ServiceError {
    let own = name
        .strip_prefix(mobil_core::SERVICE_NAME)
        .and_then(|rest| rest.strip_prefix(".Error."));
    match own {
        Some("WrongPin") => ServiceError::WrongPin,
        Some("WeakPin") => ServiceError::WeakPin,
        Some("Blocked") => ServiceError::Blocked(message.parse().unwrap_or(60)),
        Some(_) => ServiceError::Failed(format!("{name}: {message}")),
        None => match name.rsplit('.').next() {
            Some("ServiceUnknown" | "NameHasNoOwner" | "NoReply" | "SpawnFailed") => {
                ServiceError::Unavailable
            }
            _ => ServiceError::Failed(format!("{name}: {message}")),
        },
    }
}

#[cfg(unix)]
mod platform {
    use super::{classify, ServiceError, Status};
    use mobil_core::{SERVICE_NAME, SERVICE_PATH};
    use zbus::blocking::Connection;
    use zbus::zvariant::DynamicType;

    const SHELL_NAME: &str = "io.github.arke0nexus.mobil.Notifications";
    const SHELL_PATH: &str = "/io/github/arke0nexus/mobil/Notifications";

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

    fn call<B>(method: &str, body: &B) -> Result<zbus::Message, ServiceError>
    where
        B: serde::Serialize + DynamicType,
    {
        Connection::system()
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

    pub fn status() -> Result<Status, ServiceError> {
        let reply = call("Status", &())?;
        let (factory_pin, firewall) = reply.body().deserialize().map_err(explain)?;
        Ok(Status {
            factory_pin,
            firewall,
        })
    }

    pub fn change_pin(current: &str, new: &str) -> Result<(), ServiceError> {
        call("ChangePin", &(current, new)).map(drop)
    }

    pub fn set_firewall(pin: &str, enabled: bool) -> Result<(), ServiceError> {
        call("SetFirewall", &(pin, enabled)).map(drop)
    }

    pub fn factory_reset(pin: &str) -> Result<(), ServiceError> {
        call("FactoryReset", &(pin,)).map(drop)
    }

    pub fn open_quick_settings() -> Result<(), ServiceError> {
        Connection::session()
            .and_then(|bus| {
                bus.call_method(
                    Some(SHELL_NAME),
                    SHELL_PATH,
                    Some(SHELL_NAME),
                    "OpenDrawer",
                    &(),
                )
            })
            .map(drop)
            .map_err(explain)
    }
}

#[cfg(not(unix))]
mod platform {
    use super::{ServiceError, Status};

    pub fn status() -> Result<Status, ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn change_pin(_current: &str, _new: &str) -> Result<(), ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn set_firewall(_pin: &str, _enabled: bool) -> Result<(), ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn factory_reset(_pin: &str) -> Result<(), ServiceError> {
        Err(ServiceError::Unavailable)
    }
    pub fn open_quick_settings() -> Result<(), ServiceError> {
        Err(ServiceError::Unavailable)
    }
}

pub use platform::{change_pin, factory_reset, open_quick_settings, set_firewall, status};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_errors_are_told_apart() {
        let own = |name: &str| format!("{}.Error.{name}", mobil_core::SERVICE_NAME);
        assert_eq!(classify(&own("WrongPin"), ""), ServiceError::WrongPin);
        assert_eq!(classify(&own("WeakPin"), ""), ServiceError::WeakPin);
        assert_eq!(classify(&own("Blocked"), "31"), ServiceError::Blocked(31));
        assert_eq!(
            classify("org.freedesktop.DBus.Error.ServiceUnknown", "x"),
            ServiceError::Unavailable
        );
        assert!(matches!(
            classify("org.freedesktop.DBus.Error.AccessDenied", "x"),
            ServiceError::Failed(_)
        ));
    }
}
