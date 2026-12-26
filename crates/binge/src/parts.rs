//! What a copy is made of, as the player shows it: what its own chapters name, and then what was found by reading it.

use sinephile_persistence::repositories::SegmentRow;
use sinephile_segments::named::{named, Chapter};

use crate::read::named_rows;

/// The parts of a copy `duration` seconds long, from its own chapters and from what was kept of it, in order. Where its
/// chapters name a kind of part, what was found of that kind is left out: its maker knew.
pub fn parts(chapters: &[Chapter], duration: f64, kept: &[SegmentRow]) -> Vec<SegmentRow> {
    let mut out = named_rows(&named(chapters, duration as f32), duration);
    let found = kept
        .iter()
        .filter(|k| !out.iter().any(|n| n.kind == k.kind))
        // Marks are for a copy that has none, and nothing starts after its end.
        .filter(|k| (k.kind != "chapter" || chapters.len() < 2) && k.from < duration)
        .cloned()
        .collect::<Vec<_>>();
    out.extend(found);
    out.sort_by(|a, b| a.from.total_cmp(&b.from));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: &str, from: f64, to: Option<f64>) -> SegmentRow {
        SegmentRow {
            kind: kind.into(),
            from,
            to,
        }
    }

    #[test]
    fn a_files_own_names_win_over_what_was_found() {
        let chapters =
            [(0.0, "Prologue"), (62.0, "Opening"), (152.0, "Part A")].map(|(from, title)| {
                Chapter {
                    from,
                    title: Some(title.into()),
                }
            });
        let kept = [
            row("opening", 60.0, Some(150.0)),
            row("chapter", 600.0, None),
            row("credits", 1300.0, None),
        ];
        let merged = parts(&chapters, 1420.0, &kept);
        assert_eq!(
            merged,
            [
                row("opening", 62.0, Some(152.0)),
                row("credits", 1300.0, None)
            ]
        );
        assert_eq!(
            parts(&[], 1420.0, &kept),
            kept,
            "with none of its own, everything found"
        );
        let ending = [
            (0.0, "Opening"),
            (90.0, "Part A"),
            (1210.0, "Ending"),
            (1300.0, "Preview"),
        ];
        let ending = ending.map(|(from, title)| Chapter {
            from,
            title: Some(title.into()),
        });
        assert_eq!(
            parts(&ending, 1330.0, &[])[1],
            row("credits", 1210.0, Some(1300.0)),
            "something follows them"
        );
        assert_eq!(
            parts(&ending[..3], 1300.0, &[])[1],
            row("credits", 1210.0, None),
            "and here nothing does"
        );
        assert!(
            parts(&[], 500.0, &kept).iter().all(|p| p.from < 500.0),
            "a shorter copy than it was"
        );
    }
}
