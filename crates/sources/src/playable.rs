//! Playable now (Appendix F, I41): the films a fresh install can play at once. The built-in Internet Archive source's
//! most watched feature films, matched to the catalogue by title and year, kept by `PlayableRepository` and refreshed
//! weekly while that source is on. Nothing is fetched while it is off.

use sinephile_metadata_api::Transport;
use sinephile_persistence::model::MediaKind;
use sinephile_persistence::repositories::{MediaRepository, PlayableRepository, SourceRepository};
use sinephile_persistence::Db;

use crate::backends::archive;

/// How many of the Archive's most watched are asked for; a few hundred match.
pub const ASKED: usize = 300;
/// A week, in seconds: the list is that old before it is asked again.
pub const EVERY_SECS: i64 = 7 * 24 * 60 * 60;

/// What a refresh did, for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// The source is off: nothing asked.
    Off,
    /// Refreshed within the week: nothing asked.
    Fresh,
    Refreshed {
        listed: usize,
        matched: usize,
    },
}

/// `Nosferatu (1922)` as the Archive often titles a film: the year said in the title, and the title without it.
pub fn split_year(title: &str) -> (&str, Option<u16>) {
    let t = title.trim();
    if let Some(open) = t.rfind(" (") {
        let inner = &t[open + 2..];
        if let Some(year) = inner.strip_suffix(')').and_then(|y| y.parse::<u16>().ok()) {
            if (1878..=2100).contains(&year) {
                return (t[..open].trim_end(), Some(year));
            }
        }
    }
    (t, None)
}

/// The catalogue film an Archive film is: the same title (any of its titles, any case) and a year within one; without
/// a year, only when one film has that title. The most voted when several agree.
pub async fn matched(db: &Db, film: &archive::ArchiveFilm) -> Result<Option<i64>, String> {
    let (title, said) = split_year(&film.title);
    let year = film.year.or(said);
    let films: Vec<_> = MediaRepository::new(db)
        .by_exact_title(title)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|m| matches!(m.kind, MediaKind::Film | MediaKind::AnimeFilm))
        .collect();
    Ok(match year {
        Some(y) => films
            .iter()
            .find(|m| {
                m.release_year
                    .is_some_and(|r| (r - i64::from(y)).abs() <= 1)
            })
            .map(|m| m.id),
        None if films.len() == 1 => Some(films[0].id),
        None => None,
    })
}

/// Ask the Archive again and replace the list, whatever its age.
pub async fn refresh(db: &Db, http: &dyn Transport, now: &str) -> Result<Report, String> {
    let films = archive::most_watched(http, ASKED)
        .await
        .map_err(|e| e.to_string())?;
    let mut ids = Vec::new();
    for film in &films {
        if let Some(id) = matched(db, film).await? {
            ids.push(id);
        }
    }
    PlayableRepository::new(db)
        .replace(&ids, now)
        .await
        .map_err(|e| e.to_string())?;
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    Ok(Report::Refreshed {
        listed: films.len(),
        matched: unique.len(),
    })
}

/// At each hourly check: refreshed when the source is on and the list is a week old or was never made.
pub async fn at_launch(db: &Db, http: &dyn Transport, now_secs: i64) -> Result<Report, String> {
    let on = SourceRepository::new(db)
        .all()
        .await
        .map_err(|e| e.to_string())?
        .iter()
        .find(|r| r.id == archive::ID)
        .is_none_or(|r| r.enabled);
    if !on {
        return Ok(Report::Off);
    }
    let last = PlayableRepository::new(db)
        .fetched_at()
        .await
        .map_err(|e| e.to_string())?;
    if last
        .as_deref()
        .and_then(secs_of)
        .is_some_and(|t| now_secs - t < EVERY_SECS)
    {
        return Ok(Report::Fresh);
    }
    refresh(db, http, &iso_of(now_secs)).await
}

/// Seconds since 1970 as `2026-12-25T10:00:00Z`, what each row's `fetched_at` says.
pub fn iso_of(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

/// `2026-12-25T10:00:00Z` as seconds since 1970; None for anything else.
fn secs_of(iso: &str) -> Option<i64> {
    let (date, time) = iso.strip_suffix('Z')?.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|p| p.parse::<i64>().ok());
    let (hh, mm, ss) = (t.next()??, t.next()??, t.next()??);
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3_600 + mm * 60 + ss)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_year_in_the_title_is_read_and_taken_off() {
        assert_eq!(split_year("Nosferatu (1922)"), ("Nosferatu", Some(1922)));
        assert_eq!(
            split_year("Night of the Living Dead"),
            ("Night of the Living Dead", None)
        );
        assert_eq!(split_year("M (Restored) "), ("M (Restored)", None));
    }

    #[test]
    fn a_timestamp_is_seconds_since_1970() {
        assert_eq!(secs_of("1970-01-02T00:00:00Z"), Some(86_400));
        assert_eq!(secs_of("2026-12-25T10:00:00Z"), Some(1_798_192_800));
        assert_eq!(secs_of("not a time"), None);
        // And back: what at_launch writes is what it reads next hour.
        for t in [0, 86_400, 1_798_192_800, 951_782_400] {
            assert_eq!(secs_of(&iso_of(t)), Some(t), "{}", iso_of(t));
        }
        assert_eq!(iso_of(1_798_192_800), "2026-12-25T10:00:00Z");
    }
}
