//! Names shared by the telephony service, the phone app and the lock screen.

pub const SERVICE_NAME: &str = "io.github.arke0nexus.mobil.Telephony";
pub const SERVICE_PATH: &str = "/io/github/arke0nexus/mobil/Telephony";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CallState {
    /// No call
    #[default]
    None,
    Dialing,
    /// The other side rings
    Alerting,
    /// This phone rings
    Incoming,
    Active,
    Held,
}

impl CallState {
    const NAMES: [(Self, &'static str); 6] = [
        (Self::None, "none"),
        (Self::Dialing, "dialing"),
        (Self::Alerting, "alerting"),
        (Self::Incoming, "incoming"),
        (Self::Active, "active"),
        (Self::Held, "held"),
    ];

    pub fn as_str(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(state, _)| *state == self)
            .map_or("none", |(_, name)| name)
    }

    pub fn parse(name: &str) -> Self {
        Self::NAMES
            .iter()
            .find(|(_, known)| *known == name)
            .map_or(Self::None, |(state, _)| *state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_survive_the_bus() {
        for (state, name) in CallState::NAMES {
            assert_eq!(state.as_str(), name);
            assert_eq!(CallState::parse(name), state);
        }
        assert_eq!(CallState::parse("?"), CallState::None);
    }
}
