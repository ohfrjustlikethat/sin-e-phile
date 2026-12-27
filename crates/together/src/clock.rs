//! What time it is where the leader is. Two PCs' clocks are seconds or hours apart and drift; neither is set, and none
//! is asked of the internet. A follower asks the leader the time every two seconds and works it out, as NTP does.

/// Answers kept: about a minute and a half of them. Older ones are from before the two clocks drifted.
const KEPT: usize = 45;

#[derive(Debug, Clone, Default)]
pub struct Clock {
    /// How long the question and its answer took, and what the difference was if both took the same.
    asked: std::collections::VecDeque<(f64, f64)>,
}

impl Clock {
    /// An answer: asked when this clock said `sent`, heard at `now`, and the leader's clock said `there` in between.
    pub fn heard(&mut self, sent: f64, now: f64, there: f64) {
        let took = now - sent;
        // An answer that took seconds says nothing, and one from the future is not one.
        if !(0.0..5.0).contains(&took) || !there.is_finite() {
            return;
        }
        if self.asked.len() == KEPT {
            self.asked.pop_front();
        }
        self.asked.push_back((took, there - (sent + now) / 2.0));
    }

    /// The leader's clock when this one says `now`. The quickest answer is the truest: what can be wrong with it is at
    /// most half of what it took.
    pub fn there(&self, now: f64) -> Option<f64> {
        let best = self.asked.iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(now + best.1)
    }

    /// How long a word takes to come back, in seconds: shown to nobody unless it is long.
    pub fn round_trip(&self) -> Option<f64> {
        self.asked.back().map(|a| a.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quickest_answer_is_believed() {
        let mut c = Clock::default();
        assert_eq!(c.there(5.0), None);
        c.heard(10.0, 10.8, 1000.7); // held up on the way back: says 990.3
        c.heard(20.0, 20.04, 1010.02); // 990
        c.heard(30.0, 30.6, 1020.1);
        assert!((c.there(40.0).unwrap() - 1030.0).abs() < 0.001);
        // Nonsense changes nothing.
        c.heard(50.0, 49.0, 5.0);
        c.heard(50.0, 50.01, f64::NAN);
        assert!((c.there(60.0).unwrap() - 1050.0).abs() < 0.001);
        // And an old answer is let go of, however quick it was.
        for i in 0..KEPT {
            c.heard(100.0 + i as f64, 100.1 + i as f64, 2000.05 + i as f64);
        }
        assert!((c.there(200.0).unwrap() - 2100.0).abs() < 0.001);
    }
}
