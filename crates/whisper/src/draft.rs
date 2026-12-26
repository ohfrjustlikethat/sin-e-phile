//! A film's subtitles while they are being made (D100): from where the viewer is to the end first, so they have some
//! within seconds, then the part they have already seen; and how often the player is shown what there is so far.

use crate::cues;
use crate::film::Line;

/// Start a little before where the viewer is: they will have heard the line that made them ask.
const BACK_MS: i64 = 10_000;
/// This near the start, start at the start.
const NEAR_START_MS: i64 = 60_000;

pub struct Draft {
    lines: Vec<Line>,
    /// The parts of the film to hear, in order: from, and to where (the end, for the first).
    passes: Vec<(i64, Option<i64>)>,
    total: i64,
    /// Windows heard, and at how many the player is next shown the draft.
    windows: usize,
    show_at: usize,
}

impl Draft {
    /// For a film `total` long with the viewer at `at`, in milliseconds.
    pub fn new(at: i64, total: i64) -> Self {
        let from = at - BACK_MS;
        let passes = if at < NEAR_START_MS || from >= total {
            vec![(0, None)]
        } else {
            vec![(from, None), (0, Some(from))]
        };
        Self {
            lines: Vec::new(),
            passes,
            total: total.max(1),
            windows: 0,
            show_at: 1,
        }
    }

    pub fn passes(&self) -> Vec<(i64, Option<i64>)> {
        self.passes.clone()
    }

    /// Take a window's lines. True when the player should be shown the draft: at the first line, then ever less often,
    /// for each showing takes the subtitles off the screen for a moment and the draft is soon far ahead of the viewer.
    pub fn take(&mut self, lines: Vec<Line>) -> bool {
        self.lines.extend(lines);
        self.windows += 1;
        if self.lines.is_empty() || self.windows < self.show_at {
            return false;
        }
        self.show_at = (self.windows * 2).max(2);
        true
    }

    /// How much of the film has been heard, 0 to 1, when pass `pass` has got to `at`.
    pub fn done(&self, pass: usize, at: i64) -> f64 {
        let whole = |(from, to): (i64, Option<i64>)| to.unwrap_or(self.total) - from;
        let before: i64 = self.passes[..pass.min(self.passes.len())]
            .iter()
            .map(|p| whole(*p))
            .sum();
        let this = self
            .passes
            .get(pass)
            .map_or(0, |p| (at - p.0).clamp(0, whole(*p).max(0)));
        ((before + this) as f64 / self.total as f64).clamp(0.0, 1.0)
    }

    /// What there is, as a subtitle file.
    pub fn srt(&self) -> String {
        let mut lines = self.lines.clone();
        lines.sort_by_key(|l| l.start);
        cues::srt(&cues::readable(&lines))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: i64, text: &str) -> Vec<Line> {
        vec![Line {
            start,
            end: start + 1_500,
            text: text.into(),
        }]
    }

    #[test]
    fn it_starts_where_the_viewer_is_then_goes_back_for_the_rest() {
        let d = Draft::new(1_800_000, 5_400_000);
        assert_eq!(d.passes(), [(1_790_000, None), (0, Some(1_790_000))]);
        assert_eq!(d.done(0, 1_790_000), 0.0);
        assert!((d.done(0, 5_400_000) - d.done(1, 0)).abs() < 1e-9);
        assert_eq!(d.done(1, 1_790_000), 1.0);
        assert_eq!(Draft::new(30_000, 5_400_000).passes(), [(0, None)]);
        // A stream that does not say how long it is.
        assert_eq!(Draft::new(90_000, 0).passes(), [(0, None)]);
    }

    #[test]
    fn the_player_is_shown_the_first_line_at_once_and_the_rest_ever_less_often() {
        let mut d = Draft::new(0, 1);
        assert!(!d.take(vec![]), "nothing to show");
        let shown: Vec<usize> = (0..40)
            .filter(|i| d.take(line(i * 2_000, "Yes.")))
            .map(|i| i as usize)
            .collect();
        assert_eq!(shown, [0, 2, 6, 14, 30]);
    }

    #[test]
    fn both_parts_are_one_file_in_order() {
        let mut d = Draft::new(600_000, 1_200_000);
        d.take(line(600_000, "Second."));
        d.take(line(5_000, "First."));
        let srt = d.srt();
        assert!(srt.find("First.").unwrap() < srt.find("Second.").unwrap());
        assert!(srt.starts_with("1\n00:00:05,000 --> "));
    }
}
