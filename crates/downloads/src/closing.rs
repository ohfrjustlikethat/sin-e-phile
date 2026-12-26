//! Appendix F, I50: what closing the window does while downloads run. With none running, it quits. Otherwise it asks
//! (the default), or does what the person chose to do every time: keep downloading in the tray, or stop them and quit.

use sinephile_persistence::repositories::{Download, DownloadState};

/// The choice in Settings, Downloads (stored as "ask", "tray" or "quit").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnClose {
    Ask,
    Tray,
    Quit,
}

impl OnClose {
    /// The stored choice; anything else (nothing stored yet) is to ask.
    pub fn parse(text: Option<&str>) -> Self {
        match text {
            Some("tray") => Self::Tray,
            Some("quit") => Self::Quit,
            _ => Self::Ask,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Tray => "tray",
            Self::Quit => "quit",
        }
    }
}

/// What closing does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    Quit,
    Ask { running: usize },
    Tray,
}

/// Downloads fetching or waiting their turn (tonight's among them). A paused one is not: it waits for the person,
/// not for the app to stay open.
pub fn running(open: &[Download]) -> usize {
    open.iter()
        .filter(|d| matches!(d.state, DownloadState::Queued | DownloadState::Active))
        .count()
}

pub fn closing(running: usize, choice: OnClose) -> Closing {
    match (running, choice) {
        (0, _) | (_, OnClose::Quit) => Closing::Quit,
        (n, OnClose::Ask) => Closing::Ask { running: n },
        (_, OnClose::Tray) => Closing::Tray,
    }
}

/// The tray's tooltip while it downloads: "sin·e·phile: 2 downloads, 43%".
pub fn tray_line(running: usize, fraction: Option<f64>) -> String {
    let what = match running {
        0 => return "sin·e·phile: downloads finished".into(),
        1 => "1 download".to_string(),
        n => format!("{n} downloads"),
    };
    match fraction {
        Some(f) => format!(
            "sin·e·phile: {what}, {:.0}%",
            (f.clamp(0.0, 1.0) * 100.0).floor()
        ),
        None => format!("sin·e·phile: {what}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_nothing_running_closing_quits_whatever_was_chosen() {
        for choice in [OnClose::Ask, OnClose::Tray, OnClose::Quit] {
            assert_eq!(closing(0, choice), Closing::Quit);
        }
    }

    #[test]
    fn with_downloads_running_it_asks_unless_told_once_for_all() {
        assert_eq!(closing(2, OnClose::Ask), Closing::Ask { running: 2 });
        assert_eq!(closing(2, OnClose::Tray), Closing::Tray);
        assert_eq!(closing(2, OnClose::Quit), Closing::Quit);
    }

    #[test]
    fn the_choice_is_stored_as_words_and_read_back() {
        for choice in [OnClose::Ask, OnClose::Tray, OnClose::Quit] {
            assert_eq!(OnClose::parse(Some(choice.as_str())), choice);
        }
        assert_eq!(OnClose::parse(None), OnClose::Ask);
        assert_eq!(OnClose::parse(Some("")), OnClose::Ask);
    }

    #[test]
    fn the_tray_says_how_many_and_how_far() {
        assert_eq!(tray_line(2, Some(0.437)), "sin·e·phile: 2 downloads, 43%");
        assert_eq!(tray_line(1, None), "sin·e·phile: 1 download");
        assert_eq!(tray_line(0, Some(1.0)), "sin·e·phile: downloads finished");
    }

    #[test]
    fn a_paused_download_does_not_keep_the_app_open() {
        let d = |state| Download {
            id: 1,
            media_item_id: None,
            title: "Tabu".into(),
            source: "infohash:x".into(),
            torrent: None,
            backend: "librqbit".into(),
            backend_id: None,
            priority: 0,
            state,
            total_bytes: None,
            done_bytes: 0,
            limit_kib: None,
            not_before: None,
            reason: None,
            error: None,
            file_path: None,
            added_at: String::new(),
            finished_at: None,
            file_index: None,
            seeding: None,
            folder: None,
        };
        let open = [
            d(DownloadState::Active),
            d(DownloadState::Queued),
            d(DownloadState::Paused),
        ];
        assert_eq!(running(&open), 2);
    }
}
