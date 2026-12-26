//! Openings, recaps and credits (SPEC.md Phase 24), wiring only: `crates/binge` says what to read and what is in it.
//!
//! One thread reads, behind everything else on the PC. It is told what plays, reads that season first, and reads
//! nothing else while a film is on. What it finds is kept in the library, and the player is told to look again.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sinephile_binge::evidence::Ffmpeg;
use sinephile_binge::habit::{self, Skip};
use sinephile_binge::live::{Due, Live, Stream, Write};
use sinephile_binge::next::{next, source, Want};
use sinephile_binge::parts::{parts, replaced};
use sinephile_binge::read::{Reader, Stopped};
use sinephile_binge::shelf::{Shelf, BUDGET_BYTES};
use sinephile_binge::{torrent_source, web_source, RULES};
use sinephile_persistence::repositories::{SegmentRead, SegmentRepository, SegmentRow};
use sinephile_persistence::Db;
use sinephile_segments::named::Chapter;
use specta::Type;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;
use crate::tiers::Capability;

/// After the app opens, and after there was nothing to read, before looking again.
const SETTLE: Duration = Duration::from_secs(90);
const LOOK_AGAIN: Duration = Duration::from_secs(300);

/// What is playing, as the reading sees it.
struct Now {
    item: i64,
    /// This copy's name, when it is one that is read: a file of the library or of a torrent, or a web stream.
    source: Option<String>,
    target: String,
    /// A stream's, followed as it comes, with its season's episodes.
    live: Option<(Live, Vec<i64>)>,
    /// Where the player writes a web stream's parts, and the one there now.
    coming: Option<(PathBuf, Option<PathBuf>)>,
}

static NOW: Mutex<Option<Now>> = Mutex::new(None);
/// Parts of a stream that are here and not read yet: of its start the longest, and its end.
static ASKED: Mutex<Asked> = Mutex::new(Asked {
    start: None,
    end: None,
});
static BELL: Condvar = Condvar::new();
/// Counts up when what plays changes, and when more of a stream's start is here: reading under way stops for it.
static TURN: AtomicU64 = AtomicU64::new(0);

/// Each written part has a name of its own: the last one may still be being read.
static WRITTEN: AtomicU64 = AtomicU64::new(0);

/// Less free than this, and no web stream is written.
const ROOM: u64 = 5_000_000_000;

struct Asked {
    start: Option<(Stream, Due)>,
    end: Option<(Stream, Due)>,
}

/// Something else plays, or nothing: what was asked for of the last one is not wanted.
fn turn_to(now: Option<Now>) {
    *NOW.lock().expect("now") = now;
    // Under the lock the reading thread waits with, so that it is never missed between its look and its wait.
    let mut asked = ASKED.lock().expect("asked");
    *asked = Asked {
        start: None,
        end: None,
    };
    TURN.fetch_add(1, Ordering::SeqCst);
    BELL.notify_all();
}

fn ask_for(stream: Stream, due: Due) {
    let mut asked = ASKED.lock().expect("asked");
    match due {
        Due::Head { .. } => {
            asked.start = Some((stream, due));
            TURN.fetch_add(1, Ordering::SeqCst);
        }
        // An end that is here soon after the start waits for it to be read.
        Due::End { .. } => asked.end = Some((stream, due)),
    }
    BELL.notify_all();
}

/// A film or an episode has its first picture: `target` is the copy that plays.
pub(crate) async fn opened(state: &AppState, item: Option<i64>, target: &str) {
    let (Some(item), Some(db)) = (item, state.db()) else {
        return closed();
    };
    let repo = SegmentRepository::new(&db);
    let route = state
        .torrent_if_started()
        .and_then(|t| t.server.route_of(target));
    let season = repo.season_of(item).await.unwrap_or_default();
    let mut coming = None;
    let (source, live) = match route {
        Some(route) => (
            Some(torrent_source(&route)),
            Some((Live::default(), season)),
        ),
        None if target.starts_with("http://") || target.starts_with("https://") => {
            let read = state
                .effective_tier()
                .allows(Capability::BingeDetection)
                .then(|| state.data_dir().zip(state.player()))
                .flatten()
                .filter(|_| super::downloads::free_disk() > ROOM);
            match read {
                Some((dir, rt)) => {
                    let duration = rt.player.state().duration.unwrap_or(0.0);
                    let bytes = rt.player.property("file-size").and_then(|b| b.parse().ok());
                    let each_second = bytes
                        .filter(|_| duration > 0.0)
                        .map(|b: u64| b as f64 / duration);
                    coming = Some((written_in(&dir), None));
                    (
                        Some(web_source(item, bytes, duration)),
                        Some((Live::web(season.len() > 1, each_second), season)),
                    )
                }
                None => (None, None),
            }
        }
        None => {
            let here = repo.local_titles().await.unwrap_or_default();
            (here.iter().find(|t| t.path == target).map(source), None)
        }
    };
    turn_to(Some(Now {
        item,
        source,
        target: target.into(),
        live,
        coming,
    }));
}

/// Nothing plays any more.
pub(crate) fn closed() {
    if NOW.lock().expect("now").is_some() {
        turn_to(None);
    }
}

/// The folder a web stream's parts are written to while they are read.
fn written_in(data: &Path) -> PathBuf {
    data.join("cache").join("coming")
}

/// Written parts nobody needs any more. One still open is taken the next time.
fn sweep(data: &Path) {
    let now = NOW.lock().expect("now");
    let kept = now.as_ref().and_then(|n| n.coming.as_ref()?.1.as_ref());
    for file in std::fs::read_dir(written_in(data))
        .into_iter()
        .flatten()
        .flatten()
    {
        if Some(&file.path()) != kept {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// The player's place, four times a second: a stream's part that is here is asked for, and a web stream's written.
pub(crate) fn tick(player: &sinephile_player::Player, s: &sinephile_player::State) {
    let (Some(at), Some(duration), false) = (s.position, s.duration, s.seeking) else {
        return;
    };
    let mut now = NOW.lock().expect("now");
    let Some(now) = now.as_mut() else {
        return;
    };
    let (Some((live, season)), Some(source)) = (now.live.as_mut(), now.source.as_ref()) else {
        return;
    };
    let due = live.see(at, s.buffered_until.unwrap_or(at), duration);
    if let Some((dir, written)) = &mut now.coming {
        match live.write(duration, |at| player.holds(at)) {
            Some(Write::From(from)) => {
                let n = WRITTEN.fetch_add(1, Ordering::SeqCst);
                let path = dir.join(format!("{}-{n}.mkv", std::process::id()));
                let begun = std::fs::create_dir_all(&*dir)
                    .map_err(|e| e.to_string())
                    .and_then(|()| player.write_coming(&path, from).map_err(|e| e.to_string()));
                match begun {
                    Ok(()) => *written = Some(path),
                    Err(error) => tracing::warn!(%error, "a stream's parts are not written"),
                }
            }
            Some(Write::Stop) => {
                let _ = player.stop_writing();
                if let Some(path) = written.take() {
                    let _ = std::fs::remove_file(path);
                }
            }
            None => {}
        }
    }
    let Some(due) = due else {
        return;
    };
    let target = match &now.coming {
        // Its end is all here: the file is finished, so that it says how long it is.
        Some((_, Some(path))) => {
            if matches!(due, Due::End { .. }) {
                let _ = player.stop_writing();
            }
            path.to_string_lossy().into_owned()
        }
        Some((_, None)) => return,
        None => now.target.clone(),
    };
    let stream = Stream {
        item: now.item,
        source: source.clone(),
        target,
        duration,
        season: season.clone(),
        written: now.coming.is_some(),
    };
    ask_for(stream, due);
}

/// A part was read: what was written of it can go.
fn read_of(source: &str, due: Due) {
    if let Some(now) = NOW.lock().expect("now").as_mut() {
        if let (true, Some((live, _))) = (now.source.as_deref() == Some(source), &mut now.live) {
            live.done(due);
        }
    }
}

/// The reading thread, for as long as the app runs.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        sinephile_desktop::win::behind_everything();
        let evidence = Ffmpeg::default();
        let (mut wait, mut turn) = (SETTLE, 0);
        loop {
            let asked = {
                let asked = ASKED.lock().expect("asked");
                let quiet = |a: &mut Asked| {
                    a.start.is_none() && a.end.is_none() && TURN.load(Ordering::SeqCst) == turn
                };
                let (mut asked, _) = BELL.wait_timeout_while(asked, wait, quiet).expect("bell");
                turn = TURN.load(Ordering::SeqCst);
                asked.start.take().or_else(|| asked.end.take())
            };
            let state = app.state::<AppState>();
            let (Some(db), Some(dir)) = (state.db(), state.data_dir()) else {
                continue;
            };
            wait = LOOK_AGAIN;
            sweep(&dir);
            if !state.effective_tier().allows(Capability::BingeDetection) {
                continue;
            }
            let shelf = Shelf::new(dir.join("cache").join("prints"));
            let reader = Reader {
                evidence: &evidence,
                shelf: &shelf,
                go_on: &|| TURN.load(Ordering::SeqCst) == turn,
            };
            let began = std::time::Instant::now();
            let read = match &asked {
                Some((stream, due)) => read_stream(&app, &db, &reader, stream, *due),
                None => read_next(
                    &app,
                    &db,
                    &reader,
                    state.effective_tier().allows(Capability::BingeReadAhead),
                ),
            };
            match read {
                // There may be more to do at once.
                Ok(0) => {}
                Ok(copies) => {
                    wait = Duration::ZERO;
                    shelf.trim(BUDGET_BYTES);
                    tracing::info!(
                        copies,
                        ms = began.elapsed().as_millis() as u64,
                        "openings and credits read"
                    );
                }
                Err(Stopped::Asked) => wait = Duration::ZERO,
                Err(Stopped::NoFfmpeg(error)) => {
                    tracing::warn!(%error, "openings and credits are not looked for");
                    return;
                }
            }
        }
    });
}

/// Keep what was read of a copy, and tell the player if it is the one playing.
fn keep(app: &AppHandle, db: &Db, read: &SegmentRead<'_>, found: &[SegmentRow]) {
    let kept = tauri::async_runtime::block_on(SegmentRepository::new(db).keep(read, found));
    if let Err(error) = kept {
        tracing::warn!(%error, "what was read could not be kept");
    }
    let plays = NOW
        .lock()
        .expect("now")
        .as_ref()
        .is_some_and(|n| n.source.as_deref() == Some(read.source));
    if plays {
        let _ = app.emit("player-parts", ());
    }
}

/// The next copies on this PC that are due. Says how many were read.
fn read_next(app: &AppHandle, db: &Db, reader: &Reader, ahead: bool) -> Result<usize, Stopped> {
    let repo = SegmentRepository::new(db);
    let playing = NOW
        .lock()
        .expect("now")
        .as_ref()
        .map(|n| (n.item, n.source.is_some() && n.live.is_none()));
    // A stream plays: what it needs is asked for as it comes, and nothing else is read.
    if matches!(playing, Some((_, false))) {
        return Ok(0);
    }
    let job = tauri::async_runtime::block_on(async {
        let (titles, reads) = (repo.local_titles().await?, repo.reads().await?);
        let watched = repo.shows_watched().await?;
        let want = Want {
            playing: playing.map(|p| p.0),
            watched: &watched,
            only_watched: !ahead,
        };
        Ok::<_, sinephile_persistence::DbError>(next(&titles, &reads, want))
    });
    let job = match job {
        Ok(Some(job)) => job,
        Ok(None) => return Ok(0),
        Err(error) => {
            tracing::warn!(%error, "what to read next could not be asked");
            return Ok(0);
        }
    };
    let found = reader.read(&job, |title, parts| {
        // Its start is known, and its end is not yet: kept so that the player can use it, and still due.
        let name = source(title);
        let was = tauri::async_runtime::block_on(repo.of(&name))
            .ok()
            .flatten();
        let parts = replaced(was.unwrap_or_default(), &["opening", "recap"], parts);
        let read = SegmentRead {
            source: &name,
            media_item_id: title.media_item_id,
            local_file_id: Some(title.file_id),
            rules: 0,
            beside: "",
        };
        keep(app, db, &read, &parts);
    })?;
    for f in &found {
        let read = SegmentRead {
            source: &f.source,
            media_item_id: f.title.media_item_id,
            local_file_id: Some(f.title.file_id),
            rules: RULES,
            beside: &f.beside,
        };
        keep(app, db, &read, &f.parts);
    }
    Ok(found.len())
}

fn read_stream(
    app: &AppHandle,
    db: &Db,
    reader: &Reader,
    stream: &Stream,
    due: Due,
) -> Result<usize, Stopped> {
    let found = reader.stream(stream, due)?;
    read_of(&stream.source, due);
    let kinds: &[&str] = match due {
        Due::Head { .. } => &["opening", "recap"],
        Due::End { .. } => &["credits"],
    };
    let was = tauri::async_runtime::block_on(SegmentRepository::new(db).of(&stream.source))
        .ok()
        .flatten();
    let read = SegmentRead {
        source: &stream.source,
        media_item_id: stream.item,
        local_file_id: None,
        rules: RULES,
        beside: "",
    };
    keep(
        app,
        db,
        &read,
        &replaced(was.unwrap_or_default(), kinds, &found),
    );
    Ok(1)
}

/// What the player does when a part comes (`sinephile_binge::habit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SkipView {
    /// A button.
    Ask,
    /// A button, and once it is used, the offer to do it by itself from now on.
    AskAlways,
    ByItself,
    Never,
}

impl From<Skip> for SkipView {
    fn from(skip: Skip) -> Self {
        match skip {
            Skip::Ask { always: false } => Self::Ask,
            Skip::Ask { always: true } => Self::AskAlways,
            Skip::ByItself => Self::ByItself,
            Skip::Never => Self::Never,
        }
    }
}

/// An opening, a recap or the credits of what plays.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct PartView {
    pub kind: String,
    pub from: f64,
    /// None: to the end of the film. Credits that say where they end have something after them.
    pub to: Option<f64>,
    pub skip: SkipView,
}

/// Everything known of the copy playing: what its own chapters name, then what was read of it.
async fn known(state: &AppState) -> Result<Vec<SegmentRow>, String> {
    let rt = state.player().ok_or("nothing is playing")?;
    let chapters: Vec<Chapter> = rt
        .player
        .chapters()
        .into_iter()
        .map(|c| Chapter {
            from: c.time as f32,
            title: c.title,
        })
        .collect();
    let source = NOW
        .lock()
        .expect("now")
        .as_ref()
        .and_then(|n| n.source.clone());
    let kept = match (source, state.db()) {
        (Some(source), Some(db)) => SegmentRepository::new(&db)
            .of(&source)
            .await
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let duration = rt.player.state().duration.unwrap_or(0.0);
    Ok(parts(&chapters, duration, &kept))
}

/// The parts of what plays that can be skipped, and what this profile wants done about each. The `player-parts` event
/// says when there is more to know.
#[tauri::command]
#[specta::specta]
pub async fn player_parts(state: State<'_, AppState>) -> Result<Vec<PartView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let repo = SegmentRepository::new(&db);
    let profile = state.profile().await?;
    let mut out = Vec::new();
    for p in known(&state)
        .await?
        .into_iter()
        .filter(|p| p.kind != "chapter")
    {
        let habit = repo
            .habit(profile, &p.kind)
            .await
            .map_err(|e| e.to_string())?;
        out.push(PartView {
            skip: habit::skip(&habit).into(),
            kind: p.kind,
            from: p.from,
            to: p.to,
        });
    }
    Ok(out)
}

/// The marks made for a film that has no chapters of its own.
pub(crate) async fn marks(state: &AppState) -> Vec<f64> {
    let known = known(state).await.unwrap_or_default();
    known
        .iter()
        .filter(|p| p.kind == "chapter")
        .map(|p| p.from)
        .collect()
}

/// The button was used, or its part played through without it. Learnt from, except in a private session.
#[tauri::command]
#[specta::specta]
pub async fn note_skip(
    state: State<'_, AppState>,
    kind: String,
    taken: bool,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    if crate::commands::profiles::is_private(profile) {
        return Ok(());
    }
    SegmentRepository::new(&db)
        .note_offer(profile, &kind, taken)
        .await
        .map_err(|e| e.to_string())
}

/// `ask`, `always` or `never`; None to learn from what they do again.
#[tauri::command]
#[specta::specta]
pub async fn choose_skip(
    state: State<'_, AppState>,
    kind: String,
    chosen: Option<String>,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    SegmentRepository::new(&db)
        .choose_skip(state.profile().await?, &kind, chosen.as_deref())
        .await
        .map_err(|e| e.to_string())
}

/// One kind of part, for Settings.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SkipChoiceView {
    pub kind: String,
    /// What they chose themselves, if they did.
    pub chosen: Option<String>,
    /// What happens now, chosen or learnt.
    pub now: SkipView,
}

#[tauri::command]
#[specta::specta]
pub async fn skip_choices(state: State<'_, AppState>) -> Result<Vec<SkipChoiceView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let (repo, profile) = (SegmentRepository::new(&db), state.profile().await?);
    let mut out = Vec::new();
    for kind in ["opening", "recap", "credits"] {
        let habit = repo.habit(profile, kind).await.map_err(|e| e.to_string())?;
        out.push(SkipChoiceView {
            kind: kind.into(),
            now: habit::skip(&habit).into(),
            chosen: habit.chosen,
        });
    }
    Ok(out)
}
