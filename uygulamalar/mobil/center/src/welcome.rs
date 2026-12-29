//! When the first-start guide opens.

use mobil_core::emergency::config_dir;

#[derive(Debug, PartialEq, Eq)]
pub enum Start {
    /// Guide was finished and the PIN is personal
    Skip,
    Step(i32),
}

/// Step that asks for a new PIN (see ui/welcome.slint).
pub const PIN_STEP: i32 = 3;

/// The guide returns at every start until the factory PIN is replaced.
pub fn decide(seen: bool, factory_pin: bool) -> Start {
    match (seen, factory_pin) {
        (false, _) => Start::Step(0),
        (true, true) => Start::Step(PIN_STEP),
        (true, false) => Start::Skip,
    }
}

pub fn was_seen() -> bool {
    config_dir().is_some_and(|dir| dir.join("welcome-seen").exists())
}

pub fn mark_seen() {
    let written = config_dir()
        .ok_or_else(|| std::io::Error::other("no configuration directory"))
        .and_then(|dir| {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("welcome-seen"), "1\n")
        });
    if let Err(error) = written {
        eprintln!("mobil-center: welcome marker: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_returns_until_the_pin_is_personal() {
        assert_eq!(decide(false, true), Start::Step(0));
        assert_eq!(decide(false, false), Start::Step(0));
        assert_eq!(decide(true, true), Start::Step(PIN_STEP));
        assert_eq!(decide(true, false), Start::Skip);
    }
}
