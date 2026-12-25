//! docs/specs/sync.md, section 2: each rule its test, named as the spec names it, against a fake Trakt that keeps state.

mod fake;

use std::time::Duration;

use fake::{FakeTrakt, Watch};
use sinephile_persistence::model::{IdSource, NewMediaItem};
use sinephile_persistence::repositories::{
    CredentialRepository, ListRef, ListRepository, MediaRepository, ProfileRepository,
    SyncRepository,
};
use sinephile_persistence::time::{iso_of, sql_of};
use sinephile_persistence::Db;
use sinephile_sync::auth::{Tokens, CLIENT_ID};
use sinephile_sync::scrobble::{scrobble, Moment};
use sinephile_sync::{sync, SERVICE};

const NOW: i64 = 1_798_192_800; // 2026-12-25T10:00:00Z
const DAY: i64 = 86_400;
const FILMS: [(&str, &str, i64); 5] = [
    ("tt0018455", "Sunrise", 1927),
    ("tt0022458", "Tabu", 1931),
    ("tt0048452", "Ordet", 1955),
    ("tt0100234", "Close-Up", 1990),
    ("tt0024613", "L'Atalante", 1934),
];

struct World {
    db: Db,
    me: i64,
    ids: Vec<i64>,
    trakt: FakeTrakt,
}

async fn world() -> World {
    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let mut ids = Vec::new();
    for (tt, title, year) in FILMS {
        let id = media
            .insert(&NewMediaItem::film(title, year))
            .await
            .unwrap();
        media
            .add_external_id(id, IdSource::Imdb, tt, 1.0)
            .await
            .unwrap();
        ids.push(id);
    }
    let me = ProfileRepository::new(&db).ensure_default().await.unwrap();
    let creds = CredentialRepository::new(&db);
    creds
        .set(me, CLIENT_ID, "the-persons-own-client-id")
        .await
        .unwrap();
    let tokens = Tokens {
        access_token: "a".into(),
        refresh_token: "r".into(),
        expires_at: NOW + 6 * DAY,
    };
    creds
        .set_secret(me, "trakt.tokens", &serde_json::to_string(&tokens).unwrap())
        .await
        .unwrap();
    World {
        db,
        me,
        ids,
        trakt: FakeTrakt::new(NOW, &FILMS),
    }
}

impl World {
    async fn sync_at(&self, now: i64) -> sinephile_sync::Report {
        self.trakt.state.lock().unwrap().now = now;
        sync(&self.db, &self.trakt, self.me, now, Duration::ZERO)
            .await
            .unwrap()
    }
    fn profiles(&self) -> ProfileRepository<'_> {
        ProfileRepository::new(&self.db)
    }
    async fn watches(&self) -> Vec<(i64, String)> {
        let mut v: Vec<_> = self
            .profiles()
            .viewings(self.me)
            .await
            .unwrap()
            .into_iter()
            .filter(|v| v.completed)
            .map(|v| (v.media_item_id, v.started_at))
            .collect();
        v.sort();
        v
    }
    async fn rating(&self, i: usize) -> Option<i64> {
        self.profiles().rating(self.me, self.ids[i]).await.unwrap()
    }
    async fn saved(&self) -> Vec<i64> {
        let mut v = self.profiles().watchlist(self.me).await.unwrap();
        v.sort();
        v
    }
    fn tt(&self, i: usize) -> String {
        FILMS[i].0.to_string()
    }
}

#[tokio::test]
async fn the_first_sync_adds_both_ways_and_removes_nothing() {
    let w = world().await;
    let p = w.profiles();
    p.record_watch_at(w.me, w.ids[0], 5_000, true, &sql_of(NOW - 10 * DAY))
        .await
        .unwrap();
    p.rate_at(
        w.me,
        w.ids[0],
        8,
        &iso_of(NOW - 9 * DAY),
        &iso_of(NOW - 9 * DAY),
    )
    .await
    .unwrap();
    p.add_to_watchlist_at(w.me, w.ids[1], &sql_of(NOW - 8 * DAY))
        .await
        .unwrap();
    // Given up part-way: not a watch, so it never reaches Trakt.
    p.record_viewing(w.me, w.ids[4], 600, false, 600)
        .await
        .unwrap();
    {
        let mut s = w.trakt.state.lock().unwrap();
        s.history.push(Watch {
            id: 7,
            kind: "movie",
            imdb: w.tt(2),
            at: NOW - 20 * DAY,
        });
        s.ratings.insert(w.tt(2), (6, NOW - 19 * DAY));
        s.watchlist.insert(w.tt(3), ("movie", NOW - 18 * DAY));
    }
    let r = w.sync_at(NOW).await;
    assert_eq!((r.watches_in, r.ratings_in, r.saved_in), (1, 1, 1), "{r:?}");
    assert_eq!(
        (r.watches_out, r.ratings_out, r.saved_out),
        (1, 1, 1),
        "{r:?}"
    );
    assert_eq!(
        (r.removed_here, r.removed_there, r.queued),
        (0, 0, 0),
        "{r:?}"
    );
    // Here: both sides' watches, ratings and watchlists.
    assert_eq!(
        w.watches().await,
        vec![
            (w.ids[0], sql_of(NOW - 10 * DAY)),
            (w.ids[2], sql_of(NOW - 20 * DAY))
        ]
    );
    assert_eq!((w.rating(0).await, w.rating(2).await), (Some(8), Some(6)));
    assert_eq!(w.saved().await, vec![w.ids[1], w.ids[3]]);
    // On Trakt: the same.
    let s = w.trakt.state.lock().unwrap();
    let mut tts: Vec<&str> = s.history.iter().map(|h| h.imdb.as_str()).collect();
    tts.sort();
    assert_eq!(tts, vec![FILMS[0].0, FILMS[2].0]);
    assert_eq!((s.ratings[FILMS[0].0].0, s.ratings[FILMS[2].0].0), (8, 6));
    assert!(s.watchlist.contains_key(FILMS[1].0) && s.watchlist.contains_key(FILMS[3].0));
}

#[tokio::test]
async fn a_watch_seen_twice_is_one_watch_and_two_sittings_are_two() {
    let w = world().await;
    let t = NOW - 10 * DAY;
    w.profiles()
        .record_watch_at(w.me, w.ids[0], 5_000, true, &sql_of(t))
        .await
        .unwrap();
    {
        let mut s = w.trakt.state.lock().unwrap();
        // The same sitting five minutes off (a scrobble and a mark by hand), and another sitting two days later.
        s.history.push(Watch {
            id: 7,
            kind: "movie",
            imdb: w.tt(0),
            at: t + 300,
        });
        s.history.push(Watch {
            id: 8,
            kind: "movie",
            imdb: w.tt(0),
            at: t + 2 * DAY,
        });
    }
    let r = w.sync_at(NOW).await;
    assert_eq!((r.watches_in, r.watches_out), (1, 0), "{r:?}");
    assert_eq!(
        w.watches().await,
        vec![(w.ids[0], sql_of(t)), (w.ids[0], sql_of(t + 2 * DAY))]
    );
    assert_eq!(
        w.trakt.state.lock().unwrap().history.len(),
        2,
        "nothing sent back"
    );
}

#[tokio::test]
async fn a_removal_loses_to_a_newer_change_on_the_other_side() {
    let w = world().await;
    let p = w.profiles();
    p.rate_at(
        w.me,
        w.ids[0],
        8,
        &iso_of(NOW - 9 * DAY),
        &iso_of(NOW - 9 * DAY),
    )
    .await
    .unwrap();
    p.rate_at(
        w.me,
        w.ids[1],
        7,
        &iso_of(NOW - 9 * DAY),
        &iso_of(NOW - 9 * DAY),
    )
    .await
    .unwrap();
    p.add_to_watchlist_at(w.me, w.ids[2], &sql_of(NOW - 9 * DAY))
        .await
        .unwrap();
    w.sync_at(NOW - 5 * DAY).await;

    // Removed here; changed on Trakt after: the change is newer, so it stays.
    p.rate(w.me, w.ids[0], None).await.unwrap();
    w.trakt
        .state
        .lock()
        .unwrap()
        .ratings
        .insert(w.tt(0), (9, NOW - 2 * DAY));
    w.trakt.state.lock().unwrap().rated_at = NOW - 2 * DAY;
    // Removed here; unchanged on Trakt: the removal travels.
    p.rate(w.me, w.ids[1], None).await.unwrap();
    // Removed on Trakt; unchanged here: the removal travels here.
    w.trakt.state.lock().unwrap().watchlist.remove(&w.tt(2));
    w.trakt.state.lock().unwrap().listed_at = NOW - DAY;

    let r = w.sync_at(NOW).await;
    assert_eq!(w.rating(0).await, Some(9), "{r:?}");
    assert_eq!(w.rating(1).await, None);
    assert!(
        !w.trakt
            .state
            .lock()
            .unwrap()
            .ratings
            .contains_key(FILMS[1].0),
        "the removal reached Trakt"
    );
    assert!(w
        .trakt
        .state
        .lock()
        .unwrap()
        .ratings
        .contains_key(FILMS[0].0));
    assert!(w.saved().await.is_empty(), "removed on Trakt, removed here");
    assert_eq!((r.removed_here, r.removed_there), (1, 1), "{r:?}");
}

#[tokio::test]
async fn both_sides_rated_the_newer_wins_and_the_older_is_offered() {
    let w = world().await;
    let p = w.profiles();
    p.rate_at(
        w.me,
        w.ids[0],
        8,
        &iso_of(NOW - 9 * DAY),
        &iso_of(NOW - 9 * DAY),
    )
    .await
    .unwrap();
    p.rate_at(
        w.me,
        w.ids[1],
        8,
        &iso_of(NOW - 9 * DAY),
        &iso_of(NOW - 9 * DAY),
    )
    .await
    .unwrap();
    w.sync_at(NOW - 5 * DAY).await;
    // Film 0: here at day -3, Trakt at day -2 (Trakt is newer). Film 1: here at day -1, Trakt at day -2 (here is newer).
    p.rate_at(
        w.me,
        w.ids[0],
        6,
        &iso_of(NOW - 3 * DAY),
        &iso_of(NOW - 3 * DAY),
    )
    .await
    .unwrap();
    p.rate_at(w.me, w.ids[1], 4, &iso_of(NOW - DAY), &iso_of(NOW - DAY))
        .await
        .unwrap();
    {
        let mut s = w.trakt.state.lock().unwrap();
        s.ratings.insert(w.tt(0), (9, NOW - 2 * DAY));
        s.ratings.insert(w.tt(1), (10, NOW - 2 * DAY));
        s.rated_at = NOW - 2 * DAY;
    }
    let r = w.sync_at(NOW).await;
    assert_eq!(r.conflicts, 2, "{r:?}");
    assert_eq!(w.rating(0).await, Some(9), "Trakt's, the newer");
    assert_eq!(w.rating(1).await, Some(4), "this PC's, the newer");
    assert_eq!(
        w.trakt.state.lock().unwrap().ratings[FILMS[1].0].0,
        4,
        "sent to Trakt"
    );
    // The value not kept is kept, with where it came from: nothing is lost silently.
    let conflicts = SyncRepository::new(&w.db)
        .conflicts(w.me, SERVICE)
        .await
        .unwrap();
    let of = |item: i64| {
        conflicts
            .iter()
            .find(|c| c.media_item_id == item)
            .unwrap()
            .clone()
    };
    assert_eq!(
        (
            of(w.ids[0]).other.as_str(),
            of(w.ids[0]).other_side.as_str()
        ),
        ("6", "here")
    );
    assert_eq!(
        (
            of(w.ids[1]).other.as_str(),
            of(w.ids[1]).other_side.as_str()
        ),
        ("10", "service")
    );
}

#[tokio::test]
async fn an_unmatched_item_waits_and_is_matched_after_a_refresh() {
    let w = world().await;
    w.trakt.state.lock().unwrap().history.push(Watch {
        id: 7,
        kind: "movie",
        imdb: "tt0071315".into(),
        at: NOW - 3 * DAY,
    });
    let r = w.sync_at(NOW - DAY).await;
    assert_eq!((r.unplaced, r.watches_in), (1, 0), "{r:?}");
    let waiting = SyncRepository::new(&w.db)
        .unplaced(w.me, SERVICE)
        .await
        .unwrap();
    assert_eq!(waiting[0].remote_key, "imdb:tt0071315");
    // The catalogue refresh brings the title in; the next sync places it, though Trakt did not change.
    let media = MediaRepository::new(&w.db);
    let chinatown = media
        .insert(&NewMediaItem::film("Chinatown", 1974))
        .await
        .unwrap();
    media
        .add_external_id(chinatown, IdSource::Imdb, "tt0071315", 1.0)
        .await
        .unwrap();
    let r = w.sync_at(NOW).await;
    assert_eq!((r.unplaced, r.watches_in), (0, 1), "{r:?}");
    assert!(w.watches().await.iter().any(|(id, _)| *id == chinatown));
}

#[tokio::test]
async fn a_sync_run_twice_changes_nothing() {
    let w = world().await;
    let p = w.profiles();
    p.record_watch_at(w.me, w.ids[0], 5_000, true, &sql_of(NOW - 10 * DAY))
        .await
        .unwrap();
    p.rate_at(
        w.me,
        w.ids[0],
        8,
        &iso_of(NOW - 9 * DAY),
        &iso_of(NOW - 9 * DAY),
    )
    .await
    .unwrap();
    p.add_to_watchlist_at(w.me, w.ids[1], &sql_of(NOW - 8 * DAY))
        .await
        .unwrap();
    w.trakt.state.lock().unwrap().history.push(Watch {
        id: 7,
        kind: "movie",
        imdb: w.tt(2),
        at: NOW - 20 * DAY,
    });
    w.sync_at(NOW - DAY).await;
    let posts = w.trakt.posts().len();
    let (watches, history) = (
        w.watches().await,
        w.trakt.state.lock().unwrap().history.clone(),
    );
    let r = w.sync_at(NOW).await;
    assert_eq!(w.trakt.posts().len(), posts, "no write sent again");
    assert_eq!(w.watches().await, watches);
    assert_eq!(w.trakt.state.lock().unwrap().history, history);
    assert_eq!(
        (
            r.watches_in,
            r.watches_out,
            r.ratings_in,
            r.ratings_out,
            r.saved_in,
            r.saved_out,
            r.queued
        ),
        (0, 0, 0, 0, 0, 0, 0),
        "{r:?}"
    );
}

#[tokio::test]
async fn a_failed_push_stays_queued_and_goes_later() {
    let w = world().await;
    w.profiles()
        .rate_at(
            w.me,
            w.ids[0],
            8,
            &iso_of(NOW - 9 * DAY),
            &iso_of(NOW - 9 * DAY),
        )
        .await
        .unwrap();
    w.trakt.state.lock().unwrap().fail_writes = Some(503);
    let r = w.sync_at(NOW - DAY).await;
    assert!(
        r.error.as_deref().is_some_and(|e| e.contains("503")),
        "{r:?}"
    );
    let queue = SyncRepository::new(&w.db)
        .queue(w.me, SERVICE)
        .await
        .unwrap();
    assert_eq!((queue.len(), queue[0].attempts), (1, 1));
    assert!(w.trakt.state.lock().unwrap().ratings.is_empty());
    // Trakt's account limit: it waits too, saying why.
    w.trakt.state.lock().unwrap().fail_writes = Some(420);
    let r = w.sync_at(NOW - DAY / 2).await;
    assert!(
        r.error
            .as_deref()
            .is_some_and(|e| e.contains("account limit")),
        "{r:?}"
    );
    // Trakt back: it goes, and leaves the queue.
    w.trakt.state.lock().unwrap().fail_writes = None;
    let r = w.sync_at(NOW).await;
    assert_eq!((r.ratings_out, r.queued, r.error), (1, 0, None));
    assert_eq!(w.trakt.state.lock().unwrap().ratings[FILMS[0].0].0, 8);
}

#[tokio::test]
async fn the_app_answers_while_trakt_hangs() {
    let w = world().await;
    let World { db, me, ids, trakt } = w;
    trakt.state.lock().unwrap().hang = true;
    let trakt = std::sync::Arc::new(trakt);
    let (db2, t2) = (db.clone(), trakt.clone());
    let hung = tokio::spawn(async move { sync(&db2, t2.as_ref(), me, NOW, Duration::ZERO).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    // The app goes on: it rates, saves and reads while the sync waits on Trakt.
    let p = ProfileRepository::new(&db);
    tokio::time::timeout(Duration::from_secs(2), async {
        p.rate(me, ids[0], Some(7)).await.unwrap();
        p.add_to_watchlist(me, ids[1], None).await.unwrap();
        ListRepository::new(&db)
            .entries(me, ListRef::Watchlist)
            .await
            .unwrap();
    })
    .await
    .expect("the database is free while Trakt hangs");
    assert!(!hung.is_finished());
    hung.abort();
    // And every request says how long it may take, so a real hang ends (the transport enforces it).
    let asked = trakt.requests.lock().unwrap().clone();
    assert!(
        !asked.is_empty() && asked.iter().all(|r| r.3 == Some(20)),
        "{asked:?}"
    );
}

#[tokio::test]
async fn a_stop_past_the_threshold_is_a_watch_and_one_before_it_is_a_place() {
    // E1: Trakt counts a stop at 80% or more as watched; the app counts its own (the credits, or 90%).
    let w = world().await;
    let p = w.profiles();
    let started = sql_of(NOW - 2 * 3_600);
    // 95%: both count it. The app's watch is linked to Trakt's, so the next sync sends nothing.
    p.record_watch_at(w.me, w.ids[0], 6_000, true, &started)
        .await
        .unwrap();
    let a = scrobble(
        &w.db,
        &w.trakt,
        w.me,
        w.ids[0],
        95.0,
        Moment::Stop,
        Some(&started),
        NOW,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        (a.action.as_str(), a.disagreement.as_deref()),
        ("scrobble", None)
    );
    // 85%: Trakt counts it, the app does not; it is said, and it does not become a watch here.
    let b = scrobble(
        &w.db,
        &w.trakt,
        w.me,
        w.ids[1],
        85.0,
        Moment::Stop,
        None,
        NOW,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(b.action, "scrobble");
    assert!(b.disagreement.as_deref().is_some_and(|d| d.contains("85%")));
    // 50%: Trakt keeps the place; nothing is watched.
    let c = scrobble(
        &w.db,
        &w.trakt,
        w.me,
        w.ids[2],
        50.0,
        Moment::Stop,
        None,
        NOW,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!((c.action.as_str(), c.disagreement), ("pause", None));
    assert_eq!(w.trakt.state.lock().unwrap().history.len(), 2);

    let posts = w.trakt.posts().len();
    let r = w.sync_at(NOW + 60).await;
    assert_eq!((r.watches_in, r.watches_out), (0, 0), "{r:?}");
    assert_eq!(
        w.trakt.posts().len(),
        posts,
        "the scrobbled watch is not sent again"
    );
    assert_eq!(
        w.watches().await,
        vec![(w.ids[0], started)],
        "the 85% one stays Trakt's alone"
    );
}
