//! Appendix F, I18: the display is kept awake while a film plays, and allowed to sleep once it has been paused ten
//! minutes (a pause to make tea keeps the picture; a film forgotten on pause lets the screen go dark).

/// How long a pause keeps the display awake (seconds).
pub const PAUSE_GRACE: f64 = 600.0;

/// Remembers when the current pause began.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Awake {
    paused_since: Option<f64>,
}

impl Awake {
    /// Whether the display must stay awake at `now` (seconds), given whether a film is open and whether it is paused.
    pub fn update(&mut self, open: bool, paused: bool, now: f64) -> bool {
        if !open {
            self.paused_since = None;
            return false;
        }
        if !paused {
            self.paused_since = None;
            return true;
        }
        let since = *self.paused_since.get_or_insert(now);
        now - since < PAUSE_GRACE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playing_keeps_it_awake_and_a_long_pause_lets_it_sleep() {
        let mut a = Awake::default();
        assert!(!a.update(false, false, 0.0), "nothing open");
        assert!(a.update(true, false, 10.0), "playing");
        assert!(a.update(true, true, 20.0), "just paused");
        assert!(
            a.update(true, true, 20.0 + PAUSE_GRACE - 1.0),
            "nine minutes fifty-nine in"
        );
        assert!(
            !a.update(true, true, 20.0 + PAUSE_GRACE),
            "ten minutes paused"
        );
        assert!(a.update(true, false, 1_000.0), "playing again");
        assert!(
            a.update(true, true, 1_001.0),
            "a new pause starts its own ten minutes"
        );
        assert!(!a.update(false, true, 1_002.0), "closed");
        assert!(
            a.update(true, true, 5_000.0),
            "reopened paused: a fresh pause"
        );
    }
}
