//! Several episodes into the queue (Appendix F, I13), against fake sources.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use sinephile_persistence::repositories::{DownloadRepository, EpisodeRepository, MediaRepository};
use sinephile_persistence::{Db, MediaKind, NewMediaItem};
use sinephile_playback::season::{fetch, name, Fetched, Room};
use sinephile_playback::Context;
use sinephile_sources::{Entry, Resolver};
use source_protocol::{
    async_trait, BackendCapabilities, Health, MediaKind as Kind, MediaQuery, PlayableStream,
    Resolution, SourceBackend, SourceCandidate, SourceError, Transport,
};

const GB: u64 = 1 << 30;

/// One pack of the season, holding the episodes given, each its own file of `size` bytes; it counts what it is asked.
struct Pack {
    has: Vec<u32>,
    size: u64,
    asked: Arc<Mutex<HashMap<&'static str, usize>>>,
}

#[async_trait]
impl SourceBackend for Pack {
    fn id(&self) -> &str {
        "pack"
    }
    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            media: vec![Kind::Episode],
            transports: vec![Transport::P2p],
            network: false,
        }
    }
    async fn find(&self, q: &MediaQuery) -> Result<Vec<SourceCandidate>, SourceError> {
        *self.asked.lock().unwrap().entry("find").or_default() += 1;
        let n = q.episode.unwrap();
        if !self.has.contains(&n) {
            return Ok(vec![]);
        }
        Ok(vec![SourceCandidate {
            part: Default::default(),
            key: n.to_string(),
            title: format!("{} S01 1080p", q.title),
            year: None,
            transport: Transport::P2p,
            quality: source_protocol::Quality {
                resolution: Resolution::FullHd,
                hdr: false,
            },
            languages: vec![],
            subtitles: vec![],
            codec: Default::default(),
            size_bytes: Some(self.size),
            duration_seconds: None,
            health: Health::Swarm {
                seeders: 40,
                peers: 42,
            },
            locator: None,
            provenance: Default::default(),
        }])
    }
    async fn resolve(&self, c: &SourceCandidate) -> Result<PlayableStream, SourceError> {
        *self.asked.lock().unwrap().entry("resolve").or_default() += 1;
        Ok(PlayableStream::Torrent {
            info_hash: "AB".repeat(20),
            trackers: vec![],
            file_index: c.key.parse().ok(),
        })
    }
}

/// A season of `n` episodes, and their ids in order.
async fn season(n: i64) -> (Db, Vec<i64>) {
    let db = Db::in_memory().await.unwrap();
    let (media, episodes) = (MediaRepository::new(&db), EpisodeRepository::new(&db));
    let show = media
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Series),
            ..NewMediaItem::film("Twin Peaks", 1990)
        })
        .await
        .unwrap();
    episodes.create_series(show, false).await.unwrap();
    let mut ids = vec![];
    for i in 1..=n {
        let id = media
            .insert(&NewMediaItem {
                kind: Some(MediaKind::Episode),
                ..NewMediaItem::film("An Episode", 1990)
            })
            .await
            .unwrap();
        episodes
            .create_episode(id, show, None, Some(1), Some(i), None)
            .await
            .unwrap();
        ids.push(id);
    }
    (db, ids)
}

type Asked = Arc<Mutex<HashMap<&'static str, usize>>>;

fn sources(has: &[u32], size: u64) -> (Resolver, Asked) {
    let asked = Asked::default();
    let pack = Pack {
        has: has.to_vec(),
        size,
        asked: asked.clone(),
    };
    (Resolver::new(vec![Entry::new(Arc::new(pack))]), asked)
}

#[tokio::test]
async fn a_season_goes_into_the_queue_in_order_each_episode_by_its_own_file() {
    let (db, ids) = season(4).await;
    let (sources, asked) = sources(&[1, 2, 4], GB);
    let room = Room {
        free_disk: &|| 500 * GB,
        budget: None,
        used: 0,
    };
    let mut told = vec![];
    let got = fetch(
        &db,
        &sources,
        &ids,
        &Context::default(),
        &room,
        "why",
        |f| told.push((f.done, f.added)),
    )
    .await
    .unwrap();
    assert_eq!(
        got,
        Fetched {
            asked: 4,
            done: 4,
            added: 3,
            missing: vec![ids[2]],
            full: false
        }
    );
    assert_eq!(told, [(0, 0), (1, 1), (2, 2), (3, 2), (4, 3)]);
    let queue = DownloadRepository::new(&db).open().await.unwrap();
    let rows: Vec<_> = queue
        .iter()
        .map(|d| (d.title.as_str(), d.file_index, d.media_item_id))
        .collect();
    assert_eq!(
        rows,
        [
            ("Twin Peaks S01E01", Some(1), Some(ids[0])),
            ("Twin Peaks S01E02", Some(2), Some(ids[1])),
            ("Twin Peaks S01E04", Some(4), Some(ids[3])),
        ]
    );
    // One torrent between them, and its size known before it starts.
    assert!(queue.iter().all(|d| d.source == queue[0].source
        && d.total_bytes == Some(GB as i64)
        && d.reason.as_deref() == Some("why")));

    // Pressed again: what is queued is not asked about, and nothing is queued twice.
    asked.lock().unwrap().clear();
    let again = fetch(
        &db,
        &sources,
        &ids,
        &Context::default(),
        &room,
        "why",
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!((again.added, again.missing), (0, vec![ids[2]]));
    assert_eq!(asked.lock().unwrap().get("find"), Some(&1));
    assert_eq!(DownloadRepository::new(&db).open().await.unwrap().len(), 3);
}

#[tokio::test]
async fn it_stops_where_the_next_one_would_not_fit() {
    let (db, ids) = season(5).await;
    // Room for two and a half of them: what is queued already counts, though none of it is on the disk yet.
    let (sources, _) = sources(&[1, 2, 3, 4, 5], 4 * GB);
    let room = Room {
        free_disk: &|| 500 * GB,
        budget: Some(30 * GB),
        used: 20 * GB,
    };
    let got = fetch(&db, &sources, &ids, &Context::default(), &room, "", |_| {})
        .await
        .unwrap();
    assert_eq!((got.added, got.done, got.full), (2, 2, true));
    // The disk itself, with no budget set: the margin is kept.
    let (db, ids) = season(3).await;
    let room = Room {
        free_disk: &|| 9 * GB,
        budget: None,
        used: 0,
    };
    let got = fetch(&db, &sources, &ids, &Context::default(), &room, "", |_| {})
        .await
        .unwrap();
    assert_eq!((got.added, got.full), (1, true));
}

#[test]
fn an_episode_says_which_it_is() {
    assert_eq!(name("Twin Peaks", Some(1), Some(2)), "Twin Peaks S01E02");
    assert_eq!(name("Frieren", None, Some(12)), "Frieren E12");
    assert_eq!(name("Sunrise", None, None), "Sunrise");
}
