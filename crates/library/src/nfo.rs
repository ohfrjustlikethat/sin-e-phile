//! Appendix F, I26: a `.nfo` beside a file, naming what it is. Media managers (Kodi's, and the tools that write for
//! it) leave one beside a film (`<name>.nfo` or `movie.nfo`) and at the top of a show (`tvshow.nfo`), holding an IMDb
//! or TMDB id; some are plain text with no more than a link. An id is the strongest signal there is: it names the
//! title outright, where a file name only suggests one.

use std::path::{Path, PathBuf};

use sinephile_persistence::IdSource;

/// The most of a `.nfo` read: they are a few kilobytes; anything larger is not one.
pub const MAX_BYTES: u64 = 256 * 1024;

/// The ids a `.nfo` names, strongest first: IMDb's (one id space for films and shows), then TMDB's as the catalogue
/// stores them (`movie/<n>` or `tv/<n>`; TMDB numbers films and shows separately, so a number alone is not used).
pub fn ids(text: &str) -> Vec<(IdSource, String)> {
    let lower = text.to_ascii_lowercase();
    // An episode's own file names the episode, not the show: its ids would find nothing, or the wrong thing.
    if lower.contains("<episodedetails") {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(tt) = imdb_id(text) {
        out.push((IdSource::Imdb, tt));
    }
    let kind = if lower.contains("<tvshow") {
        Some("tv")
    } else if lower.contains("<movie") {
        Some("movie")
    } else {
        None
    };
    let tmdb = tmdb_link(&lower).or_else(|| Some(format!("{}/{}", kind?, tmdb_tag(&lower)?)));
    if let Some(key) = tmdb {
        out.push((IdSource::Tmdb, key));
    }
    out
}

/// The first `tt` followed by seven or more digits, standing alone.
fn imdb_id(text: &str) -> Option<String> {
    let b = text.as_bytes();
    let mut i = 0;
    while i + 2 < b.len() {
        let starts =
            b[i] == b't' && b[i + 1] == b't' && (i == 0 || !b[i - 1].is_ascii_alphanumeric());
        if starts {
            let digits = b[i + 2..].iter().take_while(|c| c.is_ascii_digit()).count();
            let after = b.get(i + 2 + digits);
            if digits >= 7 && after.is_none_or(|c| !c.is_ascii_alphanumeric()) {
                return Some(text[i..i + 2 + digits].to_string());
            }
        }
        i += 1;
    }
    None
}

/// `themoviedb.org/movie/603` or `.../tv/1396`, as `movie/603` or `tv/1396`.
fn tmdb_link(lower: &str) -> Option<String> {
    let at = lower.find("themoviedb.org/")? + "themoviedb.org/".len();
    let rest = &lower[at..];
    let (kind, rest) = rest.split_once('/')?;
    if kind != "movie" && kind != "tv" {
        return None;
    }
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then(|| format!("{kind}/{digits}"))
}

/// `<uniqueid type="tmdb">603</uniqueid>`, or `<tmdbid>603</tmdbid>`: the number.
fn tmdb_tag(lower: &str) -> Option<String> {
    let mut from = 0;
    while let Some(at) = lower[from..].find("<uniqueid") {
        let start = from + at;
        let close = start + lower[start..].find('>')?;
        let tag = &lower[start..close];
        if tag.contains("type=\"tmdb\"") || tag.contains("type='tmdb'") {
            return number_at(&lower[close + 1..]);
        }
        from = close;
    }
    let at = lower.find("<tmdbid>")? + "<tmdbid>".len();
    number_at(&lower[at..])
}

fn number_at(text: &str) -> Option<String> {
    let digits: String = text
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    (!digits.is_empty()).then_some(digits)
}

/// Where a file's `.nfo` may be, nearest first: `<its name>.nfo` and `movie.nfo` beside it, then `tvshow.nfo` there
/// and in each folder above it up to the library root (a show's lives at its top, above the season folders).
pub fn places(root: &Path, file: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Some(dir) = file.parent() else {
        return out;
    };
    out.push(file.with_extension("nfo"));
    out.push(dir.join("movie.nfo"));
    let mut at = Some(dir);
    while let Some(d) = at {
        out.push(d.join("tvshow.nfo"));
        if d == root || !d.starts_with(root) {
            break;
        }
        at = d.parent();
    }
    out
}

/// The ids named by the nearest `.nfo` that names any.
pub fn find(root: &Path, file: &Path) -> Vec<(IdSource, String)> {
    for place in places(root, file) {
        let small = std::fs::metadata(&place).is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES);
        if !small {
            continue;
        }
        let Ok(bytes) = std::fs::read(&place) else {
            continue;
        };
        let found = ids(&String::from_utf8_lossy(&bytes));
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kodi_film_nfo_names_both_ids() {
        let text = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>
<movie>
    <title>Late Spring</title>
    <uniqueid type="imdb" default="true">tt0041154</uniqueid>
    <uniqueid type="tmdb">20530</uniqueid>
</movie>"#;
        assert_eq!(
            ids(text),
            vec![
                (IdSource::Imdb, "tt0041154".into()),
                (IdSource::Tmdb, "movie/20530".into())
            ]
        );
    }

    #[test]
    fn a_show_nfo_numbers_its_tmdb_id_as_a_show() {
        let text = "<tvshow><title>Twin Peaks</title><tmdbid>1920</tmdbid><imdbid>tt0098936</imdbid></tvshow>";
        assert_eq!(
            ids(text),
            vec![
                (IdSource::Imdb, "tt0098936".into()),
                (IdSource::Tmdb, "tv/1920".into())
            ]
        );
    }

    #[test]
    fn a_plain_nfo_with_only_a_link_is_read() {
        assert_eq!(
            ids("https://www.example.org/title/tt0041154/\r\n"),
            vec![(IdSource::Imdb, "tt0041154".into())]
        );
        assert_eq!(
            ids("themoviedb.org/movie/20530-late-spring"),
            vec![(IdSource::Tmdb, "movie/20530".into())]
        );
    }

    #[test]
    fn what_is_not_an_id_is_not_read() {
        assert!(
            ids("Ripped by attt1234567 at 1080p").is_empty(),
            "inside a word"
        );
        assert!(ids("tt12345 is too short").is_empty());
        assert!(ids("<movie><tmdbid>20530</tmdbid></movie>")[0].1 == "movie/20530");
        assert!(
            ids("<tmdbid>20530</tmdbid>").is_empty(),
            "a TMDB number of no known kind"
        );
        assert!(
            ids("<episodedetails><uniqueid type=\"imdb\">tt0562992</uniqueid></episodedetails>")
                .is_empty(),
            "an episode's own ids"
        );
    }

    #[test]
    fn a_shows_nfo_is_looked_for_up_to_the_library_root() {
        let root = Path::new(r"D:\TV");
        let file = Path::new(r"D:\TV\Twin Peaks\Season 1\Twin.Peaks.S01E01.mkv");
        let places = places(root, file);
        assert_eq!(
            places[0],
            Path::new(r"D:\TV\Twin Peaks\Season 1\Twin.Peaks.S01E01.nfo")
        );
        assert_eq!(places[1], Path::new(r"D:\TV\Twin Peaks\Season 1\movie.nfo"));
        assert!(places.contains(&PathBuf::from(r"D:\TV\Twin Peaks\tvshow.nfo")));
        assert_eq!(
            places.last().unwrap(),
            Path::new(r"D:\TV\tvshow.nfo"),
            "and no higher"
        );
    }
}
