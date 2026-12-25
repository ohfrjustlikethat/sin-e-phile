//! Smart views over one list (Phase 20, 20.2; `docs/specs/smart-views.md`): Available now, Hard to find, Short enough
//! for tonight, Matches your mood and Newly available. A view is a filter and an order over the list, never a copy,
//! and each title it shows carries why ([`Why`]), so the page can say it in a line.
//!
//! The choosing is pure: [`Facts`] in, [`Shown`] out, so every rule in the spec is a unit test. What the facts are
//! made of (files on this PC, downloads, Playable now, the sources' last answers, meaning) is gathered by the caller.

use std::collections::{HashMap, HashSet};

use sinephile_persistence::repositories::{
    AvailabilityRepository, DownloadRepository, DownloadState, LibraryRepository, ListRef,
    ListRepository, MediaRepository, PlayableRepository,
};
use sinephile_persistence::time::secs_of;
use sinephile_persistence::{Db, DbError};

use crate::hybrid::Meaning;

/// Seconds in a day.
const DAY: i64 = 86_400;
/// The sources' answer counts as current this long.
pub const FRESH_DAYS: i64 = 7;
/// "Hard to find" trusts a check this old.
pub const HARD_DAYS: i64 = 30;
/// "Newly available" lasts this long.
pub const NEW_DAYS: i64 = 14;
/// Tonight's longest film, however early it is: "short enough" means short.
pub const TONIGHT_MAX: i64 = 150;
/// After tonight ends, or with under an hour left: a short one.
pub const LATE_MAX: i64 = 100;
/// Before this (minutes past midnight), it is still last night: late.
const MORNING: i64 = 5 * 60;
/// Tonight ends here unless the person chose otherwise: 23:30.
pub const BEDTIME: i64 = 23 * 60 + 30;
/// A mood's cut: a title matches when it is as close to the mood's sentence as the nearest tenth of the meaning index,
/// about the share of films a mood like "tense" or "funny and kind" describes. (The nearest 2%, tried first, matched
/// 0 or 1 of a real 50-title watchlist per mood: docs/eval-results.md, Phase 20 E4.)
pub const MOOD_SHARE: f64 = 0.10;

/// What the sources said the last time they were asked about a title.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Availability {
    pub streams: i64,
    pub checked_at: i64,
    /// When a check first found streams after finding none.
    pub became_at: Option<i64>,
}

/// One title on the list, with what the views need to know about it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub id: i64,
    /// The list's order, 0 the top.
    pub place: usize,
    /// 0 none to 3 most.
    pub priority: i64,
    /// A film's runtime; a show's, an episode's.
    pub runtime_minutes: Option<i64>,
    pub on_this_pc: bool,
    pub downloaded: bool,
    pub playable_now: bool,
    pub availability: Option<Availability>,
    /// Cosine to the chosen mood's sentence, when the title has a meaning.
    pub closeness: Option<f32>,
    /// IMDb's genres, for the moods' gates.
    pub genres: Vec<String>,
}

/// Why a title is in a view.
#[derive(Debug, Clone, PartialEq)]
pub enum Why {
    OnThisPc,
    Downloaded,
    FreeToStream,
    Sources { streams: i64, checked_at: i64 },
    NoSource { checked_at: i64 },
    FitsTonight { minutes: i64, done_by: i64 },
    CloseToMood { closeness: f32 },
    Found { at: i64 },
}

/// A title in a view, in the view's order.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub id: i64,
    pub why: Why,
}

/// Highest priority first, then the list's own order.
fn by_priority(a: &Facts, b: &Facts) -> std::cmp::Ordering {
    b.priority.cmp(&a.priority).then(a.place.cmp(&b.place))
}

fn fresh(a: &Availability, now: i64) -> bool {
    now - a.checked_at <= FRESH_DAYS * DAY
}

/// Why a title plays without a search, if it does: on this PC, downloaded, Playable now, or the sources had it lately.
pub fn plays_now(f: &Facts, now: i64) -> Option<Why> {
    if f.on_this_pc {
        Some(Why::OnThisPc)
    } else if f.downloaded {
        Some(Why::Downloaded)
    } else if f.playable_now {
        Some(Why::FreeToStream)
    } else {
        f.availability
            .filter(|a| a.streams > 0 && fresh(a, now))
            .map(|a| Why::Sources {
                streams: a.streams,
                checked_at: a.checked_at,
            })
    }
}

/// Available now: what plays without a search; this PC's first, then by priority and the list's order.
pub fn available_now(list: &[Facts], now: i64) -> Vec<Shown> {
    let mut v: Vec<(&Facts, Why)> = list
        .iter()
        .filter_map(|f| Some((f, plays_now(f, now)?)))
        .collect();
    let local = |w: &Why| matches!(w, Why::OnThisPc | Why::Downloaded);
    v.sort_by(|(a, wa), (b, wb)| local(wb).cmp(&local(wa)).then(by_priority(a, b)));
    v.into_iter()
        .map(|(f, why)| Shown { id: f.id, why })
        .collect()
}

/// Hard to find: the sources were asked within [`HARD_DAYS`] and had nothing, and it is not on this PC. By priority,
/// then the oldest check first (the longest unfound).
pub fn hard_to_find(list: &[Facts], now: i64) -> Vec<Shown> {
    let mut v: Vec<(&Facts, i64)> = list
        .iter()
        .filter(|f| !f.on_this_pc && !f.downloaded && !f.playable_now)
        .filter_map(|f| {
            let a = f.availability?;
            (a.streams == 0 && now - a.checked_at <= HARD_DAYS * DAY).then_some((f, a.checked_at))
        })
        .collect();
    v.sort_by(|(a, ca), (b, cb)| {
        b.priority
            .cmp(&a.priority)
            .then(ca.cmp(cb))
            .then(a.place.cmp(&b.place))
    });
    v.into_iter()
        .map(|(f, checked_at)| Shown {
            id: f.id,
            why: Why::NoSource { checked_at },
        })
        .collect()
}

/// The longest a title may run tonight, at `now` (minutes past midnight) with tonight ending at `bedtime`.
pub fn tonight_limit(now: i64, bedtime: i64) -> i64 {
    let left = bedtime - now;
    if now < MORNING || left < 60 {
        LATE_MAX
    } else {
        left.min(TONIGHT_MAX)
    }
}

/// Short enough for tonight: what fits the limit, by priority, then the longest that fits (the most film for the
/// evening). Also how many on the list have no runtime and so cannot be judged.
pub fn short_enough(list: &[Facts], now: i64, bedtime: i64) -> (Vec<Shown>, usize) {
    let limit = tonight_limit(now, bedtime);
    let unknown = list.iter().filter(|f| f.runtime_minutes.is_none()).count();
    let mut v: Vec<(&Facts, i64)> = list
        .iter()
        .filter_map(|f| {
            f.runtime_minutes
                .filter(|&m| m > 0 && m <= limit)
                .map(|m| (f, m))
        })
        .collect();
    v.sort_by(|(a, ma), (b, mb)| {
        b.priority
            .cmp(&a.priority)
            .then(mb.cmp(ma))
            .then(a.place.cmp(&b.place))
    });
    let shown = v
        .into_iter()
        .map(|(f, minutes)| Shown {
            id: f.id,
            why: Why::FitsTonight {
                minutes,
                done_by: (now + minutes).rem_euclid(24 * 60),
            },
        })
        .collect();
    (shown, unknown)
}

/// Each mood's genre gate (docs/specs/smart-views.md): a title needs one genre of the first set and none of the second.
/// Meaning alone failed three of six moods on a real watchlist: documents say what a film is about, not how it feels.
pub fn gate(mood_key: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match mood_key {
        "mood_slow" => (
            &["Drama", "Romance", "Documentary", "Animation"],
            &["Comedy", "Action", "Horror", "Thriller"],
        ),
        "mood_tense" => (
            &["Thriller", "Crime", "Horror", "Mystery", "War"],
            &["Comedy", "Family", "Animation"],
        ),
        "mood_kind" => (
            &["Comedy", "Family", "Animation", "Romance"],
            &["Horror", "Thriller", "Crime", "War"],
        ),
        "mood_strange" => (
            &["Fantasy", "Mystery", "Sci-Fi"],
            &["Documentary", "Comedy"],
        ),
        "mood_sweeping" => (
            &["Adventure", "History", "War", "Western", "Biography"],
            &["Horror", "Comedy"],
        ),
        "mood_devastating" => (
            &["Drama"],
            &["Comedy", "Action", "Fantasy", "Animation", "Family"],
        ),
        _ => (&[], &[]),
    }
}

/// Whether a title's genres pass a mood's gate. A mood without a gate lets everything through.
pub fn passes(mood_key: &str, genres: &[String]) -> bool {
    let (any, none) = gate(mood_key);
    let has = |g: &&str| genres.iter().any(|x| x.eq_ignore_ascii_case(g));
    (any.is_empty() || any.iter().any(has)) && !none.iter().any(has)
}

/// Matches your mood: as close to the mood's sentence as `cut`, within its length limit, through its genre gate; the
/// closest first.
pub fn by_mood(list: &[Facts], cut: f32, mood: &crate::mood::Mood) -> Vec<Shown> {
    let max_minutes = mood.max_minutes;
    let mut v: Vec<(&Facts, f32)> = list
        .iter()
        .filter(|f| passes(mood.key, &f.genres))
        .filter(|f| max_minutes.is_none_or(|max| f.runtime_minutes.is_some_and(|m| m <= max)))
        .filter_map(|f| f.closeness.filter(|&c| c >= cut).map(|c| (f, c)))
        .collect();
    v.sort_by(|(a, ca), (b, cb)| cb.total_cmp(ca).then(a.place.cmp(&b.place)));
    v.into_iter()
        .map(|(f, closeness)| Shown {
            id: f.id,
            why: Why::CloseToMood { closeness },
        })
        .collect()
}

/// Newly available: found by the sources within [`NEW_DAYS`], the newest first.
pub fn newly_available(list: &[Facts], now: i64) -> Vec<Shown> {
    let mut v: Vec<(&Facts, i64)> = list
        .iter()
        .filter_map(|f| {
            let at = f.availability?.became_at?;
            (now - at <= NEW_DAYS * DAY).then_some((f, at))
        })
        .collect();
    v.sort_by(|(a, x), (b, y)| y.cmp(x).then(a.place.cmp(&b.place)));
    v.into_iter()
        .map(|(f, at)| Shown {
            id: f.id,
            why: Why::Found { at },
        })
        .collect()
}

fn unit(v: &[f32]) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n == 0.0 {
        Vec::new()
    } else {
        v.iter().map(|x| x / n).collect()
    }
}

/// Cosine of two vectors.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let (a, b) = (unit(a), unit(b));
    a.iter().zip(&b).map(|(x, y)| x * y).sum()
}

/// A mood's cut: the cosine to its sentence of the title at [`MOOD_SHARE`] of the meaning index's `indexed` titles,
/// so "matches" means as close as the nearest tenth of everything. `None` without a meaning index.
pub fn mood_cut(semantic: &dyn Meaning, mood: &[f32], indexed: usize) -> Option<f32> {
    let k = ((indexed as f64) * MOOD_SHARE).ceil().max(1.0) as usize;
    let near = semantic.nearest(&unit(mood), k, &HashSet::new());
    let last = *near.last()?;
    Some(cosine(mood, &semantic.vector(last)?))
}

/// Each title's cosine to a mood's sentence, for the titles with a meaning.
pub fn closeness_to(semantic: &dyn Meaning, mood: &[f32], ids: &[i64]) -> HashMap<i64, f32> {
    ids.iter()
        .filter_map(|&id| Some((id, cosine(mood, &semantic.vector(id)?))))
        .collect()
}

/// What the views need about each title on one of a profile's lists, in the list's order
/// (`docs/specs/smart-views.md`, section 1). `closeness` is each title's cosine to the chosen mood, when there is one.
pub async fn gather(
    db: &Db,
    profile: i64,
    list: ListRef,
    closeness: &HashMap<i64, f32>,
) -> Result<Vec<Facts>, DbError> {
    let entries = ListRepository::new(db).entries(profile, list).await?;
    let ids: Vec<i64> = entries.iter().map(|e| e.media_item_id).collect();
    let mut known: HashMap<i64, (Option<i64>, Vec<String>)> = MediaRepository::new(db)
        .facts(&ids)
        .await?
        .into_iter()
        .map(|f| (f.id, (f.runtime_minutes, f.genres)))
        .collect();
    let library = LibraryRepository::new(db);
    let mut here: HashSet<i64> = library.library_titles(false).await?.into_iter().collect();
    here.extend(library.library_titles(true).await?);
    let downloaded: HashSet<i64> = DownloadRepository::new(db)
        .all()
        .await?
        .into_iter()
        .filter(|d| d.state == DownloadState::Done)
        .filter_map(|d| d.media_item_id)
        .collect();
    let playable: HashSet<i64> = PlayableRepository::new(db)
        .list(10_000)
        .await?
        .into_iter()
        .collect();
    let answers = AvailabilityRepository::new(db).of(&ids).await?;
    Ok(entries
        .into_iter()
        .enumerate()
        .map(|(place, e)| {
            let id = e.media_item_id;
            Facts {
                id,
                place,
                priority: e.priority,
                runtime_minutes: known.get(&id).and_then(|k| k.0),
                on_this_pc: here.contains(&id),
                downloaded: downloaded.contains(&id),
                playable_now: playable.contains(&id),
                availability: answers.get(&id).and_then(|a| {
                    Some(Availability {
                        streams: a.streams,
                        checked_at: secs_of(&a.checked_at)?,
                        became_at: a.became_available_at.as_deref().and_then(secs_of),
                    })
                }),
                closeness: closeness.get(&id).copied(),
                genres: known.remove(&id).map(|k| k.1).unwrap_or_default(),
            }
        })
        .collect())
}
