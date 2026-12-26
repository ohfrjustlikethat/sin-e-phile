//! The recordings: started when they are due, kept going, ended, and put in the library. Looked at every second or two.
//!
//! What a recording is of was decided when it was asked for. Everything that goes wrong after that is the channel's or
//! the PC's: it breaks off and comes back, it never answers, the PC was asleep, the app was closed. A recording goes on
//! in a second file, says why it is short, or says that it was missed; it never vanishes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use reqwest::Client;
use sinephile_library::scan::{keep_file, Prober};
use sinephile_persistence::repositories::live::{LiveRepository, Recording};
use sinephile_persistence::repositories::MediaRepository;
use sinephile_persistence::{Db, DbError};

use crate::plays::Play;
use crate::record::{self, Next, Of, Slot};
use crate::{bring, fetch, quality};

/// Seconds in which nothing more is recorded before a channel is taken to have broken off.
const STILL: i64 = 20;
/// Seconds before a channel that broke off is tried again.
const AGAIN: i64 = 15;
/// How often a running recording's size is written down, in seconds.
const NOTED: i64 = 10;
/// A recording with this much of what it should have is whole: nobody misses a few seconds of the minutes round it.
const WHOLE: f64 = 0.9;

/// A channel being written to a file.
pub trait Tape: Send {
    /// Seconds written so far.
    fn seconds(&self) -> f64;
    /// Nothing more will come.
    fn over(&self) -> bool;
    /// Finish the file.
    fn finish(self: Box<Self>);
}

/// Whatever makes tapes: the player, or a test.
pub trait Recorders: Send + Sync {
    fn start(&self, play: &Play, into: &Path) -> Result<Box<dyn Tape>, String>;
}

/// Something the person is told of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Started(i64),
    /// It is over, and what there is of it is in the library.
    Finished(i64),
    /// There is none of it.
    Lost(i64),
}

struct Running {
    tape: Box<dyn Tape>,
    file: PathBuf,
    channel_id: Option<i64>,
    /// When it last had more, and how many seconds it had.
    grew: (i64, f64),
    noted: i64,
}

/// What has been made of a recording before the file being written now.
#[derive(Default)]
struct Made {
    seconds: f64,
    again: i64,
    why: Option<String>,
}

pub struct Desk {
    dir: PathBuf,
    client: Client,
    recorders: Arc<dyn Recorders>,
    probe: Prober,
    running: HashMap<i64, Running>,
    made: HashMap<i64, Made>,
}

fn size(file: &str) -> i64 {
    std::fs::metadata(file).map_or(0, |m| m.len() as i64)
}

/// `place` with `.mkv`, and a number when something is already called that.
fn unused(place: &Path) -> PathBuf {
    let name = place.to_string_lossy().into_owned();
    let numbered = (2..1000).map(|n| PathBuf::from(format!("{name} part{n}.mkv")));
    let mut names = std::iter::once(PathBuf::from(format!("{name}.mkv"))).chain(numbered);
    names
        .find(|p| !p.exists())
        .unwrap_or_else(|| PathBuf::from(format!("{name}.mkv")))
}

/// "2026-12-26 20h30", by this PC's clock.
fn when(start: i64) -> String {
    let utc = time::OffsetDateTime::from_unix_timestamp(start)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    let here = time::UtcOffset::local_offset_at(utc).map_or(utc, |o| utc.to_offset(o));
    let (date, clock) = (here.date(), here.time());
    format!("{date} {:02}h{:02}", clock.hour(), clock.minute())
}

fn place(r: &Recording) -> PathBuf {
    let whole = |n: Option<i64>| n.and_then(|n| i32::try_from(n).ok());
    record::place(&Of {
        title: &r.what.title,
        subtitle: r.what.subtitle.as_deref(),
        category: r.what.category.as_deref(),
        year: whole(r.what.year),
        season: whole(r.what.season),
        episode: whole(r.what.episode),
        when: &when(r.what.start),
    })
}

impl Desk {
    pub fn new(dir: PathBuf, client: Client, recorders: Arc<dyn Recorders>, probe: Prober) -> Self {
        Self {
            dir,
            client,
            recorders,
            probe,
            running: HashMap::new(),
            made: HashMap::new(),
        }
    }

    /// The channels being recorded now, for each recording.
    pub fn channels(&self) -> Vec<(i64, i64)> {
        self.running
            .iter()
            .filter_map(|(id, r)| Some((*id, r.channel_id?)))
            .collect()
    }

    /// Look at every recording there is, and do what is due.
    pub async fn look(&mut self, db: &Db, now: i64) -> Result<Vec<Event>, DbError> {
        let repo = LiveRepository::new(db);
        let mut events = Vec::new();
        for r in repo.recordings().await? {
            if !matches!(r.state.as_str(), "waiting" | "recording") {
                continue;
            }
            let slot = Slot {
                start: r.what.start,
                stop: r.what.stop,
            };
            if self.running.contains_key(&r.id) {
                if now >= slot.stop {
                    self.end_part(&r, None).await;
                    events.push(self.wrap_up(db, &r).await?);
                } else {
                    self.watch(db, &r, now).await?;
                }
                continue;
            }
            if self.made.get(&r.id).is_some_and(|m| m.again > now) && now < slot.stop {
                continue;
            }
            match record::next(slot, now) {
                Next::Wait(_) => {}
                Next::Missed => events.push(self.wrap_up(db, &r).await?),
                Next::Start => {
                    let first = r.state == "waiting";
                    if r.state == "recording" && !self.made.contains_key(&r.id) {
                        // It was being made when the app was closed.
                        let made = self.made.entry(r.id).or_default();
                        made.why =
                            Some("sin-e-phile was closed while it was being recorded.".into());
                    }
                    if self.start(db, &r, now).await? && first {
                        events.push(Event::Started(r.id));
                    }
                }
            }
        }
        Ok(events)
    }

    /// Whether it is being recorded now; if not, it is tried again shortly.
    async fn start(&mut self, db: &Db, r: &Recording, now: i64) -> Result<bool, DbError> {
        match self.begin(db, r).await? {
            Ok((tape, file)) => {
                let mut files = r.files.clone();
                files.push(file.to_string_lossy().into_owned());
                let bytes = files.iter().map(|f| size(f)).sum();
                LiveRepository::new(db)
                    .note_recording(r.id, "recording", None, &files, bytes)
                    .await?;
                let running = Running {
                    tape,
                    file,
                    channel_id: r.channel_id,
                    grew: (now, 0.0),
                    noted: now,
                };
                self.running.insert(r.id, running);
                Ok(true)
            }
            Err(why) => {
                let made = self.made.entry(r.id).or_default();
                made.again = now + AGAIN;
                made.why = Some(why);
                Ok(false)
            }
        }
    }

    async fn begin(
        &mut self,
        db: &Db,
        r: &Recording,
    ) -> Result<Result<(Box<dyn Tape>, PathBuf), String>, DbError> {
        let channel = match r.channel_id {
            Some(id) => LiveRepository::new(db).channel(0, id).await?,
            None => None,
        };
        let Some(channel) = channel else {
            return Ok(Err("Its playlist was removed.".into()));
        };
        let plays = match bring::plays(db, channel.source_id).await {
            Ok(plays) => plays,
            Err(e) => return Ok(Err(format!("Its playlist could not be opened: {e}."))),
        };
        let Some(play) = plays.channels.get(&channel.known_by) else {
            return Ok(Err("Its playlist no longer has this channel.".into()));
        };
        let mut play = play.clone();
        // The best size there is: nobody waits for a recording, and it is watched later on a large screen.
        let sizes = fetch::sizes(&self.client, &play).await;
        if let Some(size) = sizes.get(quality::first(&sizes, quality::Wish::default(), None)) {
            if !size.apart {
                play.address.clone_from(&size.address);
            }
        }
        let into = unused(&self.dir.join(place(r)));
        let (recorders, file) = (self.recorders.clone(), into.clone());
        let started = tokio::task::spawn_blocking(move || recorders.start(&play, &file)).await;
        Ok(match started {
            Ok(Ok(tape)) => Ok((tape, into)),
            Ok(Err(why)) => Err(why),
            Err(e) => Err(e.to_string()),
        })
    }

    /// A recording that runs: is it still growing?
    async fn watch(&mut self, db: &Db, r: &Recording, now: i64) -> Result<(), DbError> {
        let Some(running) = self.running.get_mut(&r.id) else {
            return Ok(());
        };
        let seconds = running.tape.seconds();
        if seconds > running.grew.1 + 0.5 {
            running.grew = (now, seconds);
        }
        if running.tape.over() || now - running.grew.0 > STILL {
            self.end_part(r, Some("The channel broke off.")).await;
            let made = self.made.entry(r.id).or_default();
            made.again = now + AGAIN;
            // An empty file is no part of it.
            let files: Vec<String> = r.files.iter().filter(|f| size(f) > 0).cloned().collect();
            let bytes = files.iter().map(|f| size(f)).sum();
            LiveRepository::new(db)
                .note_recording(r.id, "recording", None, &files, bytes)
                .await?;
        } else if now - running.noted >= NOTED {
            running.noted = now;
            let bytes = r.files.iter().map(|f| size(f)).sum();
            LiveRepository::new(db)
                .note_recording(r.id, "recording", None, &r.files, bytes)
                .await?;
        }
        Ok(())
    }

    /// End the file being written, and count what is in it.
    async fn end_part(&mut self, r: &Recording, why: Option<&str>) {
        let Some(running) = self.running.remove(&r.id) else {
            return;
        };
        let seconds = running.tape.seconds().max(running.grew.1);
        let _ = tokio::task::spawn_blocking(move || running.tape.finish()).await;
        let made = self.made.entry(r.id).or_default();
        made.seconds += seconds;
        if let Some(why) = why {
            made.why = Some(why.to_owned());
        }
        if seconds < 1.0 {
            let _ = std::fs::remove_file(&running.file);
        }
    }

    /// Its time is over: into the library with what there is, and what is said of it.
    async fn wrap_up(&mut self, db: &Db, r: &Recording) -> Result<Event, DbError> {
        let made = self.made.remove(&r.id);
        let files: Vec<String> = r.files.iter().filter(|f| size(f) > 0).cloned().collect();
        let bytes = files.iter().map(|f| size(f)).sum();
        let repo = LiveRepository::new(db);
        if files.is_empty() {
            let (state, why) = match made.and_then(|m| m.why) {
                Some(why) => ("failed", why),
                None => (
                    "missed",
                    "sin-e-phile was not running, or this PC was asleep.".to_owned(),
                ),
            };
            repo.note_recording(r.id, state, Some(&why), &files, 0)
                .await?;
            return Ok(Event::Lost(r.id));
        }
        let wanted = (r.what.stop - r.what.start) as f64;
        let why = made.as_ref().and_then(|m| m.why.clone());
        let whole = made.as_ref().is_some_and(|m| m.seconds >= wanted * WHOLE);
        let (state, why) = if whole {
            ("done", None)
        } else {
            (
                "short",
                Some(why.unwrap_or_else(|| "It started late, or stopped early.".into())),
            )
        };
        repo.note_recording(r.id, state, why.as_deref(), &files, bytes)
            .await?;
        // The guide said which film it is. An episode is found by its name, as any file's is.
        let film = match r.what.media_item_id {
            Some(id) if r.what.episode.is_none() => film(db, id).await?,
            _ => None,
        };
        for file in &files {
            keep_file(db, &self.dir, Path::new(file), film, self.probe).await?;
        }
        Ok(Event::Finished(r.id))
    }

    /// Stop one now, without its being wrapped up: it is being taken off the list.
    pub async fn drop_one(&mut self, id: i64) {
        if let Some(running) = self.running.remove(&id) {
            let _ = tokio::task::spawn_blocking(move || running.tape.finish()).await;
        }
        self.made.remove(&id);
    }

    /// The app is closing: every file is finished, and goes on in another when the app is back in time.
    pub fn close(&mut self) {
        for (_, running) in self.running.drain() {
            running.tape.finish();
        }
    }
}

/// The title when it is one film: a series is not what a file of one of its episodes is.
async fn film(db: &Db, id: i64) -> Result<Option<i64>, DbError> {
    let item = MediaRepository::new(db).by_id(id).await?;
    Ok(item.filter(|m| m.kind.is_film()).map(|m| m.id))
}
