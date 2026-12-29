//! Warnings that the mobile network broadcasts to every phone in an area. The channels are
//! those of 3GPP TS 23.041, with the meaning they have in Turkey.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// From the state; cannot be turned off
    National,
    /// Life is in danger
    Danger,
    /// Someone is lost or was abducted
    Missing,
}

impl Level {
    /// Fills the screen and is heard even when the phone is silent
    pub fn is_urgent(self) -> bool {
        self != Self::Missing
    }
}

/// First and last channel to listen to. The test channels are left out. The second range
/// repeats the warnings in another language, for people who do not read Turkish.
pub fn channels(turkish: bool) -> &'static [(u32, u32)] {
    const ALL: [(u32, u32); 2] = [(4370, 4379), (4383, 4392)];
    if turkish {
        &ALL[..1]
    } else {
        &ALL
    }
}

pub fn level(channel: u32) -> Option<Level> {
    match channel {
        4370 | 4383 => Some(Level::National),
        4371..=4378 | 4384..=4391 => Some(Level::Danger),
        4379 | 4392 => Some(Level::Missing),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_channel_we_listen_to_has_a_level() {
        for (first, last) in channels(false) {
            assert!((*first..=*last).all(|channel| level(channel).is_some()));
        }
        assert_eq!(channels(true), [(4370, 4379)]);
    }

    #[test]
    fn tests_and_other_broadcasts_are_not_warnings() {
        for channel in [50, 919, 4369, 4380, 4382, 4393, 4395] {
            assert_eq!(level(channel), None);
        }
        assert!(level(4370).unwrap().is_urgent());
        assert!(!level(4379).unwrap().is_urgent());
    }
}
