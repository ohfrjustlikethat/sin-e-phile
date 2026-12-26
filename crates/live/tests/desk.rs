//! Recordings from when they are asked for until they are in the library, with a channel made of nothing: what is
//! tested is what the desk does about time, breaks and files. The player that writes a real file is tested in its own
//! crate.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sinephile_live::desk::{Desk, Event, Recorders, Tape};
use sinephile_live::plays::{Play, Plays};
use sinephile_persistence::repositories::live::{
    ListedChannel, LiveRepository, NewLiveSource, NewRecording, Recording,
};
use sinephile_persistence::repositories::{LibraryRepository, MediaRepository, SearchRepository};
use sinephile_persistence::NewMediaItem;
use sinephile_persistence::{secrets, Db};

/// What the channel does: how many seconds each tape has, and whether it has ended.
#[derive(Default)]
struct Channel {
    refuses: bool,
    tapes: Vec<(PathBuf, f64, bool)>,
    finished: usize,
    asked: Vec<String>,
}

#[derive(Clone, Default)]
struct Studio(Arc<Mutex<Channel>>);

struct Reel(Arc<Mutex<Channel>>, usize);

impl Tape for Reel {
    fn seconds(&self) -> f64 {
        self.0.lock().unwrap().tapes[self.1].1
    }
    fn over(&self) -> bool {
        self.0.lock().unwrap().tapes[self.1].2
    }
    fn finish(self: Box<Self>) {
        self.0.lock().unwrap().finished += 1;
    }
}

impl Recorders for Studio {
    fn start(&self, play: &Play, into: &Path) -> Result<Box<dyn Tape>, String> {
        let mut channel = self.0.lock().unwrap();
        channel.asked.push(play.address.clone());
        if channel.refuses {
            return Err("It did not answer.".into());
        }
        std::fs::create_dir_all(into.parent().unwrap()).unwrap();
        std::fs::write(into, vec![7u8; 60_000]).unwrap();
        channel.tapes.push((into.to_owned(), 0.0, false));
        Ok(Box::new(Reel(self.0.clone(), channel.tapes.len() - 1)))
    }
}

impl Studio {
    fn plays(&self, tape: usize, seconds: f64) {
        self.0.lock().unwrap().tapes[tape].1 = seconds;
    }
    fn breaks(&self, tape: usize) {
        self.0.lock().unwrap().tapes[tape].2 = true;
    }
}

struct Room {
    db: Db,
    desk: Desk,
    studio: Studio,
    dir: tempfile::TempDir,
    channel: i64,
}

impl Room {
    async fn new() -> Self {
        let db = Db::in_memory().await.unwrap();
        let repo = LiveRepository::new(&db);
        let new = NewLiveSource {
            kind: "address",
            name: "Mine",
            address: Some("http://tv.example/list.m3u"),
            ..NewLiveSource::default()
        };
        let source = repo.add_source(&new).await.unwrap();
        let listed = ListedChannel {
            known_by: "One|".into(),
            name: "One".into(),
            ..ListedChannel::default()
        };
        let play = Play {
            address: "http://tv.example/one.ts".into(),
            ..Play::default()
        };
        let plays = Plays {
            guides: vec![],
            channels: HashMap::from([("One|".to_owned(), play)]),
        };
        let wrapped = secrets::wrap(&plays.to_text()).unwrap();
        repo.replace_channels(source, &[listed], &wrapped, 1)
            .await
            .unwrap();
        let channel = repo.to_match(source).await.unwrap()[0].id;
        let dir = tempfile::tempdir().unwrap();
        let studio = Studio::default();
        let desk = desk(&dir, &studio);
        Self {
            db,
            desk,
            studio,
            dir,
            channel,
        }
    }

    async fn ask(&self, r: NewRecording) -> i64 {
        let r = NewRecording {
            channel_id: self.channel,
            ..r
        };
        LiveRepository::new(&self.db)
            .add_recording(&r)
            .await
            .unwrap()
    }

    async fn look(&mut self, now: i64) -> Vec<Event> {
        self.desk.look(&self.db, now).await.unwrap()
    }

    async fn is(&self, id: i64) -> Recording {
        LiveRepository::new(&self.db)
            .recording(id)
            .await
            .unwrap()
            .unwrap()
    }
}

fn desk(dir: &tempfile::TempDir, studio: &Studio) -> Desk {
    let client = sinephile_live::fetch::client();
    Desk::new(
        dir.path().join("Recordings"),
        client,
        Arc::new(studio.clone()),
        |_| None,
    )
}

/// The film in the catalogue, as search finds it.
async fn catalogued(db: &Db) -> i64 {
    let media = MediaRepository::new(db);
    let id = media
        .insert(&NewMediaItem {
            runtime_minutes: Some(17),
            rating_votes: Some(5_000),
            ..NewMediaItem::film("Test Film", 1922)
        })
        .await
        .unwrap();
    SearchRepository::new(db)
        .index_item(id, "Test Film", "", "", "")
        .await
        .unwrap();
    id
}

fn film() -> NewRecording {
    NewRecording {
        title: "Test Film".into(),
        category: Some("film".into()),
        year: Some(1922),
        start: 1000,
        stop: 2000,
        ..NewRecording::default()
    }
}

/// E4: it is in the library as the film it is, and nobody did anything.
#[tokio::test]
async fn a_film_recorded_whole_is_in_the_library_as_that_film() {
    let mut room = Room::new().await;
    let film_id = catalogued(&room.db).await;
    // Found by the name its file is given, whether or not the guide's own words led to it.
    let id = room.ask(film()).await;
    assert_eq!(room.look(999).await, []);
    assert_eq!(room.look(1000).await, [Event::Started(id)]);
    assert_eq!(room.desk.channels(), [(id, room.channel)]);
    let r = room.is(id).await;
    let file = room
        .dir
        .path()
        .join("Recordings")
        .join("Test Film (1922).mkv");
    assert_eq!(
        (r.state.as_str(), r.files.as_slice()),
        ("recording", &[file.to_string_lossy().into_owned()][..])
    );
    for now in (1010..2000).step_by(10) {
        room.studio.plays(0, (now - 1000) as f64);
        assert_eq!(room.look(now).await, []);
    }
    assert_eq!(room.look(2000).await, [Event::Finished(id)]);
    let r = room.is(id).await;
    assert_eq!((r.state.as_str(), r.why, r.bytes), ("done", None, 60_000));
    assert_eq!(room.studio.0.lock().unwrap().finished, 1);
    let mine = LibraryRepository::new(&room.db)
        .files_for_item(film_id)
        .await
        .unwrap();
    assert_eq!(mine.len(), 1, "the film has a copy on this PC");
    assert_eq!(Path::new(&mine[0].path).file_name(), file.file_name());
    assert_eq!(room.look(2010).await, [], "once");
}

#[tokio::test]
async fn a_channel_that_breaks_off_goes_on_in_a_second_file() {
    let mut room = Room::new().await;
    let id = room.ask(film()).await;
    room.look(1000).await;
    room.studio.plays(0, 400.0);
    room.look(1400).await;
    room.studio.breaks(0);
    room.look(1401).await;
    assert_eq!(room.desk.channels(), []);
    assert_eq!(
        room.look(1410).await,
        [],
        "not at once: it has only just gone"
    );
    room.look(1416).await;
    room.studio.plays(1, 580.0);
    room.look(1996).await;
    assert_eq!(room.look(2001).await, [Event::Finished(id)]);
    let r = room.is(id).await;
    let names: Vec<_> = r
        .files
        .iter()
        .map(|f| {
            Path::new(f)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        names,
        ["Test Film (1922).mkv", "Test Film (1922) part2.mkv"]
    );
    assert_eq!(r.state, "done", "sixteen seconds of a thousand");
}

#[tokio::test]
async fn one_that_stands_still_is_begun_again() {
    let mut room = Room::new().await;
    room.ask(film()).await;
    room.look(1000).await;
    room.studio.plays(0, 30.0);
    room.look(1030).await;
    room.look(1050).await;
    assert_eq!(room.desk.channels().len(), 1, "it may only be slow");
    room.look(1051).await;
    assert_eq!(room.desk.channels().len(), 0);
    room.look(1070).await;
    assert_eq!(room.studio.0.lock().unwrap().tapes.len(), 2);
}

#[tokio::test]
async fn what_there_is_none_of_says_why() {
    let mut room = Room::new().await;
    // The app was not running while it was on.
    let missed = room.ask(film()).await;
    assert_eq!(room.look(5000).await, [Event::Lost(missed)]);
    let r = room.is(missed).await;
    assert_eq!(r.state, "missed");
    assert!(r.why.unwrap().contains("not running"));

    // The channel never answered, however often it was asked.
    room.studio.0.lock().unwrap().refuses = true;
    let failed = room
        .ask(NewRecording {
            start: 6000,
            stop: 6200,
            ..film()
        })
        .await;
    let mut events = Vec::new();
    for now in 6000..6202 {
        events.extend(room.look(now).await);
    }
    assert_eq!(events, [Event::Lost(failed)]);
    let r = room.is(failed).await;
    assert_eq!(
        (r.state.as_str(), r.why.as_deref()),
        ("failed", Some("It did not answer."))
    );
    let asked = room.studio.0.lock().unwrap().asked.len();
    assert!(
        (5..15).contains(&asked),
        "every fifteen seconds, not every second: {asked}"
    );
    let left = std::fs::read_dir(room.dir.path().join("Recordings")).map_or(0, Iterator::count);
    assert_eq!(left, 0, "and no empty file");
}

#[tokio::test]
async fn one_the_app_was_closed_over_goes_on_and_is_kept() {
    let mut room = Room::new().await;
    let id = room.ask(film()).await;
    room.look(1000).await;
    room.studio.plays(0, 100.0);
    room.look(1100).await;
    room.desk.close();
    assert_eq!(room.studio.0.lock().unwrap().finished, 1);
    // Opened again in time: the rest of it, in a second file.
    room.desk = desk(&room.dir, &room.studio);
    assert_eq!(
        room.look(1500).await,
        [],
        "it is the same recording, not a new one"
    );
    room.studio.plays(1, 500.0);
    room.look(1999).await;
    assert_eq!(room.look(2000).await, [Event::Finished(id)]);
    let r = room.is(id).await;
    assert_eq!((r.state.as_str(), r.files.len()), ("short", 2));
    assert!(r.why.unwrap().contains("was closed"));

    // And one that was over before the app came back is kept as it is.
    let id = room
        .ask(NewRecording {
            title: "Another".into(),
            start: 3000,
            stop: 4000,
            ..film()
        })
        .await;
    room.look(3000).await;
    room.desk.close();
    room.desk = desk(&room.dir, &room.studio);
    assert_eq!(room.look(9000).await, [Event::Finished(id)]);
    assert_eq!(room.is(id).await.state, "short");
}

#[tokio::test]
async fn stopped_by_hand_it_is_whole_as_far_as_it_was_wanted() {
    let mut room = Room::new().await;
    let id = room.ask(film()).await;
    room.look(1000).await;
    room.studio.plays(0, 200.0);
    room.look(1200).await;
    LiveRepository::new(&room.db)
        .move_recording(id, 1000, 1200)
        .await
        .unwrap();
    assert_eq!(room.look(1201).await, [Event::Finished(id)]);
    assert_eq!(room.is(id).await.state, "done");
}

#[tokio::test]
async fn an_episode_is_found_by_its_name() {
    let mut room = Room::new().await;
    let id = room
        .ask(NewRecording {
            title: "The Show".into(),
            subtitle: Some("Who?".into()),
            season: Some(2),
            episode: Some(5),
            category: Some("series".into()),
            year: None,
            ..film()
        })
        .await;
    room.look(1000).await;
    room.studio.plays(0, 990.0);
    room.look(2000).await;
    let r = room.is(id).await;
    assert!(
        r.files[0]
            .replace('\\', "/")
            .ends_with("The Show/Season 02/The Show S02E05 - Who.mkv"),
        "{}",
        r.files[0]
    );
}
