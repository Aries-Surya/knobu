//! Low-level system utilities: hardware debounce filter for mouse switches & key chatter.

use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Debouncer {
    threshold: Duration,
    last_release: HashMap<u16, Instant>,
}

impl Debouncer {
    pub fn new(threshold_ms: u64) -> Self {
        Self {
            threshold: Duration::from_millis(threshold_ms),
            last_release: HashMap::new(),
        }
    }

    /// Returns `true` if the event should be allowed, `false` if suppressed as bounce/chatter.
    pub fn allow_at(&mut self, code: u16, value: i32, now: Instant) -> bool {
        if self.threshold.is_zero() {
            return true;
        }
        if value == 0 {
            self.last_release.insert(code, now);
            return true;
        }
        if value == 1 {
            if let Some(prev) = self.last_release.get(&code) {
                if now.duration_since(*prev) < self.threshold {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppresses_bounce_within_threshold() {
        let mut d = Debouncer::new(50);
        let t0 = Instant::now();
        assert!(d.allow_at(272, 1, t0));
        assert!(d.allow_at(272, 0, t0 + Duration::from_millis(10)));
        // Bounce 20ms after release -> suppressed
        assert!(!d.allow_at(272, 1, t0 + Duration::from_millis(30)));
        // Legitimate press 100ms after release -> allowed
        assert!(d.allow_at(272, 1, t0 + Duration::from_millis(110)));
    }
}
