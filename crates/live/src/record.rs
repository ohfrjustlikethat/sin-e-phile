//! Recording a channel: when to start, when to stop, and what to call the file.
//!
//! The name matters most. A recording goes into the library like any other file, and the library knows a file by its
//! name, so a film is `Title (Year).mkv` and an episode is `Show/Season 01/Show S01E02.mkv`.

use std::path::PathBuf;

/// Programmes start early and run over: this much is recorded before one and after it.
pub const BEFORE: i64 = 60;
pub const AFTER: i64 = 5 * 60;
/// A recording that has less than this left when it could start is not worth starting.
const LEAST: i64 = 60;

/// What is to be recorded, from when to when, in seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub start: i64,
    pub stop: i64,
}

impl Slot {
    /// A programme of the guide, with room on both sides.
    pub fn around(start: i64, stop: i64) -> Self {
        Self {
            start: start - BEFORE,
            stop: stop + AFTER,
        }
    }

    fn meets(self, other: Self) -> bool {
        self.start < other.stop && other.start < self.stop
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Nothing to do for this many seconds.
    Wait(i64),
    Start,
    /// The app was not running, or could not record, all the while.
    Missed,
}

/// What a recording that is waiting should do.
pub fn next(slot: Slot, now: i64) -> Next {
    if now < slot.start {
        Next::Wait(slot.start - now)
    } else if slot.stop - now < LEAST {
        Next::Missed
    } else {
        Next::Start
    }
}

/// How many recordings of one service would run at once if `new` were added, counting it. A service lets an account
/// have only so many streams at a time.
pub fn at_once(new: Slot, others: &[Slot]) -> usize {
    let meeting: Vec<Slot> = others.iter().copied().filter(|o| o.meets(new)).collect();
    // The most at any moment is the most at the start of one of them.
    let starts = meeting.iter().map(|o| o.start.max(new.start));
    let most = starts
        .chain([new.start])
        .map(|at| {
            meeting
                .iter()
                .filter(|o| o.start <= at && at < o.stop)
                .count()
        })
        .max();
    1 + most.unwrap_or(0)
}

/// What a recording is of.
#[derive(Debug, Clone, Default)]
pub struct Of<'a> {
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    pub category: Option<&'a str>,
    pub year: Option<i32>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    /// "2026-12-26 20h30": when it was on, by this PC's clock.
    pub when: &'a str,
}

/// Where a recording goes, under the recordings folder, without its ending.
pub fn place(of: &Of<'_>) -> PathBuf {
    let title = safe(of.title);
    let title = if title.is_empty() {
        "Recording".to_owned()
    } else {
        title
    };
    if let Some(episode) = of.episode {
        let season = of.season.unwrap_or(1);
        let name = format!("{title} S{season:02}E{episode:02}");
        let subtitle = of.subtitle.map(safe).filter(|s| !s.is_empty());
        let name = subtitle.map_or(name.clone(), |s| format!("{name} - {s}"));
        let folder = PathBuf::from(&title).join(format!("Season {season:02}"));
        return folder.join(name);
    }
    if let (true, Some(year)) = (is_a_film(of.category), of.year) {
        return PathBuf::from(format!("{title} ({year})"));
    }
    PathBuf::from(&title).join(format!("{title} {}", of.when))
}

/// Whether a guide's category says film, in the languages guides are written in.
pub fn is_a_film(category: Option<&str>) -> bool {
    const FILM: &[&str] = &[
        "film",
        "movie",
        "cinema",
        "cine",
        "cinéma",
        "película",
        "filme",
        "фильм",
        "elokuva",
        "映画",
    ];
    category.is_some_and(|c| {
        let c = c.to_lowercase();
        FILM.iter().any(|f| c.contains(f))
    })
}

/// A title as a Windows file or folder may be called.
fn safe(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = text.chars().take(100).collect();
    let text = text.trim_matches(['.', ' ']).to_owned();
    // A name Windows keeps for itself, whatever its ending.
    const KEPT: &[&str] = &["CON", "PRN", "AUX", "NUL", "COM1", "LPT1"];
    if KEPT.iter().any(|k| k.eq_ignore_ascii_case(&text)) {
        return format!("{text}_");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(start: i64, stop: i64) -> Slot {
        Slot { start, stop }
    }

    #[test]
    fn waits_starts_and_is_missed() {
        let s = Slot::around(1000, 2800);
        assert_eq!(s, slot(940, 3100));
        assert_eq!(next(s, 900), Next::Wait(40));
        assert_eq!(next(s, 940), Next::Start);
        // Late is better than not at all.
        assert_eq!(next(s, 3000), Next::Start);
        assert_eq!(next(s, 3041), Next::Missed);
    }

    #[test]
    fn how_many_run_at_once() {
        let new = slot(100, 200);
        assert_eq!(at_once(new, &[]), 1);
        assert_eq!(
            at_once(new, &[slot(0, 100), slot(200, 300)]),
            1,
            "one after another"
        );
        assert_eq!(at_once(new, &[slot(0, 150)]), 2);
        // Two others that do not meet each other are not two at once.
        assert_eq!(at_once(new, &[slot(0, 120), slot(150, 300)]), 2);
        assert_eq!(at_once(new, &[slot(0, 160), slot(150, 300)]), 3);
    }

    #[test]
    fn called_what_the_library_will_know() {
        let when = "2026-12-26 20h30";
        let film = Of {
            title: "Night: Day",
            category: Some("Spielfilm"),
            year: Some(1946),
            when,
            ..Of::default()
        };
        assert_eq!(place(&film), PathBuf::from("Night Day (1946)"));
        let episode = Of {
            title: "The Show",
            subtitle: Some("Who / What?"),
            season: Some(2),
            episode: Some(5),
            when,
            ..Of::default()
        };
        assert_eq!(
            place(&episode),
            PathBuf::from("The Show")
                .join("Season 02")
                .join("The Show S02E05 - Who What")
        );
        let news = Of {
            title: "News",
            year: Some(2026),
            category: Some("News"),
            when,
            ..Of::default()
        };
        assert_eq!(
            place(&news),
            PathBuf::from("News").join("News 2026-12-26 20h30")
        );
        let nothing = Of {
            title: "..",
            when,
            ..Of::default()
        };
        assert_eq!(
            place(&nothing),
            PathBuf::from("Recording").join("Recording 2026-12-26 20h30")
        );
    }

    #[test]
    fn a_title_never_leaves_the_folder_or_takes_a_name_windows_keeps() {
        assert_eq!(safe("..\\..\\x"), "x");
        assert_eq!(safe("con"), "con_");
        assert_eq!(safe(&"a".repeat(500)).len(), 100);
    }

    #[test]
    fn a_film_in_any_language() {
        for c in ["Movie / Drama", "Spielfilm", "Película", "Cinéma"] {
            assert!(is_a_film(Some(c)), "{c}");
        }
        assert!(!is_a_film(Some("News")));
        assert!(!is_a_film(None));
    }
}
