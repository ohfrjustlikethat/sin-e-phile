//! Openings, recaps and credits (SPEC.md Phase 24), wiring only: `crates/binge` says what to read and what is in it.
//!
//! One thread reads, behind everything else on the PC. It is told what plays, reads that season first, and reads
//! nothing else while a film is on. What it finds is kept in the library, and the player is told to look again.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sinephile_binge::evidence::Ffmpeg;
use sinephile_binge::habit::{self, Skip};
use sinephile_binge::live::{Due, Live, Stream};
use sinephile_binge::next::{next, source, Want};
use sinephile_binge::parts::{parts, replaced};
use sinephile_binge::read::{Reader, Stopped};
use sinephile_binge::shelf::{Shelf, BUDGET_BYTES};
use sinephile_binge::{torrent_source, RULES};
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
    /// This copy's name, when it is one that is read: a file of the library, or of a torrent.
    source: Option<String>,
    target: String,
    /// A torrent's, followed as it comes. Its season is filled in when it opens.
    live: Option<(Live, Vec<i64>)>,
}

static NOW: Mutex<Option<Now>> = Mutex::new(None);
/// What the reading thread is asked for: something changed, and a part of a stream that is here.
static ASKED: Mutex<Option<(Stream, Due)>> = Mutex::new(None);
static BELL: Condvar = Condvar::new();
/// Counts up when what plays changes, and when a stream has something to read: reading under way stops for it.
static TURN: AtomicU64 = AtomicU64::new(0);

fn ring() {
    // Under the lock the reading thread waits with, so that it is never missed between its look and its wait.
    let _asked = ASKED.lock().expect("asked");
    TURN.fetch_add(1, Ordering::SeqCst);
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
    let (source, live) = match route {
        Some(route) => {
            let season = repo.season_of(item).await.unwrap_or_default();
            (
                Some(torrent_source(&route)),
                Some((Live::default(), season)),
            )
        }
        None => {
            let here = repo.local_titles().await.unwrap_or_default();
            (here.iter().find(|t| t.path == target).map(source), None)
        }
    };
    *NOW.lock().expect("now") = Some(Now {
        item,
        source,
        target: target.into(),
        live,
    });
    ring();
}

/// Nothing plays any more.
pub(crate) fn closed() {
    if NOW.lock().expect("now").take().is_some() {
        ring();
    }
}

/// The player's place, four times a second: a stream's part that is here is asked for.
pub(crate) fn tick(s: &sinephile_player::State) {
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
    let Some(due) = live.see(at, s.buffered_until.unwrap_or(at), duration) else {
        return;
    };
    let stream = Stream {
        item: now.item,
        source: source.clone(),
        target: now.target.clone(),
        duration,
        season: season.clone(),
    };
    *ASKED.lock().expect("asked") = Some((stream, due));
    ring();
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
                let quiet = |_: &mut Option<_>| TURN.load(Ordering::SeqCst) == turn;
                let (mut asked, _) = BELL.wait_timeout_while(asked, wait, quiet).expect("bell");
                turn = TURN.load(Ordering::SeqCst);
                asked.take()
            };
            let state = app.state::<AppState>();
            let (Some(db), Some(dir)) = (state.db(), state.data_dir()) else {
                continue;
            };
            wait = LOOK_AGAIN;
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
