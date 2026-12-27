//! A film on another screen of the house (Phase 27, ADR-0070), wiring only: `crates/cast` finds the screens, decides
//! what goes to them and drives them.
//!
//! While a film is there, the player here waits at the same film, paused and out of sight, and what the page hears in
//! `player-state` is the other screen ([`shown`]); its actions go there too ([`act`]). So the scrub bar, the keys, the
//! pad, the next episode and the saved place are the ones there are.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sinephile_cast::serve::Far;
use sinephile_cast::stage::{Chosen, Film, Over, Stage};
use sinephile_cast::{Device, Kind};
use sinephile_persistence::repositories::{episodes::EpisodeRepository, media::MediaRepository};
use sinephile_torrent::server::{DiskFile, Source};
use tauri::{AppHandle, Emitter, Manager, State};

use super::player::{PlayerAction, PlayerRuntime, PlayerStateView};
use crate::state::AppState;

/// How long a search waits for answers. A Chromecast answers at once, a television within the second it is given.
const SEARCH: Duration = Duration::from_millis(2500);

/// The screens the last search found.
static FOUND: Mutex<Vec<Device>> = Mutex::new(Vec::new());

/// The screen that has the film: kept from one episode to the next, with nothing on it in between.
#[derive(Clone)]
struct Held {
    turn: u64,
    device: Device,
    stage: Option<Arc<Stage>>,
}
static HELD: Mutex<Option<Held>> = Mutex::new(None);
static TURNS: AtomicU64 = AtomicU64::new(0);

fn held() -> Option<Held> {
    HELD.lock().expect("held").clone()
}

/// Set while what plays came from a channel (Phase 25): its address is a password, and its service answers only a player
/// that says the right things, so it stays on this PC.
static FROM_A_CHANNEL: AtomicBool = AtomicBool::new(false);

/// What is opening came from a channel, or did not.
pub(crate) async fn opening(from_a_channel: bool) {
    FROM_A_CHANNEL.store(from_a_channel, Ordering::SeqCst);
    if from_a_channel {
        let_go().await;
    }
}

/// Whether a screen has the film, or is about to.
pub(crate) fn is_on() -> bool {
    HELD.lock().expect("held").is_some()
}

/// That screen's name.
pub(crate) fn on() -> Option<String> {
    held().map(|h| h.device.name)
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ScreenView {
    pub id: String,
    pub name: String,
    /// What it calls itself, when that says more than its name.
    pub model: Option<String>,
    pub chromecast: bool,
}

/// The other screens of this home. Takes about two and a half seconds: it waits for them to answer.
#[tauri::command]
#[specta::specta]
pub async fn cast_devices() -> Result<Vec<ScreenView>, String> {
    let found = sinephile_cast::discover(SEARCH).await;
    tracing::info!(found = found.len(), "other screens");
    let view = |d: &Device| ScreenView {
        id: d.id.clone(),
        name: d.name.clone(),
        model: Some(d.model.clone()).filter(|m| !m.is_empty() && *m != d.name),
        chromecast: d.kind == Kind::Chromecast,
    };
    let views = found.iter().map(view).collect();
    *FOUND.lock().expect("found") = found;
    Ok(views)
}

/// Play what is playing on the screen `id`, from where it is.
#[tauri::command]
#[specta::specta]
pub async fn cast_start(
    state: State<'_, AppState>,
    id: String,
    media_item_id: Option<i32>,
    title: String,
) -> Result<(), String> {
    if FROM_A_CHANNEL.load(Ordering::SeqCst) {
        return Err("What a channel shows stays on this PC.".into());
    }
    // A television tells its place to the second: a friend cannot be kept in step with that.
    if super::together::is_on() {
        return Err("You are watching with a friend, and another screen cannot be kept in step. Leave the room first.".into());
    }
    let device = FOUND
        .lock()
        .expect("found")
        .iter()
        .find(|d| d.id == id)
        .cloned();
    let device = device.ok_or("That screen is no longer there.")?;
    let rt = state.player().ok_or("Nothing is playing.")?;
    let now = rt.player.state();
    if !now.started {
        return Err("Wait until it has started, then send it.".into());
    }
    let at = held()
        .and_then(|h| h.stage)
        .map_or(now.position.unwrap_or(0.0), |s| s.now().at);
    let_go().await;
    let turn = hold(device);
    rt.player.set_paused(true).map_err(|e| e.to_string())?;
    rt.host.lock().expect("host").hide();
    let title = title_of(&state, media_item_id).await.unwrap_or(title);
    let sent = send(&state, &rt, turn, title, at).await;
    if sent.is_err() {
        release(turn);
    }
    sent
}

fn hold(device: Device) -> u64 {
    let turn = TURNS.fetch_add(1, Ordering::SeqCst) + 1;
    let held = Held {
        turn,
        device,
        stage: None,
    };
    *HELD.lock().expect("held") = Some(held);
    turn
}

/// Let go of the screen, if it is still the one of this turn.
fn release(turn: u64) {
    let mut held = HELD.lock().expect("held");
    if held.as_ref().is_some_and(|h| h.turn == turn) {
        *held = None;
    }
}

/// The next episode, open here and out of sight, to the screen that had the last one. When it cannot go there, the
/// screen is let go of and the page is told.
pub(crate) async fn go_on(app: &AppHandle, rt: &PlayerRuntime, item: Option<i32>, at: f64) {
    let Some(before) = held() else { return };
    if let Some(stage) = before.stage {
        stage.stop().await;
    }
    let name = before.device.name.clone();
    let turn = hold(before.device);
    let state = app.state::<AppState>();
    let title = title_of(&state, item).await.unwrap_or_default();
    if let Err(why) = send(&state, rt, turn, title, at).await {
        release(turn);
        let _ = app.emit("cast-over", OverView { name, why });
    }
}

async fn send(
    state: &AppState,
    rt: &PlayerRuntime,
    turn: u64,
    title: String,
    at: f64,
) -> Result<(), String> {
    let device = held()
        .filter(|h| h.turn == turn)
        .ok_or("Something else is playing.")?
        .device;
    let target = super::subtitles::playing().ok_or("Nothing is playing.")?;
    let film = Film {
        whole: whole(state, &target).await,
        facts: rt.player.facts(),
        length: rt.player.state().duration,
        title,
        target,
    };
    let chosen = chosen(rt);
    let stage = Stage::begin(device, film, chosen, at, sinephile_player::dll_path())
        .await
        .map_err(|e| format!("{e}."))?;
    let stage = Arc::new(stage);
    let kept = {
        let mut held = HELD.lock().expect("held");
        let ours = held.as_mut().filter(|h| h.turn == turn);
        ours.map(|h| h.stage = Some(stage.clone())).is_some()
    };
    if !kept {
        stage.stop().await;
    }
    Ok(())
}

fn chosen(rt: &PlayerRuntime) -> Chosen {
    Chosen::of(&rt.player.tracks(), rt.player.subtitle_delay())
}

/// The file itself: on this PC, in the stream this PC serves itself, or at an address that gives parts of it.
async fn whole(state: &AppState, target: &str) -> Option<Arc<dyn Source>> {
    let path = Path::new(target);
    if let Some(m) = std::fs::metadata(path).ok().filter(|m| m.is_file()) {
        return Some(Arc::new(DiskFile {
            path: path.into(),
            len: m.len(),
        }));
    }
    let ours = state
        .torrent_if_started()
        .and_then(|t| t.server.source_at(target));
    if ours.is_some() || !target.starts_with("http") {
        return ours;
    }
    Some(Arc::new(Far::reach(target).await?))
}

/// "Show · S1 E2 · Title", for the television to show.
async fn title_of(state: &AppState, item: Option<i32>) -> Option<String> {
    let db = state.db()?;
    let media = MediaRepository::new(&db);
    let item = media.by_id(i64::from(item?)).await.ok()??;
    let placed = EpisodeRepository::new(&db).placement(item.id).await;
    if let Ok(Some((show, Some(season), Some(number)))) = placed {
        let show = media.by_id(show).await.ok()??;
        let (show, name) = (show.primary_title, item.primary_title);
        return Some(format!("{show} · S{season} E{number} · {name}"));
    }
    Some(item.primary_title)
}

/// Bring the film back: it waits here, paused, where it was there.
#[tauri::command]
#[specta::specta]
pub async fn cast_stop(state: State<'_, AppState>) -> Result<(), String> {
    let at = held().and_then(|h| h.stage).map(|s| s.now().at);
    let_go().await;
    if let (Some(at), Some(rt)) = (at, state.player()) {
        rt.player.seek_to(at).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The screen let go of, and the film on it stopped: the player closes, or something else is to be played.
pub(crate) async fn let_go() {
    let held = HELD.lock().expect("held").take();
    if let Some(stage) = held.and_then(|h| h.stage) {
        stage.stop().await;
    }
}

/// Why a film left the other screen, when nobody here asked it to.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct OverView {
    pub name: String,
    pub why: String,
}

/// Four times a second: what was chosen here goes there, and a film that has left the screen comes back.
pub(crate) async fn tick(app: &AppHandle, rt: &PlayerRuntime) {
    let Some(Held {
        turn,
        device,
        stage: Some(stage),
    }) = held()
    else {
        return;
    };
    let now = stage.now();
    let why = match now.over {
        None => return stage.follow(chosen(rt)).await,
        // The page has its own ending: the next episode, or the end card.
        Some(Over::Ended) => return,
        Some(Over::Taken) => format!("It was stopped on {}. It waits here.", device.name),
        Some(Over::Failed(why)) => why,
    };
    tracing::info!(%why, at = now.at, "back from the other screen");
    release(turn);
    let _ = rt.player.seek_to(now.at);
    let name = device.name;
    let _ = app.emit("cast-over", OverView { name, why });
}

/// The other screen, as the page shows it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ElsewhereView {
    pub name: String,
    /// Asked for, and not on the screen yet.
    pub loading: bool,
    /// Why it is being converted, when it is.
    pub made: Option<String>,
}

/// The state the page hears, with the other screen's in place of the player's own.
pub(crate) fn shown(view: &mut PlayerStateView) {
    let Some(held) = held() else { return };
    let now = held.stage.map(|s| s.now());
    let made = now.as_ref().and_then(|n| n.made).map(str::to_string);
    view.elsewhere = Some(ElsewhereView {
        name: held.device.name,
        loading: now.as_ref().is_none_or(|n| n.loading),
        made,
    });
    (view.paused, view.buffered_until, view.stall) = (false, None, None);
    (view.speed, view.ended) = (1.0, false);
    let Some(now) = now else { return };
    view.position = Some(now.at);
    view.duration = now.length.or(view.duration);
    (view.paused, view.muted) = (now.paused, now.muted);
    view.volume = now.volume.unwrap_or(100.0);
    view.ended = now.over == Some(Over::Ended);
}

/// Whether the film there is paused; `None` when there is none.
pub(crate) fn paused() -> Option<bool> {
    held().map(|h| h.stage.is_some_and(|s| s.now().paused))
}

fn loud(done: bool, on: &Device) -> Result<(), String> {
    let why = "does not let its volume be changed from here.";
    done.then_some(()).ok_or(format!("{} {why}", on.name))
}

/// An action for the other screen: `None` when it is the player's own to do.
pub(crate) async fn act(action: &PlayerAction) -> Option<Result<(), String>> {
    let held = held()?;
    use PlayerAction as A;
    // Chosen here as ever; the screen follows (`tick`).
    if matches!(action, A::Audio { .. } | A::Subtitles { .. }) {
        return None;
    }
    let Some(stage) = held.stage else {
        return Some(Ok(()));
    };
    match action {
        A::Pause { paused } => stage.pause(*paused).await,
        A::SeekTo { seconds } => stage.seek_to(*seconds),
        A::SeekBy { seconds } => stage.seek_by(*seconds),
        A::Volume { percent } => return Some(loud(stage.volume(*percent).await, &held.device)),
        A::Mute { muted } => return Some(loud(stage.mute(*muted).await, &held.device)),
        _ => return Some(Err(format!("{} cannot do that.", held.device.name))),
    }
    Some(Ok(()))
}
