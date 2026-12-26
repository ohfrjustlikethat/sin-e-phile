//! A profile's taste model, from its database rows (Phase 15): its signals read, weighed
//! and decayed, its modes built from the liked titles' vectors, and recommendations taken
//! across the modes.

use std::collections::{HashMap, HashSet};

use sinephile_persistence::repositories::{EpisodeRepository, MediaRepository, ProfileRepository};
use sinephile_persistence::{Db, DbError};
use sinephile_search_engine::Semantic;

use crate::modes::{interleave_by_weight, modes, weigh, Mode, Signal};

/// Days since 1970 for "2026-11-07 12:00:00" or "2026-11-07T12:00:00Z".
pub fn day_of(text: &str) -> Option<f64> {
    let d = text.get(..10)?;
    let mut p = d.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, dd) = (p.next()??, p.next()??, p.next()??);
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) as f64)
}

/// Parts of a show, or of a series of books, finished before it counts as one gone through: once, however many follow.
/// Fewer if it has fewer.
pub const FOLLOWED: usize = 3;

/// Every signal of a profile with its age in days at `today` (days since 1970).
pub async fn signals(
    db: &Db,
    profile: i64,
    today: f64,
) -> Result<Vec<(i64, Signal, f64)>, DbError> {
    let profiles = ProfileRepository::new(db);
    let media = MediaRepository::new(db);
    let age = |t: &str| day_of(t).map_or(0.0, |d| (today - d).max(0.0));
    let mut out = Vec::new();
    let mut viewings = profiles.viewings(profile).await?;
    viewings.extend(profiles.readings(profile).await?);
    let ids: Vec<i64> = viewings.iter().map(|v| v.media_item_id).collect();
    let whole: HashMap<i64, i64> = EpisodeRepository::new(db)
        .series_of_many(&ids)
        .await?
        .into_iter()
        .collect();
    // Each show or series of books with parts met: the parts finished, and when one last was.
    let mut parts: HashMap<i64, (HashSet<i64>, f64)> = HashMap::new();
    for v in viewings {
        if let Some(series) = whole.get(&v.media_item_id) {
            let (finished, last) = parts
                .entry(*series)
                .or_insert_with(|| (HashSet::new(), f64::MAX));
            if v.completed {
                finished.insert(v.media_item_id);
                *last = last.min(age(&v.started_at));
            }
            continue;
        }
        let s = if v.completed {
            Signal::Completed
        } else {
            let runtime = media
                .by_id(v.media_item_id)
                .await?
                .and_then(|m| m.runtime_minutes)
                .map(|r| r as f64 * 60.0);
            Signal::Abandoned {
                at: v.stopped_at_seconds.unwrap_or(v.watched_seconds) as f64,
                runtime,
            }
        };
        out.push((v.media_item_id, s, age(&v.started_at)));
    }
    let begun: Vec<i64> = parts.keys().copied().collect();
    let there_are: HashMap<i64, i64> = EpisodeRepository::new(db)
        .how_many_of(&begun)
        .await?
        .into_iter()
        .collect();
    for (series, (finished, last)) in parts {
        let all = there_are.get(&series).copied().unwrap_or(0);
        let followed = finished.len() >= FOLLOWED || (all > 0 && finished.len() as i64 >= all);
        // One begun is met, and says no more until it is followed.
        out.push(match followed {
            true => (series, Signal::Completed, last),
            false => (series, Signal::AlreadySeen, 0.0),
        });
    }
    for (id, stars, at) in profiles.ratings(profile).await? {
        out.push((id, Signal::Rated(stars), age(&at)));
    }
    for id in profiles.watchlist(profile).await? {
        out.push((id, Signal::Watchlisted, 0.0));
    }
    for id in profiles.to_read(profile).await? {
        out.push((id, Signal::Watchlisted, 0.0));
    }
    // Phase 18's dismissals: "not for me" against the title, "already seen" as met. "Not
    // right now" says nothing of taste.
    for (id, kind, at) in sinephile_persistence::repositories::DiscoveryRepository::new(db)
        .dismissed(profile)
        .await?
    {
        match kind.as_str() {
            "not_for_me" => out.push((id, Signal::NotForMe, age(&at))),
            "already_seen" => out.push((id, Signal::AlreadySeen, age(&at))),
            _ => {}
        }
    }
    Ok(out)
}

/// The modes of a profile's taste at `today`, and every title it has signals for (so a
/// recommendation never offers what it has already met).
pub async fn build(
    db: &Db,
    semantic: &Semantic,
    profile: i64,
    today: f64,
) -> Result<(Vec<Mode>, HashSet<i64>), DbError> {
    let weighed = weigh(&signals(db, profile, today).await?);
    let seen: HashSet<i64> = weighed.iter().map(|(id, _)| *id).collect();
    let liked: Vec<(i64, Vec<f32>, f64)> = weighed
        .into_iter()
        .filter(|(_, w)| *w > 0.0)
        .filter_map(|(id, w)| {
            let v = semantic.vector(id)?;
            Some((id, v.iter().map(|x| f32::from(*x)).collect(), w))
        })
        .collect();
    Ok((modes(&liked), seen))
}

/// Each profile's modes, kept until its signals change (`signal_fingerprint`): building
/// them is k-means six times over hundreds of vectors (about 260 ms for 650 films), and a
/// profile switch should not pay that while nothing has changed.
/// A profile's fingerprint, its modes, and the titles it has met.
type Cached = (String, Vec<Mode>, HashSet<i64>);

#[derive(Default)]
pub struct ModelCache {
    inner: std::sync::Mutex<std::collections::HashMap<i64, Cached>>,
    /// Each mood shelf's sentence, embedded once per run of the app (Phase 18).
    pub moods: crate::mood::MoodVectors,
    /// Home's rails as last built for each profile: what Surprise me picks from while they
    /// are current (`home::recent`).
    pub(crate) homes: std::sync::Mutex<std::collections::HashMap<i64, crate::home::Built>>,
    /// What the discovery rails read that does not depend on the profile (titles' facts, the
    /// acclaimed), and when it was first read: kept between Homes for [`FACTS_FOR`].
    discover: std::sync::Mutex<Option<(std::time::Instant, crate::discover::Cache)>>,
}

/// How long the discovery rails' catalogue facts are kept between Homes. Facts change at
/// most hourly, when the hourly pass asks Wikidata for countries (ADR-0055). Read again on
/// every Home, they were 380 of a profile switch's 1,000 ms (B20, 2026-12-24).
pub const FACTS_FOR: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Past this many titles' facts the cache starts again: a bound on memory however many
/// profiles share it (about 7,000 titles a profile's Home reads).
pub const FACTS_KEPT: usize = 40_000;

impl ModelCache {
    /// The discovery rails' kept facts, taken out for one Home, or an empty cache when there
    /// are none, they are older than [`FACTS_FOR`], or they have grown past [`FACTS_KEPT`].
    /// Taken rather than borrowed, because gathering awaits the database and a lock may not
    /// be held across an await; [`Self::keep_discover`] puts it back.
    pub(crate) fn take_discover(&self) -> (std::time::Instant, crate::discover::Cache) {
        let kept = self.discover.lock().ok().and_then(|mut d| d.take());
        match kept {
            Some((at, cache)) if at.elapsed() < FACTS_FOR && cache.len() <= FACTS_KEPT => {
                (at, cache)
            }
            _ => (std::time::Instant::now(), crate::discover::Cache::default()),
        }
    }

    /// Put back what [`Self::take_discover`] took, with the time it was first read.
    pub(crate) fn keep_discover(&self, at: std::time::Instant, cache: crate::discover::Cache) {
        if let Ok(mut d) = self.discover.lock() {
            *d = Some((at, cache));
        }
    }

    /// The profile's modes and the titles it has met, built now only if its signals moved.
    pub async fn get(
        &self,
        db: &Db,
        semantic: &Semantic,
        profile: i64,
        today: f64,
    ) -> Result<(Vec<Mode>, HashSet<i64>), DbError> {
        let fingerprint = ProfileRepository::new(db)
            .signal_fingerprint(profile)
            .await?;
        if let Some((f, m, met)) = self
            .inner
            .lock()
            .ok()
            .and_then(|c| c.get(&profile).cloned())
        {
            if f == fingerprint {
                return Ok((m, met));
            }
        }
        let (m, met) = build(db, semantic, profile, today).await?;
        if let Ok(mut c) = self.inner.lock() {
            c.insert(profile, (fingerprint, m.clone(), met.clone()));
        }
        Ok((m, met))
    }
}

/// `k` titles across the modes, in proportion to their weight, none already met.
pub fn recommend(semantic: &Semantic, modes: &[Mode], k: usize, seen: &HashSet<i64>) -> Vec<i64> {
    let lists: Vec<(f64, Vec<i64>)> = modes
        .iter()
        .map(|m| (m.weight, crate::nearest(semantic, &m.direction, k, seen)))
        .collect();
    interleave_by_weight(&lists, k)
}

/// How much "what you love", in the profile's own words, counts among the modes.
pub const WORDS_WEIGHT: f64 = 0.2;

/// Add "what you love" as a mode of its own, weighted [`WORDS_WEIGHT`] (or alone, when
/// there is no history yet), the others scaled to make room.
pub fn add_words(modes: &mut Vec<Mode>, vector: Vec<f32>) {
    let n = vector.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    let direction: Vec<f32> = vector.iter().map(|x| x / n).collect();
    let w = if modes.is_empty() { 1.0 } else { WORDS_WEIGHT };
    for m in modes.iter_mut() {
        m.weight *= 1.0 - w;
    }
    modes.push(Mode {
        direction,
        weight: w,
        members: Vec::new(),
    });
}

/// How much being widely seen counts against being close to a taste. Chosen on users who
/// do not judge it (`eval taste --tune`; docs/eval-results.md).
pub const POPULARITY_PRIOR: f64 = 0.5;

/// Rank candidates by closeness to the nearest mode plus `prior` times how widely seen they
/// are (log votes over the most-voted's): a taste picks among films, and the films most
/// people have seen are, other things equal, the likelier favourites. `candidates`:
/// (title, its vector, votes).
pub fn rank(
    modes: &[Mode],
    candidates: &[(i64, Vec<f32>, i64)],
    max_votes: i64,
    prior: f64,
    k: usize,
) -> Vec<i64> {
    let top = ((max_votes.max(1) + 1) as f64).log10();
    let mut scored: Vec<(f64, i64)> = candidates
        .iter()
        .map(|(id, v, votes)| {
            let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
            let near = modes
                .iter()
                .map(|m| {
                    m.direction
                        .iter()
                        .zip(v)
                        .map(|(a, b)| a * b / n)
                        .sum::<f32>()
                })
                .fold(f32::MIN, f32::max);
            let pop = (((*votes).max(0) + 1) as f64).log10() / top;
            (f64::from(near) + prior * pop, *id)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().take(k).map(|(_, id)| id).collect()
}

/// [`rank`] over the modes' nearest and the most-voted titles, none already met.
pub fn recommend_with_prior(
    semantic: &Semantic,
    modes: &[Mode],
    k: usize,
    seen: &HashSet<i64>,
    popular: &[(i64, i64)],
    prior: f64,
) -> Vec<i64> {
    let mut pool: Vec<i64> = recommend(semantic, modes, k, seen);
    pool.extend(
        popular
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| !seen.contains(id)),
    );
    let votes: std::collections::HashMap<i64, i64> = popular.iter().copied().collect();
    let max_votes = popular.iter().map(|(_, v)| *v).max().unwrap_or(1);
    let mut taken = HashSet::new();
    let candidates: Vec<(i64, Vec<f32>, i64)> = pool
        .into_iter()
        .filter(|id| taken.insert(*id))
        .filter_map(|id| {
            let v = semantic.index.vector(id)?;
            Some((
                id,
                v.iter().map(|x| f32::from(*x)).collect(),
                votes.get(&id).copied().unwrap_or(0),
            ))
        })
        .collect();
    rank(modes, &candidates, max_votes, prior, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closeness_decides_and_popularity_breaks_near_ties() {
        let m = vec![Mode {
            direction: vec![1.0, 0.0],
            weight: 1.0,
            members: vec![],
        }];
        let c = vec![
            (1, vec![1.0, 0.0], 10),          // exactly the taste, barely seen
            (2, vec![0.96, 0.28], 1_000_000), // nearly the taste, seen by everyone
            (3, vec![0.0, 1.0], 1_000_000),   // not the taste, seen by everyone
        ];
        assert_eq!(
            rank(&m, &c, 1_000_000, 0.0, 3),
            vec![1, 2, 3],
            "no prior: closeness alone"
        );
        assert_eq!(
            rank(&m, &c, 1_000_000, 0.3, 2),
            vec![2, 1],
            "a near miss everyone loved comes first"
        );
        assert_eq!(
            rank(&m, &c, 1_000_000, 0.3, 3)[2],
            3,
            "popularity alone does not beat the taste"
        );
    }

    #[test]
    fn stored_times_read_as_days() {
        assert_eq!(day_of("1970-01-02 00:00:00"), Some(1.0));
        assert_eq!(day_of("2026-11-07T12:00:00Z"), Some(20_764.0));
        assert_eq!(day_of("nonsense"), None);
    }

    #[test]
    fn the_discovery_facts_are_kept_between_homes_for_an_hour() {
        // B20: what one Home read comes back to the next, with the time it was first read.
        let cache = ModelCache::default();
        let (at, facts) = cache.take_discover();
        assert!(facts.is_empty());
        cache.keep_discover(at, crate::discover::Cache::with_facts(3));
        let (again, facts) = cache.take_discover();
        assert_eq!((again, facts.len()), (at, 3));

        // Older than an hour, or past the bound, it starts again.
        let old = std::time::Instant::now()
            .checked_sub(FACTS_FOR + std::time::Duration::from_secs(1))
            .expect("the clock is past an hour");
        cache.keep_discover(old, crate::discover::Cache::with_facts(3));
        assert!(cache.take_discover().1.is_empty(), "an hour old");
        cache.keep_discover(at, crate::discover::Cache::with_facts(FACTS_KEPT + 1));
        assert!(cache.take_discover().1.is_empty(), "too many kept");
    }
}
