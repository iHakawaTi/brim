//! The countdown timer on the Time page and in the pill.

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Countdown {
    /// Milliseconds on a monotonic clock when it ends, if running.
    ends_at: Option<u64>,
    /// Remaining time while paused.
    paused_left: Option<u64>,
    /// Everything added so far, for showing how much is left.
    total: u64,
}

impl Countdown {
    pub fn is_running(&self) -> bool {
        self.ends_at.is_some()
    }
    pub fn is_active(&self) -> bool {
        self.ends_at.is_some() || self.paused_left.is_some()
    }

    /// Add minutes. Starts the timer if it was idle.
    pub fn add_minutes(&mut self, now_ms: u64, minutes: u64) {
        let add = minutes * 60_000;
        self.total += add;
        match (self.ends_at, self.paused_left) {
            (Some(end), _) => self.ends_at = Some(end.max(now_ms) + add),
            (None, Some(left)) => self.paused_left = Some(left + add),
            (None, None) => self.ends_at = Some(now_ms + add),
        }
    }

    pub fn toggle_pause(&mut self, now_ms: u64) {
        match (self.ends_at, self.paused_left) {
            (Some(end), _) => {
                self.paused_left = Some(end.saturating_sub(now_ms));
                self.ends_at = None;
            }
            (None, Some(left)) => {
                self.ends_at = Some(now_ms + left);
                self.paused_left = None;
            }
            _ => {}
        }
    }

    pub fn clear(&mut self) {
        *self = Countdown::default();
    }

    pub fn remaining_ms(&self, now_ms: u64) -> u64 {
        match (self.ends_at, self.paused_left) {
            (Some(end), _) => end.saturating_sub(now_ms),
            (None, Some(left)) => left,
            _ => 0,
        }
    }

    /// Whole seconds left, rounded up so "0:00" only shows when it's done.
    pub fn remaining_secs(&self, now_ms: u64) -> u64 {
        self.remaining_ms(now_ms).div_ceil(1000)
    }

    /// What's left as a fraction of everything added, 1.0 down to 0.0.
    pub fn fraction_left(&self, now_ms: u64) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.remaining_ms(now_ms) as f64 / self.total as f64).min(1.0) as f32
    }

    /// True once, the moment a running timer reaches zero; resets it.
    pub fn take_finished(&mut self, now_ms: u64) -> bool {
        if let Some(end) = self.ends_at {
            if now_ms >= end {
                self.clear();
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_down_and_finishes_once() {
        let mut t = Countdown::default();
        assert!(!t.is_active());
        t.add_minutes(1_000, 5);
        assert!(t.is_running());
        assert_eq!(t.remaining_secs(1_000), 300);
        assert_eq!(t.remaining_secs(1_001), 300);
        assert_eq!(t.remaining_secs(2_000), 299);
        assert!(!t.take_finished(300_999));
        assert!(t.take_finished(301_000));
        assert!(!t.is_active());
        assert!(!t.take_finished(400_000));
    }

    #[test]
    fn adding_extends() {
        let mut t = Countdown::default();
        t.add_minutes(0, 5);
        t.add_minutes(60_000, 5);
        assert_eq!(t.remaining_secs(60_000), 540);
    }

    #[test]
    fn fraction_counts_down_from_the_total() {
        let mut t = Countdown::default();
        assert_eq!(t.fraction_left(0), 0.0);
        t.add_minutes(0, 5);
        assert_eq!(t.fraction_left(0), 1.0);
        assert_eq!(t.fraction_left(150_000), 0.5);
        t.add_minutes(150_000, 5); // 7:30 left of 10:00
        assert_eq!(t.fraction_left(150_000), 0.75);
        t.clear();
        assert_eq!(t.fraction_left(0), 0.0);
    }

    #[test]
    fn pause_and_resume() {
        let mut t = Countdown::default();
        t.add_minutes(0, 1);
        t.toggle_pause(20_000);
        assert!(!t.is_running() && t.is_active());
        assert_eq!(t.remaining_secs(90_000), 40);
        t.add_minutes(90_000, 1);
        assert_eq!(t.remaining_secs(90_000), 100);
        t.toggle_pause(100_000);
        assert_eq!(t.remaining_secs(150_000), 50);
    }
}
