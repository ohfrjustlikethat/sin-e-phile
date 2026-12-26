//! Phase 22: when the Films and TV index is built, kept and let go. Built at launch and again at every catalogue
//! refresh, it cost 5 to 8 s of queries and about 60 MB a build whether or not anyone browsed (Phase 22's baseline:
//! three builds in a launch's first 80 seconds). Now it is built when first asked for; a refresh only marks it stale,
//! and the next use builds a fresh one while the old one still serves; and it is let go after `IDLE_SECS` unused, so a
//! person who never opens Films or TV never pays for it.

/// How long an unused index is kept.
pub const IDLE_SECS: u64 = 600;

/// The state of the one index. Times are seconds on any steady clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Holding {
    built: bool,
    building: bool,
    /// The catalogue's generation the index was built from, and the latest one.
    have: u64,
    wanted: u64,
    last_used: Option<u64>,
}

impl Holding {
    /// Nothing built, nothing asked (a `const` so it can sit in a static).
    pub const fn new() -> Self {
        Self {
            built: false,
            building: false,
            have: 0,
            wanted: 0,
            last_used: None,
        }
    }

    /// Asked for at `now`: the generation to build, when a build should start (nothing built, or built from an older
    /// catalogue, and none building).
    pub fn asked(&mut self, now: u64) -> Option<u64> {
        self.last_used = Some(now);
        if self.building || (self.built && self.have == self.wanted) {
            return None;
        }
        self.building = true;
        Some(self.wanted)
    }

    /// The catalogue changed: whatever is built, or being built, is from before.
    pub fn refreshed(&mut self) {
        self.wanted += 1;
    }

    /// A build of `generation` ended.
    pub fn finished(&mut self, generation: u64, ok: bool) {
        self.building = false;
        if ok {
            self.built = true;
            self.have = generation;
        }
    }

    /// Whether what is built is from an older catalogue.
    pub fn stale(&self) -> bool {
        self.built && self.have < self.wanted
    }

    /// The periodic look at `now`: whether to let the index go (built, not building, unused for `IDLE_SECS`).
    pub fn idle(&mut self, now: u64) -> bool {
        let drop = self.built
            && !self.building
            && self
                .last_used
                .is_some_and(|t| now.saturating_sub(t) >= IDLE_SECS);
        if drop {
            self.built = false;
        }
        drop
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_built_until_asked_and_once_while_building() {
        let mut h = Holding::default();
        assert!(!h.idle(10_000), "nothing to let go");
        assert_eq!(h.asked(0), Some(0));
        assert_eq!(h.asked(1), None, "one build at a time");
        h.finished(0, true);
        assert_eq!(h.asked(2), None, "built and current");
    }

    #[test]
    fn a_refresh_makes_it_stale_and_the_next_use_rebuilds() {
        let mut h = Holding::default();
        h.asked(0);
        h.finished(0, true);
        h.refreshed();
        assert!(h.stale());
        assert_eq!(h.asked(5), Some(1));
        h.finished(1, true);
        assert!(!h.stale());
    }

    #[test]
    fn a_refresh_during_a_build_leaves_it_stale_after() {
        let mut h = Holding::default();
        assert_eq!(h.asked(0), Some(0));
        h.refreshed();
        h.finished(0, true);
        assert!(h.stale(), "built from the catalogue before the refresh");
        assert_eq!(h.asked(1), Some(1));
    }

    #[test]
    fn unused_for_ten_minutes_it_is_let_go_and_built_again_when_asked() {
        let mut h = Holding::default();
        h.asked(0);
        h.finished(0, true);
        assert!(!h.idle(IDLE_SECS - 1));
        assert!(h.idle(IDLE_SECS));
        assert_eq!(h.asked(IDLE_SECS + 1), Some(0), "asked again: built again");
    }

    #[test]
    fn a_failed_build_is_tried_again_when_next_asked() {
        let mut h = Holding::default();
        h.asked(0);
        h.finished(0, false);
        assert_eq!(h.asked(1), Some(0));
    }
}
