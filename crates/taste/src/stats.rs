//! Watch stats (Phase 20, ADR-0043): a private page of hours watched, the directors and decades a person returns to,
//! and their year in film; and what is on this PC (Appendix F, I32). Nothing leaves the PC. The arithmetic is pure, over
//! the profile's viewings, ratings and the catalogue's facts, so each number is a unit test; [`gather`] reads them.

use std::collections::{BTreeMap, HashMap, HashSet};

use sinephile_persistence::repositories::{
    EpisodeRepository, LibraryRepository, MediaRepository, ProfileRepository, Viewing,
    WorkRepository,
};
use sinephile_persistence::time::secs_of_any;
use sinephile_persistence::{Db, DbError};

/// What a title is, as the stats need it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Known {
    pub title: String,
    pub year: Option<i64>,
    /// (person id, name).
    pub directors: Vec<(i64, String)>,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub is_film: bool,
}

/// One person returned to.
#[derive(Debug, Clone, PartialEq)]
pub struct Returned {
    pub person_id: i64,
    pub name: String,
    /// Distinct films of theirs watched.
    pub films: usize,
}

/// A year in film.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct YearInFilm {
    pub year: i64,
    pub hours: f64,
    pub films: usize,
    pub episodes: usize,
    /// Films first watched this year that were new to the person.
    pub first_time: usize,
    /// Films watched each month, January first.
    pub by_month: [usize; 12],
    pub top_genre: Option<String>,
    pub top_country: Option<String>,
    /// The films rated highest this year: (title id, half stars), best first.
    pub best: Vec<(i64, i64)>,
    /// The oldest film watched this year: (title id, its year).
    pub oldest: Option<(i64, i64)>,
}

/// Everything the page shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    /// Time actually played, every viewing, finished or not.
    pub hours: f64,
    pub films: usize,
    pub episodes: usize,
    pub directors: Vec<Returned>,
    /// Distinct titles watched by decade (1950 for the 1950s), oldest first.
    pub decades: Vec<(i64, usize)>,
    pub year: YearInFilm,
}

/// The calendar year and month (1 to 12) of seconds since 1970.
fn year_month(secs: i64) -> (i64, usize) {
    let iso = sinephile_persistence::time::iso_of(secs);
    let y = iso[..4].parse().unwrap_or(1970);
    let m = iso[5..7].parse().unwrap_or(1);
    (y, m)
}

fn most<'a>(counts: impl Iterator<Item = &'a String>) -> Option<String> {
    let mut by: HashMap<&String, usize> = HashMap::new();
    for c in counts {
        *by.entry(c).or_default() += 1;
    }
    let mut v: Vec<(&String, usize)> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    v.first().map(|(s, _)| (*s).clone())
}

/// The stats for `year`, from the profile's viewings, its ratings (title, half stars, when) and what the catalogue
/// knows of each title. A viewing given up part-way counts its time, never as a film watched.
pub fn compute(
    viewings: &[Viewing],
    ratings: &[(i64, i64, String)],
    known: &HashMap<i64, Known>,
    year: i64,
) -> Stats {
    let hours = viewings
        .iter()
        .map(|v| v.watched_seconds.max(0))
        .sum::<i64>() as f64
        / 3_600.0;
    let watched: Vec<&Viewing> = viewings.iter().filter(|v| v.completed).collect();
    let films: HashSet<i64> = watched
        .iter()
        .map(|v| v.media_item_id)
        .filter(|id| known.get(id).is_some_and(|k| k.is_film))
        .collect();
    let episodes = watched
        .iter()
        .filter(|v| known.get(&v.media_item_id).is_some_and(|k| !k.is_film))
        .count();

    // Directors: distinct films of theirs watched; two or more to be "returned to".
    let mut by_director: HashMap<i64, (String, HashSet<i64>)> = HashMap::new();
    for id in &films {
        for (pid, name) in &known[id].directors {
            by_director
                .entry(*pid)
                .or_insert_with(|| (name.clone(), HashSet::new()))
                .1
                .insert(*id);
        }
    }
    let mut directors: Vec<Returned> = by_director
        .into_iter()
        .filter(|(_, (_, f))| f.len() >= 2)
        .map(|(person_id, (name, f))| Returned {
            person_id,
            name,
            films: f.len(),
        })
        .collect();
    directors.sort_by(|a, b| b.films.cmp(&a.films).then(a.name.cmp(&b.name)));
    directors.truncate(10);

    let mut decades: BTreeMap<i64, usize> = BTreeMap::new();
    let titles: HashSet<i64> = watched.iter().map(|v| v.media_item_id).collect();
    for id in &titles {
        if let Some(y) = known.get(id).and_then(|k| k.year) {
            *decades.entry(y - y.rem_euclid(10)).or_default() += 1;
        }
    }

    // The year: its viewings by when they started.
    let in_year =
        |v: &&Viewing| secs_of_any(&v.started_at).is_some_and(|t| year_month(t).0 == year);
    let first_seen: HashMap<i64, i64> = watched.iter().fold(HashMap::new(), |mut m, v| {
        if let Some(t) = secs_of_any(&v.started_at) {
            let e = m.entry(v.media_item_id).or_insert(t);
            *e = (*e).min(t);
        }
        m
    });
    let year_views: Vec<&Viewing> = viewings.iter().filter(in_year).collect();
    let year_watched: Vec<&Viewing> = watched.iter().copied().filter(in_year).collect();
    let year_films: HashSet<i64> = year_watched
        .iter()
        .map(|v| v.media_item_id)
        .filter(|id| known.get(id).is_some_and(|k| k.is_film))
        .collect();
    let mut by_month = [0usize; 12];
    for v in year_watched
        .iter()
        .filter(|v| year_films.contains(&v.media_item_id))
    {
        if let Some(t) = secs_of_any(&v.started_at) {
            by_month[year_month(t).1 - 1] += 1;
        }
    }
    let first_time = year_films
        .iter()
        .filter(|id| first_seen.get(id).is_some_and(|t| year_month(*t).0 == year))
        .count();
    let mut best: Vec<(i64, i64)> = ratings
        .iter()
        .filter(|(id, _, at)| {
            year_films.contains(id) && secs_of_any(at).is_some_and(|t| year_month(t).0 == year)
        })
        .map(|(id, h, _)| (*id, *h))
        .collect();
    best.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    best.truncate(5);
    let oldest = year_films
        .iter()
        .filter_map(|id| known.get(id).and_then(|k| k.year).map(|y| (*id, y)))
        .min_by_key(|(id, y)| (*y, *id));
    Stats {
        hours,
        films: films.len(),
        episodes,
        directors,
        decades: decades.into_iter().collect(),
        year: YearInFilm {
            year,
            hours: year_views
                .iter()
                .map(|v| v.watched_seconds.max(0))
                .sum::<i64>() as f64
                / 3_600.0,
            films: year_films.len(),
            episodes: year_watched
                .iter()
                .filter(|v| known.get(&v.media_item_id).is_some_and(|k| !k.is_film))
                .count(),
            first_time,
            by_month,
            top_genre: most(year_films.iter().flat_map(|id| known[id].genres.iter())),
            top_country: most(year_films.iter().flat_map(|id| known[id].countries.iter())),
            best,
            oldest,
        },
    }
}

/// One group of files on this PC (I32).
#[derive(Debug, Clone, PartialEq)]
pub struct Shelf {
    /// "4K", "1080p", "720p", "SD" or "Not read yet".
    pub resolution: String,
    pub codec: String,
    pub files: usize,
    pub bytes: i64,
    pub seconds: i64,
}

/// A file on this PC as the stats read it: (height, video codec, bytes, seconds).
pub type FileShape = (Option<i64>, Option<String>, i64, Option<i64>);

/// A file's resolution as people name it, by its height.
pub fn resolution(height: Option<i64>) -> &'static str {
    match height {
        Some(h) if h >= 1_800 => "4K",
        Some(h) if h >= 900 => "1080p",
        Some(h) if h >= 650 => "720p",
        Some(h) if h > 0 => "SD",
        _ => "Not read yet",
    }
}

/// Files on this PC by resolution and codec: (height, video codec, bytes, seconds) rows in; the biggest groups first.
pub fn shelves(rows: &[FileShape]) -> Vec<Shelf> {
    let mut by: BTreeMap<(String, String), Shelf> = BTreeMap::new();
    for (h, codec, bytes, secs) in rows {
        let r = resolution(*h).to_string();
        let c = codec
            .clone()
            .unwrap_or_else(|| "unknown".into())
            .to_ascii_lowercase();
        let s = by.entry((r.clone(), c.clone())).or_insert(Shelf {
            resolution: r,
            codec: c,
            files: 0,
            bytes: 0,
            seconds: 0,
        });
        s.files += 1;
        s.bytes += bytes;
        s.seconds += secs.unwrap_or(0);
    }
    let mut v: Vec<Shelf> = by.into_values().collect();
    v.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.resolution.cmp(&b.resolution)));
    v
}

/// What was read (Phase 26).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    pub hours: f64,
    /// Works some part of was finished.
    pub works: usize,
    /// Volumes, chapters, issues and whole books finished, each once.
    pub parts: usize,
    /// Those finished in the year asked about.
    pub year_parts: usize,
    /// The makers of more than one of the works, the most first.
    pub makers: Vec<(String, usize)>,
}

/// From every sitting, which work each part is of, and who made each work.
pub fn read(
    sittings: &[Viewing],
    work_of: &HashMap<i64, i64>,
    makers: &HashMap<i64, Vec<String>>,
    year: i64,
) -> Read {
    let seconds: i64 = sittings.iter().map(|s| s.watched_seconds.max(0)).sum();
    let finished = || sittings.iter().filter(|s| s.completed);
    let parts: HashSet<i64> = finished().map(|s| s.media_item_id).collect();
    let year_parts: HashSet<i64> = finished()
        .filter(|s| secs_of_any(&s.started_at).is_some_and(|t| year_month(t).0 == year))
        .map(|s| s.media_item_id)
        .collect();
    let works: HashSet<i64> = parts
        .iter()
        .filter_map(|p| work_of.get(p).copied())
        .collect();
    let mut by: HashMap<&String, usize> = HashMap::new();
    for of in works.iter().filter_map(|w| makers.get(w)) {
        for maker in of.iter().collect::<HashSet<_>>() {
            *by.entry(maker).or_default() += 1;
        }
    }
    let mut makers: Vec<(String, usize)> = by
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(name, n)| (name.clone(), n))
        .collect();
    makers.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    makers.truncate(5);
    Read {
        hours: seconds as f64 / 3_600.0,
        works: works.len(),
        parts: parts.len(),
        year_parts: year_parts.len(),
        makers,
    }
}

/// Read what [`read`] needs for a profile.
pub async fn gather_read(db: &Db, profile: i64, year: i64) -> Result<Read, DbError> {
    let sittings = ProfileRepository::new(db).readings(profile).await?;
    let mut parts: Vec<i64> = sittings.iter().map(|s| s.media_item_id).collect();
    parts.sort_unstable();
    parts.dedup();
    let work_of: HashMap<i64, i64> = EpisodeRepository::new(db)
        .series_of_many(&parts)
        .await?
        .into_iter()
        .collect();
    let mut works: Vec<i64> = work_of.values().copied().collect();
    works.sort_unstable();
    works.dedup();
    let makers = WorkRepository::new(db)
        .works(&works)
        .await?
        .into_iter()
        .map(|w| (w.id, w.makers.into_iter().map(|m| m.name).collect()))
        .collect();
    Ok(read(&sittings, &work_of, &makers, year))
}

/// Read what [`compute`] needs for a profile, and compute it for `year`.
pub async fn gather(db: &Db, profile: i64, year: i64) -> Result<(Stats, Vec<Shelf>), DbError> {
    let profiles = ProfileRepository::new(db);
    let viewings = profiles.viewings(profile).await?;
    let mut ratings = profiles.ratings_stored(profile).await?;
    let rated: Vec<i64> = ratings.iter().map(|r| r.0).collect();
    let books: HashSet<i64> = WorkRepository::new(db)
        .works(&rated)
        .await?
        .into_iter()
        .map(|w| w.id)
        .collect();
    ratings.retain(|r| !books.contains(&r.0));
    let mut ids: Vec<i64> = viewings.iter().map(|v| v.media_item_id).collect();
    ids.extend(ratings.iter().map(|r| r.0));
    ids.sort_unstable();
    ids.dedup();
    let media = MediaRepository::new(db);
    let mut known: HashMap<i64, Known> = media
        .facts(&ids)
        .await?
        .into_iter()
        .map(|f| {
            (
                f.id,
                Known {
                    title: f.title,
                    year: f.year,
                    directors: f.directors,
                    genres: f.genres,
                    countries: f.countries,
                    is_film: false,
                },
            )
        })
        .collect();
    for id in &ids {
        if let Some(m) = media.by_id(*id).await? {
            let k = known.entry(*id).or_default();
            k.is_film = matches!(
                m.kind,
                sinephile_persistence::MediaKind::Film
                    | sinephile_persistence::MediaKind::AnimeFilm
            );
        }
    }
    let stats = compute(&viewings, &ratings, &known, year);
    let shelves = shelves(&LibraryRepository::new(db).file_shapes().await?);
    Ok((stats, shelves))
}
