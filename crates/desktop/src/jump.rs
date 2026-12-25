//! The taskbar button's jump list (Phase 21): the films and episodes in Continue watching, then the quick actions.
//! Each entry starts the exe with arguments; a running app receives them through the single-instance forwarding
//! (ADR-0060), so a jump list entry behaves exactly like a launch.

/// One entry: what it says and the arguments it runs the exe with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub args: Vec<String>,
}

/// One title in Continue watching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watching {
    pub media_item_id: i64,
    pub title: String,
}

/// How many Continue watching entries the list holds (Windows shows about ten items in all).
pub const MAX_WATCHING: usize = 5;

/// The "Continue watching" category, newest first, at most [`MAX_WATCHING`].
pub fn continue_watching(watching: &[Watching]) -> Vec<Entry> {
    watching
        .iter()
        .take(MAX_WATCHING)
        .map(|w| Entry {
            title: w.title.clone(),
            args: vec!["--resume".into(), w.media_item_id.to_string()],
        })
        .collect()
}

/// The quick actions, always the same.
pub fn tasks() -> Vec<Entry> {
    vec![
        Entry {
            title: "Search".into(),
            args: vec!["--search".into()],
        },
        Entry {
            title: "Surprise me".into(),
            args: vec!["--surprise".into()],
        },
        Entry {
            title: "Downloads".into(),
            args: vec!["--downloads".into()],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continue_watching_resumes_each_title_and_stops_at_five() {
        let watching: Vec<Watching> = (1..=7)
            .map(|i| Watching {
                media_item_id: i,
                title: format!("Film {i}"),
            })
            .collect();
        let entries = continue_watching(&watching);
        assert_eq!(entries.len(), MAX_WATCHING);
        assert_eq!(
            entries[0],
            Entry {
                title: "Film 1".into(),
                args: vec!["--resume".into(), "1".into()]
            }
        );
        assert_eq!(
            tasks().iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
            ["Search", "Surprise me", "Downloads"]
        );
    }
}
