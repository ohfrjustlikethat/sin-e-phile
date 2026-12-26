//! Appendix F, I50: what closing the window does while downloads run. With none running, it quits. Otherwise it asks
//! (the default), or does what the person chose to do every time: keep downloading in the tray, or stop them and quit.
//!
//! A recording of a channel (Phase 25) keeps the app open too, and is asked about even by those who chose to quit: a
//! download goes on where it stopped the next time, and what a channel showed is gone.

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

/// What goes on, and would stop with the app: downloads, and recordings running or due.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Work {
    pub downloads: usize,
    pub recordings: usize,
}

/// What closing does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    Quit,
    Ask(Work),
    Tray,
}

/// Downloads fetching or waiting their turn (tonight's among them). A paused one is not: it waits for the person,
/// not for the app to stay open.
pub fn running(open: &[Download]) -> usize {
    open.iter()
        .filter(|d| matches!(d.state, DownloadState::Queued | DownloadState::Active))
        .count()
}

/// How far ahead a recording keeps the app open: past that, whoever asked for it will have opened it again.
pub const DUE: i64 = 24 * 3600;

pub fn closing(work: Work, choice: OnClose) -> Closing {
    match choice {
        _ if work == Work::default() => Closing::Quit,
        OnClose::Tray => Closing::Tray,
        OnClose::Quit if work.recordings == 0 => Closing::Quit,
        OnClose::Ask | OnClose::Quit => Closing::Ask(work),
    }
}

/// The tray's tooltip while the window is closed: "sin·e·phile: 2 downloads, 43%, 1 recording".
pub fn tray_line(work: Work, fraction: Option<f64>) -> String {
    let some = |n: usize, what: &str| match n {
        0 => None,
        1 => Some(format!("1 {what}")),
        n => Some(format!("{n} {what}s")),
    };
    let far = fraction.map(|f| format!("{:.0}%", (f.clamp(0.0, 1.0) * 100.0).floor()));
    let downloads = some(work.downloads, "download");
    let far = far.filter(|_| downloads.is_some());
    let said: Vec<String> = [downloads, far, some(work.recordings, "recording")]
        .into_iter()
        .flatten()
        .collect();
    if said.is_empty() {
        return "sin·e·phile: finished".into();
    }
    format!("sin·e·phile: {}", said.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(downloads: usize, recordings: usize) -> Work {
        Work {
            downloads,
            recordings,
        }
    }

    #[test]
    fn with_nothing_running_closing_quits_whatever_was_chosen() {
        for choice in [OnClose::Ask, OnClose::Tray, OnClose::Quit] {
            assert_eq!(closing(Work::default(), choice), Closing::Quit);
        }
    }

    #[test]
    fn with_downloads_running_it_asks_unless_told_once_for_all() {
        let two = work(2, 0);
        assert_eq!(closing(two, OnClose::Ask), Closing::Ask(two));
        assert_eq!(closing(two, OnClose::Tray), Closing::Tray);
        assert_eq!(closing(two, OnClose::Quit), Closing::Quit);
    }

    #[test]
    fn a_recording_is_asked_about_even_by_those_who_chose_to_quit() {
        for w in [work(0, 1), work(3, 1)] {
            assert_eq!(closing(w, OnClose::Quit), Closing::Ask(w));
            assert_eq!(closing(w, OnClose::Tray), Closing::Tray);
        }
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
        let line = |downloads, recordings, f| tray_line(work(downloads, recordings), f);
        assert_eq!(line(2, 0, Some(0.437)), "sin·e·phile: 2 downloads, 43%");
        assert_eq!(line(1, 0, None), "sin·e·phile: 1 download");
        assert_eq!(line(0, 2, Some(1.0)), "sin·e·phile: 2 recordings");
        assert_eq!(
            line(1, 1, Some(0.5)),
            "sin·e·phile: 1 download, 50%, 1 recording"
        );
        assert_eq!(line(0, 0, Some(1.0)), "sin·e·phile: finished");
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
