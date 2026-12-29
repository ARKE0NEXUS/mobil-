//! Slows down PIN guessing against the settings service.

use std::time::{Duration, Instant};

const FREE_ATTEMPTS: u32 = 5;
const FIRST_WAIT: Duration = Duration::from_secs(30);
const MAX_WAIT: Duration = Duration::from_secs(3600);

#[derive(Debug, Default)]
pub struct Attempts {
    failures: u32,
    blocked_until: Option<Instant>,
}

impl Attempts {
    /// Remaining wait, or `None` when another attempt is allowed.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.blocked_until
            .and_then(|until| until.checked_duration_since(now))
            .filter(|left| !left.is_zero())
    }

    /// From the fifth failure on, each one doubles the wait (30 s up to 1 h).
    pub fn failed(&mut self, now: Instant) {
        self.failures = self.failures.saturating_add(1);
        if self.failures >= FREE_ATTEMPTS {
            let doublings = (self.failures - FREE_ATTEMPTS).min(16);
            self.blocked_until = Some(now + (FIRST_WAIT * (1 << doublings)).min(MAX_WAIT));
        }
    }

    pub fn succeeded(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_five_failures_and_doubles() {
        let now = Instant::now();
        let mut attempts = Attempts::default();
        for _ in 0..4 {
            attempts.failed(now);
            assert_eq!(attempts.wait(now), None);
        }
        attempts.failed(now);
        assert_eq!(attempts.wait(now), Some(FIRST_WAIT));
        assert_eq!(attempts.wait(now + FIRST_WAIT), None);
        attempts.failed(now);
        assert_eq!(attempts.wait(now), Some(FIRST_WAIT * 2));
        for _ in 0..40 {
            attempts.failed(now);
        }
        assert_eq!(attempts.wait(now), Some(MAX_WAIT));
    }

    #[test]
    fn success_clears_the_history() {
        let now = Instant::now();
        let mut attempts = Attempts::default();
        for _ in 0..6 {
            attempts.failed(now);
        }
        attempts.succeeded();
        attempts.failed(now);
        assert_eq!(attempts.wait(now), None);
    }
}
