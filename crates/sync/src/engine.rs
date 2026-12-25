//! One sync of a profile with Trakt (docs/specs/sync.md, sections 2 and 3). In order: Trakt's last activity times
//! decide what is pulled; watches, ratings and the watchlist are merged under the nine rules; the collection is sent
//! out; then the queue of writes goes, one request a kind, a pause between. Links (what was synced, item by item) are
//! what make the run idempotent and let a removal be told from a first sight.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use sinephile_metadata_api::Transport;
use sinephile_persistence::model::{IdSource, MediaKind};
use sinephile_persistence::repositories::{
    LibraryRepository, Link, ListRef, ListRepository, MediaRepository, ProfileRepository,
    SyncRepository, SyncState,
};
use sinephile_persistence::time::{iso_of, secs_of_any, sql_of};
use sinephile_persistence::Db;

use crate::api::{Client, TraktError, LONGEST_WAIT};
use crate::{auth, SERVICE};

/// Two watches of one title this close are one sitting (rule 2): a scrobble and a mark by hand, Trakt's rounding.
pub const SAME_SITTING: i64 = 600;

/// What one sync moved, and why it stopped if it did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub watches_in: usize,
    pub watches_out: usize,
    pub ratings_in: usize,
    pub ratings_out: usize,
    pub saved_in: usize,
    pub saved_out: usize,
    pub collected_out: usize,
    /// Removed here because they were removed on Trakt, and the other way.
    pub removed_here: usize,
    pub removed_there: usize,
    pub conflicts: usize,
    pub unplaced: usize,
    /// Writes still waiting after the run.
    pub queued: usize,
    pub error: Option<String>,
}

/// Something Trakt has, by the time it gives and the catalogue item it is, when the catalogue has it.
struct Remote {
    item: Option<i64>,
    key: String,
    title: String,
    year: Option<i64>,
    kind: &'static str,
    at: i64,
    value: Option<i64>,
    history_id: Option<String>,
}

fn text_at<'v>(v: &'v Value, path: &[&str]) -> Option<&'v str> {
    path.iter()
        .try_fold(v, |v, k| v.get(*k))
        .and_then(Value::as_str)
}

/// A pulled item's own object ("movie", "show" or "episode") and what it says of itself.
fn read_item(
    v: &Value,
    at_field: &str,
) -> Option<(String, String, Option<i64>, &'static str, i64)> {
    let (kind, obj) = ["movie", "episode", "show"]
        .iter()
        .find_map(|k| v.get(*k).map(|o| (*k, o)))?;
    let imdb = obj
        .pointer("/ids/imdb")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let title = obj
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let title = match (kind, v.pointer("/show/title").and_then(Value::as_str)) {
        ("episode", Some(show)) => format!("{show}: {title}"),
        _ => title,
    };
    let year = obj
        .get("year")
        .and_then(Value::as_i64)
        .or_else(|| v.pointer("/show/year").and_then(Value::as_i64));
    let at = v
        .get(at_field)
        .and_then(Value::as_str)
        .and_then(secs_of_any)?;
    Some((imdb, title, year, kind, at))
}

async fn pull(
    c: &Client<'_>,
    media: &MediaRepository<'_>,
    path: &str,
    at: &str,
) -> Result<Vec<Remote>, TraktError> {
    let rows = c.get_all(path).await?;
    let mut out = Vec::new();
    for v in &rows {
        let Some((imdb, title, year, kind, at)) = read_item(v, at) else {
            continue;
        };
        let key = if imdb.is_empty() {
            format!("{kind}:{title}:{}", year.unwrap_or(0))
        } else {
            format!("imdb:{imdb}")
        };
        out.push(Remote {
            item: None,
            key,
            title,
            year,
            kind,
            at,
            value: v.get("rating").and_then(Value::as_i64),
            history_id: v.get("id").and_then(|i| {
                i.as_i64()
                    .map(|n| n.to_string())
                    .or_else(|| i.as_str().map(String::from))
            }),
        });
    }
    // Placed by IMDb id: the catalogue's own key for films, shows and episodes alike.
    let imdbs: Vec<String> = out
        .iter()
        .filter_map(|r| r.key.strip_prefix("imdb:").map(String::from))
        .collect();
    let found = media.items_by_external(IdSource::Imdb, &imdbs).await?;
    for r in &mut out {
        r.item = r
            .key
            .strip_prefix("imdb:")
            .and_then(|tt| found.get(tt).copied());
    }
    Ok(out)
}

/// What a scrobble calls a title: a film is a "movie", an episode an "episode"; anything else is not scrobbled.
pub fn kind_word(kind: MediaKind) -> Option<&'static str> {
    match kind {
        MediaKind::Film | MediaKind::AnimeFilm => Some("movie"),
        MediaKind::Episode => Some("episode"),
        _ => None,
    }
}

/// What a write says about an item: its kind's list in Trakt's body and its ids.
fn kind_list(kind: MediaKind) -> Option<&'static str> {
    match kind {
        MediaKind::Film | MediaKind::AnimeFilm => Some("movies"),
        MediaKind::Episode => Some("episodes"),
        MediaKind::Series | MediaKind::AnimeSeries => Some("shows"),
        _ => None,
    }
}

/// Sync one profile with Trakt at `now`, `pause` between writes (one write a second, Trakt's limit).
pub async fn sync(
    db: &Db,
    http: &dyn Transport,
    profile: i64,
    now: i64,
    pause: Duration,
) -> Result<Report, TraktError> {
    let (client_id, access) = auth::current(db, http, profile, now).await?;
    let c = Client::new(http, &client_id, &access);
    let repo = SyncRepository::new(db);
    let state = repo.state(profile, SERVICE).await?;
    let result = run(db, &c, profile, now, pause, &state).await;
    match result {
        Ok((report, activities)) => {
            let moved = serde_json::to_string(&report).ok();
            repo.set_state(
                profile,
                SERVICE,
                &SyncState {
                    activities: Some(activities),
                    synced_at: Some(iso_of(now)),
                    moved,
                    last_error: report.error.clone(),
                },
            )
            .await?;
            Ok(report)
        }
        Err(e) => {
            if e == TraktError::SignedOut {
                auth::forget(db, profile).await?;
            }
            repo.set_state(
                profile,
                SERVICE,
                &SyncState {
                    last_error: Some(e.to_string()),
                    ..Default::default()
                },
            )
            .await?;
            Err(e)
        }
    }
}

async fn run(
    db: &Db,
    c: &Client<'_>,
    profile: i64,
    now: i64,
    pause: Duration,
    state: &SyncState,
) -> Result<(Report, String), TraktError> {
    let repo = SyncRepository::new(db);
    let media = MediaRepository::new(db);
    let profiles = ProfileRepository::new(db);
    let lists = ListRepository::new(db);
    let mut report = Report::default();
    let first = state.synced_at.is_none();
    let synced = state
        .synced_at
        .as_deref()
        .and_then(secs_of_any)
        .unwrap_or(0);

    let (acts, _) = c.get("/sync/last_activities").await?;
    let old: Value = state
        .activities
        .as_deref()
        .and_then(|a| serde_json::from_str(a).ok())
        .unwrap_or(Value::Null);
    // What is still waiting to be placed is asked for again each time, so a catalogue refresh can place it (rule 5).
    let retry = !repo.unplaced(profile, SERVICE).await?.is_empty();
    let moved = |paths: &[[&str; 2]]| {
        first || retry || paths.iter().any(|p| text_at(&acts, p) != text_at(&old, p))
    };
    let queued_ops: Vec<(String, i64, String, Option<String>)> = repo
        .queue(profile, SERVICE)
        .await?
        .into_iter()
        .map(|q| (q.op, q.media_item_id, q.at, q.remote_id))
        .collect();
    let is_queued = |op: &str, item: i64, at: &str| {
        queued_ops
            .iter()
            .any(|q| q.0 == op && q.1 == item && q.2 == at)
    };
    let mut placed_keys: HashSet<String> = HashSet::new();
    let mut unplaced: Vec<Remote> = Vec::new();

    // ── Watches: films' and episodes' history (rules 1, 2, 3, 6) ──
    let remote_watches = if moved(&[["movies", "watched_at"], ["episodes", "watched_at"]]) {
        let mut r = pull(c, &media, "/sync/history/movies", "watched_at").await?;
        r.extend(pull(c, &media, "/sync/history/episodes", "watched_at").await?);
        Some(r)
    } else {
        None
    };
    let mut links = repo.links(profile, SERVICE, "watch").await?;
    let local: Vec<(i64, String)> = profiles
        .viewings(profile)
        .await?
        .into_iter()
        // A viewing given up part-way is not a watch, here or on Trakt.
        .filter(|v| v.completed)
        .map(|v| (v.media_item_id, v.started_at))
        .collect();
    if let Some(remote) = &remote_watches {
        // A watch sent earlier, whose history id was not known: learnt now by its sitting.
        for l in links
            .iter_mut()
            .filter(|l| l.remote_id.is_empty() && !l.local_at.starts_with("scrobble:"))
        {
            let t = secs_of_any(&l.local_at).unwrap_or(0);
            if let Some(r) = remote
                .iter()
                .find(|r| r.item == Some(l.media_item_id) && (r.at - t).abs() <= SAME_SITTING)
            {
                if let Some(id) = &r.history_id {
                    repo.link(
                        profile,
                        SERVICE,
                        "watch",
                        l.media_item_id,
                        &l.local_at,
                        id,
                        Some(&iso_of(r.at)),
                        &iso_of(now),
                    )
                    .await?;
                    l.remote_id = id.clone();
                }
            }
        }
        let known: HashSet<&str> = links
            .iter()
            .map(|l| l.remote_id.as_str())
            .filter(|id| !id.is_empty())
            .collect();
        let mut taken: HashSet<(i64, String)> = links
            .iter()
            .map(|l| (l.media_item_id, l.local_at.clone()))
            .collect();
        let mut new_links = Vec::new();
        for r in remote {
            let Some(id) = r.history_id.clone() else {
                continue;
            };
            if known.contains(id.as_str()) {
                continue;
            }
            let Some(item) = r.item else {
                unplaced.push(Remote {
                    history_id: Some(id),
                    ..clone_remote(r)
                });
                continue;
            };
            placed_keys.insert(r.key.clone());
            // Removed here and waiting to be sent: it is not brought back.
            if queued_ops
                .iter()
                .any(|q| q.0 == "remove_watch" && q.3.as_deref() == Some(id.as_str()))
            {
                continue;
            }
            let near = local.iter().find(|(i, at)| {
                *i == item
                    && !taken.contains(&(*i, at.clone()))
                    && secs_of_any(at).is_some_and(|t| (t - r.at).abs() <= SAME_SITTING)
            });
            let local_at = match near {
                Some((_, at)) => at.clone(),
                None => {
                    let at = sql_of(r.at);
                    let runtime = media
                        .by_id(item)
                        .await?
                        .and_then(|m| m.runtime_minutes)
                        .unwrap_or(0)
                        * 60;
                    profiles
                        .record_watch_at(profile, item, runtime, true, &at)
                        .await?;
                    report.watches_in += 1;
                    at
                }
            };
            taken.insert((item, local_at.clone()));
            new_links.push((item, local_at, id, r.at));
        }
        for (item, local_at, id, at) in new_links {
            repo.link(
                profile,
                SERVICE,
                "watch",
                item,
                &local_at,
                &id,
                Some(&iso_of(at)),
                &iso_of(now),
            )
            .await?;
        }
        // Removed on Trakt since the last sync: a watch does not change, so its removal is always the newer (rule 3).
        if !first {
            let present: HashSet<&str> = remote
                .iter()
                .filter_map(|r| r.history_id.as_deref())
                .collect();
            for l in repo.links(profile, SERVICE, "watch").await? {
                if l.remote_id.is_empty() || present.contains(l.remote_id.as_str()) {
                    continue;
                }
                if !l.local_at.starts_with("scrobble:")
                    && profiles
                        .remove_watch_at(profile, l.media_item_id, &l.local_at)
                        .await?
                {
                    report.removed_here += 1;
                }
                repo.unlink(profile, SERVICE, "watch", l.media_item_id, &l.local_at)
                    .await?;
            }
        }
    }
    // Watches here not yet on Trakt go out; watches removed here since they were synced go too (rules 1, 3). Read
    // again: the pull may have brought watches in, and they are not removals.
    let local: Vec<(i64, String)> = profiles
        .viewings(profile)
        .await?
        .into_iter()
        // A viewing given up part-way is not a watch, here or on Trakt.
        .filter(|v| v.completed)
        .map(|v| (v.media_item_id, v.started_at))
        .collect();
    let local_set: HashSet<(i64, String)> = local.iter().cloned().collect();
    let links = repo.links(profile, SERVICE, "watch").await?;
    let linked: HashSet<(i64, String)> = links
        .iter()
        .map(|l| (l.media_item_id, l.local_at.clone()))
        .collect();
    for (item, at) in &local {
        if !linked.contains(&(*item, at.clone())) && !is_queued("add_watch", *item, at) {
            repo.enqueue(profile, SERVICE, "add_watch", *item, at, None, None)
                .await?;
        }
    }
    for l in &links {
        if l.local_at.starts_with("scrobble:")
            || local_set.contains(&(l.media_item_id, l.local_at.clone()))
        {
            continue;
        }
        if l.remote_id.is_empty() {
            // Its history id was never learnt: forgotten, and asked for again in full next time.
            repo.unlink(profile, SERVICE, "watch", l.media_item_id, &l.local_at)
                .await?;
        } else if !is_queued("remove_watch", l.media_item_id, &l.local_at) {
            repo.enqueue(
                profile,
                SERVICE,
                "remove_watch",
                l.media_item_id,
                &l.local_at,
                None,
                Some(&l.remote_id),
            )
            .await?;
        }
    }

    // ── Ratings: films' (rules 1, 3, 4) ──
    let remote_ratings = if moved(&[["movies", "rated_at"]]) {
        Some(pull(c, &media, "/sync/ratings/movies", "rated_at").await?)
    } else {
        None
    };
    let kinds = |ids: &[i64]| {
        let media = MediaRepository::new(db);
        let ids = ids.to_vec();
        async move {
            let mut out = HashMap::new();
            for id in ids {
                if let Some(m) = media.by_id(id).await? {
                    out.insert(id, m.kind);
                }
            }
            Ok::<_, TraktError>(out)
        }
    };
    let mine: Vec<(i64, i64, String)> = profiles.ratings_stored(profile).await?;
    let mine_ids: Vec<i64> = mine.iter().map(|r| r.0).collect();
    let mine_kinds = kinds(&mine_ids).await?;
    let local_r: HashMap<i64, (i64, i64)> = mine
        .into_iter()
        .filter(|(id, ..)| {
            matches!(
                mine_kinds.get(id),
                Some(MediaKind::Film | MediaKind::AnimeFilm)
            )
        })
        .filter_map(|(id, h, at)| Some((id, (h, secs_of_any(&at)?))))
        .collect();
    let rlinks: HashMap<i64, Link> = repo
        .links(profile, SERVICE, "rating")
        .await?
        .into_iter()
        .map(|l| (l.media_item_id, l))
        .collect();
    let mut remote_r: HashMap<i64, (i64, i64)> = HashMap::new();
    match &remote_ratings {
        Some(rs) => {
            for r in rs {
                match (r.item, r.value) {
                    (Some(item), Some(v)) => {
                        placed_keys.insert(r.key.clone());
                        remote_r.insert(item, (v, r.at));
                    }
                    (None, _) => unplaced.push(clone_remote(r)),
                    _ => {}
                }
            }
        }
        // Unchanged on Trakt since the last sync: as it was then.
        None => {
            for (item, l) in &rlinks {
                if let (Ok(v), Some(at)) = (
                    l.remote_id.parse::<i64>(),
                    l.remote_at.as_deref().and_then(secs_of_any),
                ) {
                    remote_r.insert(*item, (v, at));
                }
            }
        }
    }
    let mut items: Vec<i64> = local_r
        .keys()
        .chain(remote_r.keys())
        .chain(rlinks.keys())
        .copied()
        .collect();
    items.sort_unstable();
    items.dedup();
    for item in items {
        let (l, r, k) = (
            local_r.get(&item).copied(),
            remote_r.get(&item).copied(),
            rlinks.get(&item),
        );
        let k_synced = k.and_then(|k| secs_of_any(&k.synced_at)).unwrap_or(synced);
        let k_remote_at = k.and_then(|k| k.remote_at.as_deref().and_then(secs_of_any));
        let keep = |v: i64, at: i64| (v.to_string(), iso_of(at));
        match (l, r) {
            (Some((lv, _)), Some((rv, rat))) if lv == rv => {
                let (v, at) = keep(rv, rat);
                repo.link(
                    profile,
                    SERVICE,
                    "rating",
                    item,
                    "",
                    &v,
                    Some(&at),
                    &iso_of(now),
                )
                .await?;
            }
            (Some((lv, lat)), Some((rv, rat))) => {
                let changed_here = k.is_none() || lat > k_synced;
                let changed_there = k.is_none()
                    || k_remote_at.is_none_or(|t| rat > t)
                    || k.is_some_and(|k| k.remote_id != rv.to_string());
                let here_wins = if changed_here && changed_there {
                    // Both changed: the newer wins, a tie to this PC, and the other is kept (rule 4).
                    let here = lat >= rat;
                    let (kept, other, other_at, side) = if here {
                        (lv, rv, rat, "service")
                    } else {
                        (rv, lv, lat, "here")
                    };
                    repo.add_conflict(
                        profile,
                        SERVICE,
                        "rating",
                        item,
                        &kept.to_string(),
                        &other.to_string(),
                        &iso_of(other_at),
                        side,
                        &iso_of(now),
                    )
                    .await?;
                    report.conflicts += 1;
                    here
                } else {
                    changed_here
                };
                if here_wins {
                    repo.enqueue(profile, SERVICE, "rate", item, &iso_of(lat), Some(lv), None)
                        .await?;
                } else {
                    profiles
                        .rate_at(profile, item, rv, &iso_of(rat), &iso_of(now))
                        .await?;
                    let (v, at) = keep(rv, rat);
                    repo.link(
                        profile,
                        SERVICE,
                        "rating",
                        item,
                        "",
                        &v,
                        Some(&at),
                        &iso_of(now),
                    )
                    .await?;
                    report.ratings_in += 1;
                }
            }
            (Some((lv, lat)), None) => {
                if k.is_some() && lat <= k_synced {
                    // Removed on Trakt, and unchanged here since: the removal travels (rule 3).
                    profiles.rate(profile, item, None).await?;
                    repo.unlink(profile, SERVICE, "rating", item, "").await?;
                    report.removed_here += 1;
                } else {
                    repo.enqueue(profile, SERVICE, "rate", item, &iso_of(lat), Some(lv), None)
                        .await?;
                }
            }
            (None, Some((rv, rat))) => {
                if k.is_some() && k_remote_at.is_some_and(|t| rat <= t) {
                    // Removed here, and unchanged on Trakt since: the removal travels (rule 3).
                    repo.enqueue(profile, SERVICE, "unrate", item, &iso_of(now), None, None)
                        .await?;
                } else {
                    profiles
                        .rate_at(profile, item, rv, &iso_of(rat), &iso_of(now))
                        .await?;
                    let (v, at) = keep(rv, rat);
                    repo.link(
                        profile,
                        SERVICE,
                        "rating",
                        item,
                        "",
                        &v,
                        Some(&at),
                        &iso_of(now),
                    )
                    .await?;
                    report.ratings_in += 1;
                }
            }
            (None, None) => {
                repo.unlink(profile, SERVICE, "rating", item, "").await?;
            }
        }
    }

    // ── The watchlist: films and shows (rules 1, 3) ──
    let remote_w = if moved(&[["movies", "watchlisted_at"], ["shows", "watchlisted_at"]]) {
        let mut r = pull(c, &media, "/sync/watchlist/movies", "listed_at").await?;
        r.extend(pull(c, &media, "/sync/watchlist/shows", "listed_at").await?);
        Some(r)
    } else {
        None
    };
    let local_w: HashMap<i64, i64> = lists
        .entries(profile, ListRef::Watchlist)
        .await?
        .into_iter()
        .map(|e| {
            (
                e.media_item_id,
                e.added_at.as_deref().and_then(secs_of_any).unwrap_or(now),
            )
        })
        .collect();
    let wlinks: HashMap<i64, Link> = repo
        .links(profile, SERVICE, "watchlist")
        .await?
        .into_iter()
        .map(|l| (l.media_item_id, l))
        .collect();
    let mut remote_wm: HashMap<i64, i64> = HashMap::new();
    match &remote_w {
        Some(rs) => {
            for r in rs {
                match r.item {
                    Some(item) => {
                        placed_keys.insert(r.key.clone());
                        remote_wm.insert(item, r.at);
                    }
                    None => unplaced.push(clone_remote(r)),
                }
            }
        }
        None => {
            for (item, l) in &wlinks {
                remote_wm.insert(
                    *item,
                    l.remote_at.as_deref().and_then(secs_of_any).unwrap_or(0),
                );
            }
        }
    }
    let mut items: Vec<i64> = local_w
        .keys()
        .chain(remote_wm.keys())
        .chain(wlinks.keys())
        .copied()
        .collect();
    items.sort_unstable();
    items.dedup();
    for item in items {
        let (l, r, k) = (
            local_w.get(&item).copied(),
            remote_wm.get(&item).copied(),
            wlinks.get(&item),
        );
        let k_synced = k.and_then(|k| secs_of_any(&k.synced_at)).unwrap_or(synced);
        let k_remote_at = k.and_then(|k| k.remote_at.as_deref().and_then(secs_of_any));
        match (l, r) {
            (Some(_), Some(rat)) => {
                repo.link(
                    profile,
                    SERVICE,
                    "watchlist",
                    item,
                    "",
                    "",
                    Some(&iso_of(rat)),
                    &iso_of(now),
                )
                .await?;
            }
            (Some(lat), None) => {
                if k.is_some() && lat <= k_synced {
                    profiles.remove_from_watchlist(profile, item).await?;
                    repo.unlink(profile, SERVICE, "watchlist", item, "").await?;
                    report.removed_here += 1;
                } else {
                    repo.enqueue(profile, SERVICE, "save", item, &iso_of(lat), None, None)
                        .await?;
                }
            }
            (None, Some(rat)) => {
                if k.is_some() && k_remote_at.is_some_and(|t| rat <= t) {
                    repo.enqueue(profile, SERVICE, "unsave", item, &iso_of(now), None, None)
                        .await?;
                } else {
                    profiles
                        .add_to_watchlist_at(profile, item, &sql_of(rat))
                        .await?;
                    repo.link(
                        profile,
                        SERVICE,
                        "watchlist",
                        item,
                        "",
                        "",
                        Some(&iso_of(rat)),
                        &iso_of(now),
                    )
                    .await?;
                    report.saved_in += 1;
                }
            }
            (None, None) => {
                repo.unlink(profile, SERVICE, "watchlist", item, "").await?;
            }
        }
    }

    // ── The collection: what is on this PC, out only ──
    let here: HashSet<i64> = LibraryRepository::new(db)
        .library_titles(false)
        .await?
        .into_iter()
        .collect();
    let clinks: HashSet<i64> = repo
        .links(profile, SERVICE, "collection")
        .await?
        .into_iter()
        .map(|l| l.media_item_id)
        .collect();
    for item in here.difference(&clinks) {
        repo.enqueue(profile, SERVICE, "collect", *item, &iso_of(now), None, None)
            .await?;
    }
    for item in clinks.difference(&here) {
        repo.enqueue(
            profile,
            SERVICE,
            "uncollect",
            *item,
            &iso_of(now),
            None,
            None,
        )
        .await?;
    }

    // ── What could not be placed waits; what has been placed stops waiting (rule 5) ──
    for u in repo.unplaced(profile, SERVICE).await? {
        if placed_keys.contains(&u.remote_key) {
            repo.drop_unplaced(profile, SERVICE, &u.kind, &u.remote_key)
                .await?;
        }
    }
    for u in &unplaced {
        let payload = json!({ "kind": u.kind, "at": iso_of(u.at), "value": u.value }).to_string();
        repo.put_unplaced(
            profile,
            SERVICE,
            u.kind,
            &u.key,
            &u.title,
            u.year,
            &payload,
            &iso_of(now),
        )
        .await?;
    }
    report.unplaced = repo.unplaced(profile, SERVICE).await?.len();

    // ── The queue: one request a kind of write, a pause between (rules 6, 7) ──
    push(
        db,
        c,
        profile,
        now,
        pause,
        remote_watches.as_deref(),
        &mut report,
    )
    .await?;
    report.queued = repo.queue(profile, SERVICE).await?.len();
    Ok((report, acts.to_string()))
}

fn clone_remote(r: &Remote) -> Remote {
    Remote {
        item: r.item,
        key: r.key.clone(),
        title: r.title.clone(),
        year: r.year,
        kind: r.kind,
        at: r.at,
        value: r.value,
        history_id: r.history_id.clone(),
    }
}

/// Send what waits, kind by kind. A kind Trakt refuses for its account limit waits and the rest go on; a server or
/// network failure stops the run with everything still queued; a 429 is waited out once, inside [`LONGEST_WAIT`].
async fn push(
    db: &Db,
    c: &Client<'_>,
    profile: i64,
    now: i64,
    pause: Duration,
    pulled: Option<&[Remote]>,
    report: &mut Report,
) -> Result<(), TraktError> {
    let repo = SyncRepository::new(db);
    let media = MediaRepository::new(db);
    let queue = repo.queue(profile, SERVICE).await?;
    let ids: Vec<i64> = queue.iter().map(|q| q.media_item_id).collect();
    let imdb = media.external_ids_of(IdSource::Imdb, &ids).await?;
    let mut sent_one = false;
    for op in [
        "add_watch",
        "remove_watch",
        "rate",
        "unrate",
        "save",
        "unsave",
        "collect",
        "uncollect",
    ] {
        let mut group: Vec<_> = queue.iter().filter(|q| q.op == op).collect();
        if group.is_empty() {
            continue;
        }
        // A watch tried before may have reached Trakt then: if the pull shows it, it is linked, not sent again (rule 6).
        if op == "add_watch" {
            if let Some(remote) = pulled {
                let mut left = Vec::new();
                for q in group {
                    let t = secs_of_any(&q.at).unwrap_or(0);
                    match remote.iter().find(|r| {
                        r.item == Some(q.media_item_id) && (r.at - t).abs() <= SAME_SITTING
                    }) {
                        Some(r) if q.attempts > 0 => {
                            let id = r.history_id.clone().unwrap_or_default();
                            repo.link(
                                profile,
                                SERVICE,
                                "watch",
                                q.media_item_id,
                                &q.at,
                                &id,
                                Some(&iso_of(r.at)),
                                &iso_of(now),
                            )
                            .await?;
                            repo.dequeue(q.id).await?;
                        }
                        _ => left.push(q),
                    }
                }
                group = left;
            }
        }
        let mut body: HashMap<&str, Vec<Value>> = HashMap::new();
        let mut history_ids: Vec<Value> = Vec::new();
        let mut sendable = Vec::new();
        for q in &group {
            if op == "remove_watch" {
                match q.remote_id.as_deref().and_then(|id| id.parse::<i64>().ok()) {
                    Some(id) => {
                        history_ids.push(json!(id));
                        sendable.push(*q);
                    }
                    None => {
                        repo.queue_failed(q.id, "no Trakt history id to remove it by")
                            .await?
                    }
                }
                continue;
            }
            let (Some(tt), Some(kind)) = (
                imdb.get(&q.media_item_id),
                media
                    .by_id(q.media_item_id)
                    .await?
                    .and_then(|m| kind_list(m.kind)),
            ) else {
                repo.queue_failed(q.id, "no IMDb id to name it to Trakt")
                    .await?;
                continue;
            };
            let at = secs_of_any(&q.at)
                .map(iso_of)
                .unwrap_or_else(|| iso_of(now));
            let mut one = json!({ "ids": { "imdb": tt } });
            match op {
                "add_watch" => one["watched_at"] = json!(at),
                "rate" => {
                    one["rating"] = json!(q.value.unwrap_or(0));
                    one["rated_at"] = json!(at);
                }
                "collect" => one["collected_at"] = json!(at),
                _ => {}
            }
            body.entry(kind).or_default().push(one);
            sendable.push(*q);
        }
        if sendable.is_empty() {
            continue;
        }
        let (path, payload) = match op {
            "add_watch" => ("/sync/history", json!(body)),
            "remove_watch" => ("/sync/history/remove", json!({ "ids": history_ids })),
            "rate" => ("/sync/ratings", json!(body)),
            "unrate" => ("/sync/ratings/remove", json!(body)),
            "save" => ("/sync/watchlist", json!(body)),
            "unsave" => ("/sync/watchlist/remove", json!(body)),
            "collect" => ("/sync/collection", json!(body)),
            _ => ("/sync/collection/remove", json!(body)),
        };
        if sent_one {
            tokio::time::sleep(pause).await;
        }
        sent_one = true;
        let mut answer = c.post(path, &payload).await;
        if let Err(TraktError::RateLimited(wait)) = &answer {
            let wait = wait.unwrap_or(Duration::from_secs(2));
            if wait <= LONGEST_WAIT {
                tokio::time::sleep(wait).await;
                answer = c.post(path, &payload).await;
            }
        }
        match answer {
            Ok(_) => {
                for q in sendable {
                    repo.dequeue(q.id).await?;
                    let at = secs_of_any(&q.at)
                        .map(iso_of)
                        .unwrap_or_else(|| iso_of(now));
                    match op {
                        "add_watch" => {
                            repo.link(
                                profile,
                                SERVICE,
                                "watch",
                                q.media_item_id,
                                &q.at,
                                "",
                                Some(&at),
                                &iso_of(now),
                            )
                            .await?;
                            report.watches_out += 1;
                        }
                        "remove_watch" => {
                            repo.unlink(profile, SERVICE, "watch", q.media_item_id, &q.at)
                                .await?;
                            report.removed_there += 1;
                        }
                        "rate" => {
                            let v = q.value.unwrap_or(0).to_string();
                            repo.link(
                                profile,
                                SERVICE,
                                "rating",
                                q.media_item_id,
                                "",
                                &v,
                                Some(&at),
                                &iso_of(now),
                            )
                            .await?;
                            report.ratings_out += 1;
                        }
                        "unrate" => {
                            repo.unlink(profile, SERVICE, "rating", q.media_item_id, "")
                                .await?;
                            report.removed_there += 1;
                        }
                        "save" => {
                            repo.link(
                                profile,
                                SERVICE,
                                "watchlist",
                                q.media_item_id,
                                "",
                                "",
                                Some(&at),
                                &iso_of(now),
                            )
                            .await?;
                            report.saved_out += 1;
                        }
                        "unsave" => {
                            repo.unlink(profile, SERVICE, "watchlist", q.media_item_id, "")
                                .await?;
                            report.removed_there += 1;
                        }
                        "collect" => {
                            repo.link(
                                profile,
                                SERVICE,
                                "collection",
                                q.media_item_id,
                                "",
                                "",
                                Some(&at),
                                &iso_of(now),
                            )
                            .await?;
                            report.collected_out += 1;
                        }
                        _ => {
                            repo.unlink(profile, SERVICE, "collection", q.media_item_id, "")
                                .await?;
                        }
                    }
                }
            }
            Err(TraktError::SignedOut) => return Err(TraktError::SignedOut),
            Err(e @ TraktError::AccountLimit) | Err(e @ TraktError::VipOnly) => {
                for q in sendable {
                    repo.queue_failed(q.id, &e.to_string()).await?;
                }
                report.error = Some(e.to_string());
            }
            Err(e) => {
                for q in sendable {
                    repo.queue_failed(q.id, &e.to_string()).await?;
                }
                report.error = Some(e.to_string());
                return Ok(());
            }
        }
    }
    Ok(())
}
