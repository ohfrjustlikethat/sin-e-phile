//! How much of a film to gather before it plays on, when it had to stop and wait for more of itself.
//!
//! mpv plays on with one second in hand. A stream slower than its film then stops every other second, for as long as it
//! lasts. Each stop soon after another waits for twice as much, so the film stops less often and plays longer at a time.

/// What mpv gathers by itself, in seconds of film, and the most this asks for.
pub(crate) const FIRST: f64 = 1.0;
const MOST: f64 = 10.0;
/// A stop this soon after the last one, in seconds, is the same trouble; one much later is another.
const SOON: f64 = 60.0;
const LATER: f64 = 180.0;
/// A stop this soon after a jump is the jump's: nothing was gathered there yet.
const AFTER_A_JUMP: f64 = 3.0;

#[derive(Debug)]
pub(crate) struct Patience {
    wait: f64,
    last: Option<f64>,
    jumped: Option<f64>,
    /// The film has stopped before, not long ago.
    pub again: bool,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            wait: FIRST,
            last: None,
            jumped: None,
            again: false,
        }
    }
}

impl Patience {
    /// It starts playing somewhere else, at `now` seconds.
    pub fn jumped(&mut self, now: f64) {
        self.jumped = Some(now);
    }

    /// It stops at `now` for want of more. Says how much to gather first.
    pub fn stopped(&mut self, now: f64) -> f64 {
        if self.jumped.is_some_and(|at| now - at < AFTER_A_JUMP) {
            return self.wait;
        }
        let since = self.last.map_or(f64::INFINITY, |at| now - at);
        self.again = since < LATER;
        self.wait = if since < SOON {
            (self.wait * 2.0).min(MOST)
        } else if self.again {
            self.wait
        } else {
            FIRST
        };
        self.last = Some(now);
        self.wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_that_keeps_stopping_gathers_more_each_time() {
        let mut p = Patience::default();
        let waits = [20.0, 24.0, 31.0, 45.0, 80.0, 130.0].map(|at| (p.stopped(at), p.again));
        assert_eq!(
            waits,
            [
                (1.0, false),
                (2.0, true),
                (4.0, true),
                (8.0, true),
                (10.0, true),
                (10.0, true)
            ]
        );
        // Two minutes without a stop: as much as last time. Long after, it is the first again.
        assert_eq!((p.stopped(250.0), p.again), (10.0, true));
        assert_eq!((p.stopped(600.0), p.again), (1.0, false));
    }

    #[test]
    fn jumping_about_is_not_a_film_that_keeps_stopping() {
        let mut p = Patience::default();
        for at in [10.0, 20.0, 30.0, 40.0] {
            p.jumped(at);
            assert_eq!((p.stopped(at + 0.5), p.again), (1.0, false));
        }
        assert_eq!((p.stopped(50.0), p.again), (1.0, false));
    }
}
