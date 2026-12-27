//! What is read, kept the same here and on AniList (docs/specs/sync.md, section 6), against an AniList made for this
//! that keeps a list, answers as the real one does, and can be made to fail.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};

use sinephile_metadata_api::{Request, Response, ResponseFuture, Transport};
use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::{
    CredentialRepository, NewWork, Numbers, Place, ProfileRepository, SyncRepository, WatchScope,
    WorkRepository,
};
use sinephile_persistence::time::iso_of;
use sinephile_persistence::Db;
use sinephile_sync::anilist::{self, sync, ListError, Report, SERVICE, TOKEN};

const NOW: i64 = 1_798_372_800; // 2026-12-27T12:00:00Z
const DAY: i64 = 86_400;
const GOOD: &str = "aa.bb.cc";

#[derive(Debug, Clone, PartialEq)]
struct Line {
    id: i64,
    status: String,
    chapter: i64,
    volume: i64,
    score: i64,
    at: i64,
}

#[derive(Default)]
struct State {
    lines: BTreeMap<i64, Line>,
    works: BTreeMap<i64, Value>,
    /// Questions asked: the first name in each.
    asked: Vec<String>,
    /// The next question is answered with this status, and `Retry-After` when it says.
    fail: Option<(u16, Option<u64>)>,
    /// Every write is.
    fail_writes: Option<u16>,
    now: i64,
}

struct FakeAniList(Mutex<State>);

impl FakeAniList {
    fn new() -> Self {
        let state = State {
            now: NOW,
            ..State::default()
        };
        Self(Mutex::new(state))
    }

    fn work(&self, id: i64, title: &str, more: Value) {
        let mut work = json!({
            "id": id, "format": "MANGA", "countryOfOrigin": "JP", "isAdult": false, "status": "RELEASING",
            "chapters": null, "volumes": null, "genres": ["Drama", "Sci-Fi"], "description": "A ferry.<br>At night.",
            "startDate": { "year": 1994 }, "title": { "romaji": title, "english": null, "native": null },
            "synonyms": [], "staff": { "edges": [
                { "role": "Story & Art", "node": { "name": { "full": "Mio Tanaka" } } },
                { "role": "Translator (French)", "node": { "name": { "full": "Jean Dupont" } } } ] }
        });
        for (key, value) in more.as_object().unwrap() {
            work[key] = value.clone();
        }
        self.0.lock().unwrap().works.insert(id, work);
    }

    fn put(&self, work: i64, status: &str, chapter: i64, volume: i64, score: i64, at: i64) {
        let line = Line {
            id: work + 9_000,
            status: status.into(),
            chapter,
            volume,
            score,
            at,
        };
        self.0.lock().unwrap().lines.insert(work, line);
    }

    fn line(&self, work: i64) -> Option<(String, i64, i64, i64)> {
        let state = self.0.lock().unwrap();
        let l = state.lines.get(&work)?;
        Some((l.status.clone(), l.chapter, l.volume, l.score))
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().asked)
    }

    fn answer(&self, r: &Request) -> Response {
        let mut s = self.0.lock().unwrap();
        let body: Value = serde_json::from_str(r.body.as_deref().unwrap()).unwrap();
        let (query, said) = (body["query"].as_str().unwrap(), &body["variables"]);
        let which = [
            "Viewer",
            "MediaListCollection",
            "SaveMediaListEntry",
            "DeleteMediaListEntry",
            "search",
            "id_in",
        ];
        let which = *which
            .iter()
            .find(|w| query.contains(**w))
            .expect("a question it knows");
        s.asked.push(which.into());
        let error = |status: u16, said: &str| {
            let body = json!({ "data": null, "errors": [{ "message": said, "status": status }] });
            Response::new(status, body.to_string())
        };
        let signed = r
            .headers
            .iter()
            .any(|(n, v)| n == "authorization" && v == &format!("Bearer {GOOD}"));
        if !signed {
            return error(400, "Invalid token");
        }
        if let Some((status, wait)) = s.fail.take() {
            let answer = error(status, "Too Many Requests.");
            return match wait {
                Some(wait) => answer.with_header("retry-after", &wait.to_string()),
                None => answer,
            };
        }
        let writes = matches!(which, "SaveMediaListEntry" | "DeleteMediaListEntry");
        if let Some(status) = s.fail_writes.filter(|_| writes) {
            return error(status, "It would not.");
        }
        let line = |l: &Line| {
            json!({ "id": l.id, "status": l.status, "progress": l.chapter, "progressVolumes": l.volume,
                    "score": l.score, "updatedAt": l.at })
        };
        let data = match which {
            "Viewer" => json!({ "Viewer": { "id": 7, "name": "reader" } }),
            "MediaListCollection" => {
                let entries: Vec<Value> = s
                    .lines
                    .iter()
                    .map(|(work, l)| {
                        let mut line = line(l);
                        let whole = &s.works[work];
                        // Only what was asked for.
                        let of = [
                            "id",
                            "format",
                            "countryOfOrigin",
                            "isAdult",
                            "status",
                            "chapters",
                            "volumes",
                        ];
                        for key in of {
                            line["media"][key] = whole[key].clone();
                        }
                        line
                    })
                    .collect();
                // Half a list at a time, and every line on a second list of somebody's own.
                let chunk = said["chunk"].as_u64().unwrap() as usize;
                let some: Vec<&Value> = entries.iter().skip((chunk - 1) * 3).take(3).collect();
                json!({ "MediaListCollection": { "hasNextChunk": entries.len() > chunk * 3,
                    "lists": [{ "entries": some }, { "entries": some }] } })
            }
            "search" => {
                let name = said["name"].as_str().unwrap().to_lowercase();
                let found: Vec<&Value> = s
                    .works
                    .values()
                    .filter(|w| {
                        w["title"]["romaji"]
                            .as_str()
                            .unwrap()
                            .to_lowercase()
                            .contains(&name)
                    })
                    .collect();
                json!({ "Page": { "media": found } })
            }
            "id_in" => {
                let ids: Vec<i64> = serde_json::from_value(said["ids"].clone()).unwrap();
                assert!(ids.len() <= 50, "no more than it gives");
                let found: Vec<&Value> = ids.iter().filter_map(|id| s.works.get(id)).collect();
                json!({ "Page": { "media": found } })
            }
            "DeleteMediaListEntry" => {
                let id = said["id"].as_i64().unwrap();
                s.lines.retain(|_, l| l.id != id);
                json!({ "DeleteMediaListEntry": { "deleted": true } })
            }
            _ => {
                let work = said["mediaId"].as_i64().unwrap();
                let now = s.now;
                let l = s.lines.entry(work).or_insert(Line {
                    id: work + 9_000,
                    status: "CURRENT".into(),
                    chapter: 0,
                    volume: 0,
                    score: 0,
                    at: now,
                });
                // A name it is not given a value for would be an error there.
                for name in ["status", "progress", "progressVolumes", "scoreRaw"] {
                    assert_eq!(
                        query.contains(&format!("{name}: ${name}")),
                        said.get(name).is_some()
                    );
                }
                l.at = now;
                if let Some(status) = said["status"].as_str() {
                    l.status = status.into();
                }
                l.chapter = said["progress"].as_i64().unwrap_or(l.chapter);
                l.volume = said["progressVolumes"].as_i64().unwrap_or(l.volume);
                l.score = said["scoreRaw"].as_i64().unwrap_or(l.score);
                json!({ "SaveMediaListEntry": line(l) })
            }
        };
        Response::new(200, json!({ "data": data }).to_string())
    }
}

impl Transport for FakeAniList {
    fn send<'a>(&'a self, r: Request) -> ResponseFuture<'a> {
        assert!(r.url.ends_with("graphql.anilist.co") && r.timeout.is_some());
        let answer = self.answer(&r);
        Box::pin(async move { Ok(answer) })
    }
}

struct World {
    db: Db,
    me: i64,
    there: FakeAniList,
}

impl World {
    async fn new() -> Self {
        let db = Db::in_memory().await.unwrap();
        let me = ProfileRepository::new(&db).ensure_default().await.unwrap();
        CredentialRepository::new(&db)
            .set_secret(me, TOKEN, GOOD)
            .await
            .unwrap();
        Self {
            db,
            me,
            there: FakeAniList::new(),
        }
    }

    fn works(&self) -> WorkRepository<'_> {
        WorkRepository::new(&self.db)
    }

    fn profiles(&self) -> ProfileRepository<'_> {
        ProfileRepository::new(&self.db)
    }

    async fn work(&self, title: &str, anilist: Option<i64>) -> i64 {
        let work = NewWork {
            anilist,
            year: Some(1994),
            article: Some(format!("{title} (manga)")),
            ..NewWork::named(Form::Manga, title)
        };
        self.works().add(&[work]).await.unwrap()[0]
    }

    async fn volumes(&self, work: i64, n: i64) -> Vec<i64> {
        let mut out = Vec::new();
        for v in 1..=n {
            let numbers = Numbers {
                volume: Some(v as f64),
                chapter: None,
            };
            out.push(
                self.works()
                    .part(work, numbers, &format!("Volume {v}"))
                    .await
                    .unwrap(),
            );
        }
        out
    }

    async fn chapters(&self, work: i64, n: i64) -> Vec<i64> {
        let mut out = Vec::new();
        for c in 1..=n {
            let numbers = Numbers {
                volume: None,
                chapter: Some(c as f64),
            };
            out.push(
                self.works()
                    .part(work, numbers, &format!("Chapter {c}"))
                    .await
                    .unwrap(),
            );
        }
        out
    }

    async fn read(&self, part: i64) {
        self.profiles()
            .set_watched(self.me, WatchScope::Title(part), true)
            .await
            .unwrap();
    }

    async fn sync_at(&self, now: i64) -> Result<Report, ListError> {
        self.there.0.lock().unwrap().now = now;
        sync(&self.db, &self.there, self.me, now, Duration::ZERO).await
    }

    async fn sync(&self) -> Report {
        self.sync_at(NOW).await.unwrap()
    }

    /// The parts of a work that are read, by name.
    async fn finished(&self, work: i64) -> Vec<String> {
        let parts = self.works().parts(self.me, work).await.unwrap();
        parts
            .into_iter()
            .filter(|p| p.finished)
            .map(|p| p.name)
            .collect()
    }
}

fn line(status: &str, chapter: i64, volume: i64, score: i64) -> Option<(String, i64, i64, i64)> {
    Some((status.into(), chapter, volume, score))
}

#[tokio::test]
async fn the_first_sync_adds_both_ways_and_the_second_changes_nothing() {
    let w = World::new().await;
    for (id, name) in [
        (1, "Harbour Lights"),
        (2, "Night Ferry"),
        (3, "The Lamp"),
        (4, "Low Tide"),
    ] {
        w.there.work(id, name, json!({}));
    }
    // Read here; read there; waiting here; waiting there, and not in the catalogue.
    let harbour = w.work("Harbour Lights", Some(1)).await;
    let parts = w.chapters(harbour, 5).await;
    w.read(parts[0]).await;
    w.read(parts[1]).await;
    w.profiles().rate(w.me, harbour, Some(9)).await.unwrap();
    let ferry = w.work("Night Ferry", Some(2)).await;
    w.chapters(ferry, 5).await;
    w.there.put(2, "CURRENT", 4, 0, 70, NOW - DAY);
    let lamp = w.work("The Lamp", Some(3)).await;
    w.profiles()
        .add_to_watchlist(w.me, lamp, None)
        .await
        .unwrap();
    w.there.put(4, "PLANNING", 0, 0, 0, NOW - 2 * DAY);

    let report = w.sync().await;
    let moved = Report {
        read_in: 1,
        read_out: 1,
        ratings_in: 1,
        ratings_out: 1,
        saved_in: 1,
        saved_out: 1,
        added: 1,
        ..Report::default()
    };
    assert_eq!(report, moved);
    assert_eq!(w.there.line(1), line("CURRENT", 2, 0, 90));
    assert_eq!(w.there.line(3), line("PLANNING", 0, 0, 0));
    assert_eq!(
        w.finished(ferry).await,
        ["Chapter 1", "Chapter 2", "Chapter 3", "Chapter 4"]
    );
    assert_eq!(
        w.profiles().rating_of(w.me, ferry).await.unwrap(),
        Some(7.0)
    );
    // Read when it was read there, and gone on from there.
    let read = w.works().read_through(w.me).await.unwrap();
    assert!(read
        .iter()
        .any(|(work, _, at)| *work == ferry && at.starts_with("2026-12-26")));
    let last = w.works().last_read(w.me, 9).await.unwrap();
    let at = w.works().parts(w.me, ferry).await.unwrap()[3].id;
    assert_eq!(last.iter().map(|l| l.part).collect::<Vec<_>>(), [at]);
    // The one the catalogue did not have is in it as AniList tells of it.
    let to_read = w.profiles().to_read(w.me).await.unwrap();
    let new = *to_read.iter().find(|id| **id != lamp).unwrap();
    let tide = w.works().work(new).await.unwrap().unwrap();
    assert_eq!(
        (tide.title.as_str(), tide.year, tide.anilist),
        ("Low Tide", Some(1994), Some(4))
    );
    assert_eq!(tide.synopsis.as_deref(), Some("A ferry. At night."));
    assert_eq!(tide.genres, ["Drama", "Sci-Fi"]);
    let makers: Vec<&str> = tide.makers.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(makers, ["Mio Tanaka"]);
    assert_eq!(tide.status.as_deref(), Some("continuing"));

    w.there.asked();
    assert_eq!(w.sync().await, Report::default());
    // And asked for nothing but the list: two answers' worth.
    assert_eq!(
        w.there.asked(),
        ["Viewer", "MediaListCollection", "MediaListCollection"]
    );
    let state = SyncRepository::new(&w.db)
        .state(w.me, SERVICE)
        .await
        .unwrap();
    assert_eq!(state.synced_at, Some(iso_of(NOW)));
}

#[tokio::test]
async fn the_furthest_place_wins_on_either_side_and_what_ends_is_finished() {
    let w = World::new().await;
    w.there.work(
        1,
        "Harbour Lights",
        json!({ "status": "FINISHED", "chapters": 30, "volumes": 3 }),
    );
    let work = w.work("Harbour Lights", Some(1)).await;
    let volumes = w.volumes(work, 3).await;
    w.read(volumes[0]).await;
    w.there.put(1, "PAUSED", 0, 2, 0, NOW - DAY);
    w.sync().await;
    // Further there: read here, and nothing said.
    assert_eq!(w.finished(work).await, ["Volume 1", "Volume 2"]);
    assert_eq!(w.there.line(1), line("PAUSED", 0, 2, 0));
    // The last volume: all of it, in chapters too.
    w.read(volumes[2]).await;
    let report = w.sync_at(NOW + 60).await.unwrap();
    assert_eq!((report.read_out, report.read_in), (1, 0));
    assert_eq!(w.there.line(1), line("COMPLETED", 30, 3, 0));
    let told = w.works().work(work).await.unwrap().unwrap();
    assert_eq!(
        (told.chapters, told.status.as_deref()),
        (Some(30), Some("ended"))
    );

    // Marked unread here by hand: that stays, and nothing is taken back there.
    w.profiles()
        .set_watched(w.me, WatchScope::Title(volumes[1]), false)
        .await
        .unwrap();
    assert_eq!(w.sync_at(NOW + 120).await.unwrap(), Report::default());
    assert_eq!(w.finished(work).await, ["Volume 1", "Volume 3"]);
    assert_eq!(w.there.line(1), line("COMPLETED", 30, 3, 0));
}

#[tokio::test]
async fn somebody_far_into_a_thing_they_do_not_have_here_is_known_to_be_there() {
    let w = World::new().await;
    w.there.work(1, "Harbour Lights", json!({}));
    w.there.work(2, "Night Ferry", json!({}));
    w.there.work(3, "The Lamp", json!({ "status": "FINISHED" }));
    w.there.work(4, "Low Tide", json!({}));
    let mut ids = Vec::new();
    for (n, name) in [
        (1, "Harbour Lights"),
        (2, "Night Ferry"),
        (3, "The Lamp"),
        (4, "Low Tide"),
    ] {
        ids.push(w.work(name, Some(n)).await);
    }
    w.there.put(1, "CURRENT", 162, 0, 0, NOW - DAY);
    // Tried, and given up: neither says somebody reads it.
    w.there.put(2, "CURRENT", 2, 0, 0, NOW - DAY);
    w.there.put(4, "DROPPED", 40, 0, 20, NOW - DAY);
    // Finished, and how long it is nobody said.
    w.there.put(3, "COMPLETED", 0, 0, 0, NOW - DAY);
    w.sync().await;
    assert_eq!(w.finished(ids[0]).await, ["Chapter 162"]);
    assert_eq!(w.finished(ids[1]).await, [""; 0]);
    assert_eq!(w.finished(ids[2]).await, ["The Lamp"]);
    assert_eq!(w.finished(ids[3]).await, [""; 0]);
    assert_eq!(
        w.profiles().rating_of(w.me, ids[3]).await.unwrap(),
        Some(2.0)
    );
    assert_eq!(w.sync().await, Report::default());

    // Chapters that come later: those before are read, and the next is what to open.
    w.chapters(ids[0], 3).await;
    w.sync_at(NOW + 60).await.unwrap();
    assert_eq!(w.finished(ids[0]).await.len(), 4);
}

#[tokio::test]
async fn a_place_kept_here_since_stands() {
    let w = World::new().await;
    w.there.work(1, "Harbour Lights", json!({}));
    let work = w.work("Harbour Lights", Some(1)).await;
    let parts = w.chapters(work, 5).await;
    let at = |part, at| sinephile_persistence::repositories::profiles::PlaybackPosition {
        media_item_id: part,
        position_seconds: at,
        duration_seconds: Some(20),
        audio_language: None,
        subtitle_language: None,
    };
    // In the middle of the third again, now; and it was read there long ago.
    w.profiles()
        .save_position(w.me, &at(parts[2], 7))
        .await
        .unwrap();
    w.there.put(1, "CURRENT", 4, 0, 0, 1_600_000_000);
    w.sync().await;
    let now = w.works().parts(w.me, work).await.unwrap();
    let place = now[2].place.clone().map(|p: Place| (p.at, p.of));
    assert_eq!((place, now[2].finished), (Some((7, 20)), true));
    assert_eq!(now[3].place.clone().map(|p| (p.at, p.of)), Some((1, 1)));
}

#[tokio::test]
async fn both_rated_it_the_newer_stands_and_the_other_is_offered() {
    let w = World::new().await;
    w.there.work(1, "Harbour Lights", json!({}));
    let work = w.work("Harbour Lights", Some(1)).await;
    w.profiles()
        .rate_at(w.me, work, 6, &iso_of(NOW - 2 * DAY), &iso_of(NOW))
        .await
        .unwrap();
    w.there.put(1, "CURRENT", 0, 0, 85, NOW - DAY);
    let report = w.sync().await;
    assert_eq!(
        (report.conflicts, report.ratings_in, report.ratings_out),
        (1, 1, 0)
    );
    assert_eq!(w.profiles().rating_of(w.me, work).await.unwrap(), Some(9.0));
    // A score between half stars is the person's own, and is not rounded there.
    assert_eq!(w.there.line(1), line("CURRENT", 0, 0, 85));
    let c = &SyncRepository::new(&w.db)
        .conflicts(w.me, SERVICE)
        .await
        .unwrap()[0];
    assert_eq!(
        (c.kept.as_str(), c.other.as_str(), c.other_side.as_str()),
        ("9", "6", "here")
    );
    assert_eq!(w.sync().await, Report::default());
    // Taken away here since: taken away there.
    w.profiles().rate(w.me, work, None).await.unwrap();
    assert_eq!(w.sync().await.ratings_out, 1);
    assert_eq!(w.there.line(1), line("CURRENT", 0, 0, 0));
    assert_eq!(w.sync().await, Report::default());
}

#[tokio::test]
async fn what_is_taken_off_one_list_leaves_the_other() {
    let w = World::new().await;
    for (id, name) in [(1, "Harbour Lights"), (2, "Night Ferry"), (3, "The Lamp")] {
        w.there.work(id, name, json!({}));
        w.there.put(id, "PLANNING", 0, 0, 0, NOW - DAY);
    }
    let first = w.sync().await;
    assert_eq!((first.added, first.saved_in), (3, 3));
    let saved = w.profiles().to_read(w.me).await.unwrap();
    let id = |n: i64| {
        let (works, saved) = (w.works(), saved.clone());
        async move {
            let all = works.works(&saved).await.unwrap();
            all.iter().find(|x| x.anilist == Some(n)).unwrap().id
        }
    };
    let (harbour, ferry) = (id(1).await, id(2).await);
    w.profiles()
        .remove_from_watchlist(w.me, harbour)
        .await
        .unwrap();
    w.there.0.lock().unwrap().lines.remove(&2);
    w.sync_at(NOW + 60).await.unwrap();
    assert_eq!((w.there.line(1), w.there.line(2)), (None, None));
    let saved = w.profiles().to_read(w.me).await.unwrap();
    assert!(saved.len() == 1 && !saved.contains(&harbour) && !saved.contains(&ferry));
    assert_eq!(w.sync_at(NOW + 120).await.unwrap(), Report::default());
    // Saved here again: there again.
    w.profiles()
        .add_to_watchlist(w.me, ferry, None)
        .await
        .unwrap();
    w.sync_at(NOW + 180).await.unwrap();
    assert_eq!(w.there.line(2), line("PLANNING", 0, 0, 0));
}

#[tokio::test]
async fn what_was_read_and_taken_off_there_is_told_again_when_more_is_read() {
    let w = World::new().await;
    w.there.work(1, "Harbour Lights", json!({}));
    let work = w.work("Harbour Lights", Some(1)).await;
    let parts = w.chapters(work, 3).await;
    // `at` is when it was read.
    let read = async |part: usize, at: i64| {
        let at = iso_of(at).replace('T', " ").replace('Z', "");
        w.works()
            .read_elsewhere(w.me, &[parts[part]], Some(parts[part]), &at)
            .await
            .unwrap();
    };
    read(0, NOW - DAY).await;
    w.sync().await;
    assert_eq!(w.there.line(1), line("CURRENT", 1, 0, 0));
    w.there.0.lock().unwrap().lines.remove(&1);
    w.sync_at(NOW + 60).await.unwrap();
    assert_eq!(w.there.line(1), None, "off the list there, and left off it");
    assert_eq!(w.finished(work).await, ["Chapter 1"], "and still read here");
    read(1, NOW + 100).await;
    w.sync_at(NOW + 120).await.unwrap();
    assert_eq!(w.there.line(1), line("CURRENT", 2, 0, 0));
}

#[tokio::test]
async fn one_without_a_number_is_looked_for_once_by_its_name() {
    let w = World::new().await;
    w.there.work(1, "Harbour Lights", json!({}));
    w.there.work(2, "Harbour Lights Returns", json!({}));
    w.there
        .work(3, "Night Ferry", json!({ "startDate": { "year": 2015 } }));
    let harbour = w.work("Harbour Lights", None).await;
    let ferry = w.work("Night Ferry", None).await;
    for work in [harbour, ferry] {
        let parts = w.chapters(work, 1).await;
        w.read(parts[0]).await;
    }
    let report = w.sync().await;
    // The second is another of that name, from another time.
    assert_eq!((report.read_out, report.unplaced), (1, 1));
    assert_eq!(w.there.line(1), line("CURRENT", 1, 0, 0));
    assert_eq!((w.there.line(2), w.there.line(3)), (None, None));
    let waits = SyncRepository::new(&w.db)
        .unplaced(w.me, SERVICE)
        .await
        .unwrap();
    assert_eq!(waits[0].title, "Night Ferry");
    let looked = |asked: Vec<String>| asked.iter().filter(|a| *a == "search").count();
    assert_eq!(looked(w.there.asked()), 2);
    w.sync_at(NOW + 60).await.unwrap();
    assert_eq!(looked(w.there.asked()), 0);
    w.sync_at(NOW + 31 * DAY).await.unwrap();
    assert_eq!(looked(w.there.asked()), 1);
}

#[tokio::test]
async fn a_novel_and_the_manga_of_it_are_two() {
    let w = World::new().await;
    w.there
        .work(1, "Harbour Lights", json!({ "format": "NOVEL" }));
    let harbour = w.work("Harbour Lights", None).await;
    let parts = w.chapters(harbour, 1).await;
    w.read(parts[0]).await;
    let report = w.sync().await;
    assert_eq!((report.read_out, report.unplaced), (0, 1));
    assert_eq!(w.there.line(1), None);
    // And there: a line of the novel is another work here.
    w.there.put(1, "CURRENT", 3, 0, 0, NOW - DAY);
    let report = w.sync_at(NOW + 60).await.unwrap();
    assert_eq!(report.added, 1);
    let mine = w.works().work(harbour).await.unwrap().unwrap();
    assert_eq!(mine.anilist, None);
}

#[tokio::test]
async fn a_line_finds_the_work_the_catalogue_has_by_its_name() {
    let w = World::new().await;
    // Known here by another of its names, without AniList's number; and one that is only called alike.
    let harbour = w.work("Harbour Lights", None).await;
    w.work("Night Ferry", None).await;
    let names = json!({ "title": { "romaji": "Minato no Akari", "english": "Harbour Lights", "native": "港の灯" } });
    w.there.work(1, "Minato no Akari", names);
    w.there
        .work(2, "Night Ferry", json!({ "startDate": { "year": 2015 } }));
    w.there.put(1, "CURRENT", 3, 0, 0, NOW - DAY);
    w.there.put(2, "CURRENT", 3, 0, 0, NOW - DAY);
    let report = w.sync().await;
    assert_eq!((report.added, report.read_in), (1, 2));
    assert_eq!(
        w.works().work(harbour).await.unwrap().unwrap().anilist,
        Some(1)
    );
    assert_eq!(w.finished(harbour).await, ["Chapter 3"]);
}

#[tokio::test]
async fn pornography_stays_on_the_list_there() {
    let w = World::new().await;
    w.there
        .work(1, "Harbour Lights", json!({ "isAdult": true }));
    w.there.put(1, "COMPLETED", 9, 1, 90, NOW - DAY);
    assert_eq!(w.sync().await, Report::default());
    assert_eq!(w.there.asked(), ["Viewer", "MediaListCollection"]);
}

#[tokio::test]
async fn a_write_that_did_not_go_goes_the_next_time() {
    let w = World::new().await;
    for (id, name) in [(1, "Harbour Lights"), (2, "Night Ferry")] {
        w.there.work(id, name, json!({}));
        let work = w.work(name, Some(id)).await;
        let parts = w.chapters(work, 1).await;
        w.read(parts[0]).await;
    }
    w.there.0.lock().unwrap().fail_writes = Some(503);
    let report = w.sync().await;
    assert_eq!((report.read_out, report.waiting), (0, 2));
    assert!(report.error.as_deref().unwrap().contains("503"));
    // One attempt: the rest would fail as it did.
    let writes = w
        .there
        .asked()
        .iter()
        .filter(|a| *a == "SaveMediaListEntry")
        .count();
    assert_eq!(writes, 1);
    let state = SyncRepository::new(&w.db)
        .state(w.me, SERVICE)
        .await
        .unwrap();
    assert_eq!((state.synced_at, state.last_error.is_some()), (None, true));

    w.there.0.lock().unwrap().fail_writes = None;
    let report = w.sync_at(NOW + 60).await.unwrap();
    assert_eq!(
        (report.read_out, report.waiting, report.error),
        (2, 0, None)
    );
    let state = SyncRepository::new(&w.db)
        .state(w.me, SERVICE)
        .await
        .unwrap();
    assert_eq!((state.synced_at.is_some(), state.last_error), (true, None));

    // One it refuses does not stop the others.
    let third = w.work("The Lamp", Some(3)).await;
    let parts = w.chapters(third, 1).await;
    w.read(parts[0]).await;
    w.there.work(3, "The Lamp", json!({}));
    w.there.0.lock().unwrap().fail_writes = Some(400);
    let report = w.sync_at(NOW + 120).await.unwrap();
    assert_eq!(report.waiting, 1);
    assert!(report.error.unwrap().contains("It would not."));
}

#[tokio::test]
async fn a_pause_it_asks_for_is_kept_when_it_is_short() {
    let w = World::new().await;
    w.there.0.lock().unwrap().fail = Some((429, Some(0)));
    assert_eq!(w.sync().await, Report::default());
    w.there.0.lock().unwrap().fail = Some((429, Some(900)));
    let wait = Some(Duration::from_secs(900));
    assert_eq!(w.sync_at(NOW).await, Err(ListError::Busy(wait)));
}

#[tokio::test]
async fn a_token_it_no_longer_knows_signs_out_and_keeps_what_is_here() {
    let w = World::new().await;
    let credentials = CredentialRepository::new(&w.db);
    credentials
        .set_secret(w.me, TOKEN, "old.old.old")
        .await
        .unwrap();
    assert_eq!(w.sync_at(NOW).await, Err(ListError::SignedOut));
    assert_eq!(anilist::token(&w.db, w.me).await.unwrap(), None);
    let state = SyncRepository::new(&w.db)
        .state(w.me, SERVICE)
        .await
        .unwrap();
    assert!(state.last_error.unwrap().contains("sign in again"));
    // Nobody signed in asks nothing.
    w.there.asked();
    assert_eq!(w.sync_at(NOW).await, Err(ListError::SignedOut));
    assert!(w.there.asked().is_empty());

    // In again: whose it is is asked before it is kept.
    let wrong = anilist::sign_in(&w.db, &w.there, w.me, "no.no.no").await;
    assert_eq!(wrong, Err(ListError::SignedOut));
    assert_eq!(anilist::token(&w.db, w.me).await.unwrap(), None);
    let junk = anilist::sign_in(&w.db, &w.there, w.me, "hello").await;
    assert!(matches!(junk, Err(ListError::Pasted(_))));
    let name = anilist::sign_in(&w.db, &w.there, w.me, GOOD).await.unwrap();
    assert_eq!(name, "reader");
    assert_eq!(
        anilist::token(&w.db, w.me).await.unwrap().as_deref(),
        Some(GOOD)
    );
    anilist::sign_out(&w.db, w.me).await.unwrap();
    assert_eq!(anilist::token(&w.db, w.me).await.unwrap(), None);
}

#[tokio::test]
async fn an_app_is_known_by_its_number() {
    let w = World::new().await;
    assert!(anilist::set_client_id(&w.db, w.me, "my app").await.is_err());
    anilist::set_client_id(&w.db, w.me, " 12345 ")
        .await
        .unwrap();
    assert_eq!(
        anilist::client_id(&w.db, w.me).await.unwrap().as_deref(),
        Some("12345")
    );
    assert!(anilist::sign_in_at("12345").contains("client_id=12345&response_type=token"));
    anilist::set_client_id(&w.db, w.me, "").await.unwrap();
    assert_eq!(anilist::client_id(&w.db, w.me).await.unwrap(), None);
}

#[tokio::test]
async fn volumes_that_each_begin_again_at_one_are_counted_by_volume() {
    let w = World::new().await;
    w.there.work(1, "Harbour Lights", json!({}));
    let work = w.work("Harbour Lights", Some(1)).await;
    let mut parts = Vec::new();
    for (v, c) in [(1.0, 1.0), (1.0, 2.0), (2.0, 1.0), (2.0, 2.0)] {
        let numbers = Numbers {
            volume: Some(v),
            chapter: Some(c),
        };
        parts.push(
            w.works()
                .part(work, numbers, &format!("Volume {v}, chapter {c}"))
                .await
                .unwrap(),
        );
    }
    w.there.put(1, "CURRENT", 2, 1, 0, NOW - DAY);
    w.sync().await;
    let read: Vec<bool> = w
        .works()
        .parts(w.me, work)
        .await
        .unwrap()
        .iter()
        .map(|p| p.finished)
        .collect();
    assert_eq!(read, [true, true, false, false]);
    // A book of several is read to its last.
    let book = w.work("The Lamp", Some(2)).await;
    w.there.work(2, "The Lamp", json!({}));
    let numbers = Numbers {
        volume: Some(1.0),
        chapter: None,
    };
    let part = w.works().part(book, numbers, "Volumes 1–3").await.unwrap();
    w.read(part).await;
    w.sync().await;
    assert_eq!(w.there.line(2), line("CURRENT", 0, 3, 0));
}
