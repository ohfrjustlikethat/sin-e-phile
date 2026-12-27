//! The player IPC surface (SPEC.md Phase 8). **Thin**: libmpv, the video window and its
//! cutouts are `crates/player`; these hold one player and forward calls to it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use sinephile_playback::fallback::{self, FallbackError, Patience, Screen};
use sinephile_player::{Options, Placement, Player, VideoHost};

use crate::state::AppState;

/// The one player, created on first use and attached to the main window.
pub struct PlayerRuntime {
    pub player: Player,
    pub host: Mutex<VideoHost>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Get the player, creating it (and its video window) the first time.
fn runtime(app: &AppHandle, state: &AppState) -> Result<Arc<PlayerRuntime>, String> {
    if let Some(rt) = state.player() {
        return Ok(rt);
    }
    let window = app.get_webview_window("main").ok_or("no main window")?;
    let parent = window.hwnd().map_err(err)?.0 as isize;
    // The video window must belong to the UI thread, which pumps its messages; this
    // command runs on a worker (see `VideoHost::new`).
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(VideoHost::new(parent));
    })
    .map_err(err)?;
    let mut host = rx.recv().map_err(err)??;
    if let Some(p) = LAST_PLACEMENT.lock().expect("placement").as_ref() {
        host.place(p)?;
    }
    let options = Options {
        wid: Some(host.wid()),
        headless: false,
        // As the probe found it (ADR-0061: off in the constrained test configuration, and on a machine with no
        // decoder); mpv's "auto-safe" falls back to the CPU for any codec the decoder lacks.
        hwdec: state.hardware_profile().hardware_decode,
        cache_dir: Some(crate::logging::data_dir().join("cache").join("mpv")),
        // Appendix F, I19: HDR passed through to a display in HDR mode, tone-mapped otherwise; measuring each frame's
        // brightness only where the tier can afford a shader every frame.
        hdr_display: state.hardware_profile().hdr_display,
        hdr_peak_detect: state
            .effective_tier()
            .allows(crate::tiers::Capability::HighResPlayback),
    };
    let player = Player::new(&sinephile_player::dll_path(), &options).map_err(err)?;
    // Clicks and movement over the picture, a native window above the page: the page
    // hears of them only through this event (Phase 16). The host window reports them (it
    // is what a click lands on, measured in the real window); mpv, should it ever be the
    // one to receive them, reports them the same way.
    let pointer_app = app.clone();
    let tell: sinephile_player::host::PointerListener = Arc::new(move |what: &str| {
        if what != "move" {
            tracing::debug!(what, "pointer over the picture");
        }
        let _ = pointer_app.emit("player-pointer", what);
    });
    sinephile_player::host::on_pointer(tell.clone());
    player.on_pointer(Box::new(move |what| tell(what)));
    let rt = Arc::new(PlayerRuntime {
        player,
        host: Mutex::new(host),
    });
    state.set_player(rt.clone());
    Ok(rt)
}

/// Hide or show the pointer over the picture, with the player's bars (Phase 16: they hide
/// after three seconds without movement, in a window and in full screen).
///
/// **Async on purpose.** A command that is not async runs on the UI thread, and the host's
/// lock can be held by a thread that is itself waiting for the UI thread (moving the video
/// window is answered there): the first version of this froze the app, seen in the real
/// window. Async, it waits on a worker, and the UI thread stays free to answer.
#[tauri::command]
#[specta::specta]
pub async fn player_cursor(state: State<'_, AppState>, hidden: bool) -> Result<(), String> {
    if let Some(rt) = state.player() {
        rt.host.lock().expect("host").set_cursor_hidden(hidden);
    }
    Ok(())
}

/// Open something to play: an `http(s)` address or a file path. `start` resumes.
#[tauri::command]
#[specta::specta]
pub async fn player_open(
    app: AppHandle,
    state: State<'_, AppState>,
    target: String,
    start: Option<f64>,
    media_item_id: Option<i32>,
) -> Result<(), String> {
    tracing::info!(target = %sinephile_player::quiet(&target), ?start, "player open");
    // What a channel has already shown is asked for by its place in the guide, and comes from an address that is as
    // secret as a password (Phase 25).
    let kept = super::live::archived(&state, &target).await?;
    let target = kept.as_ref().map_or(target, |p| p.address.clone());
    super::cast::opening(kept.is_some()).await;
    super::together::closed();
    let t0 = std::time::Instant::now();
    let rt = runtime(&app, &state)
        .inspect_err(|e| tracing::error!(error = %e, "player could not start"))?;
    // Appendix F, I17: the chosen sound output and passthrough; I20: none, if another app holds the device.
    let sound_busy = apply_audio(&state, &rt).await;
    let _ = app.emit("player-sound-busy", sound_busy);
    let ready_ms = t0.elapsed().as_millis();
    let generation = OPENS.fetch_add(1, Ordering::SeqCst) + 1;
    // For another screen (Phase 27): it is opened here first, for what it is made of, and not a word of it is heard.
    let elsewhere = super::cast::is_on();
    let was_muted = rt.player.state().muted;
    if elsewhere {
        rt.player.set_muted(true).map_err(err)?;
    }
    // The video window stays hidden until there is a picture to show: until then the
    // page underneath says what is opening, instead of a black rectangle.
    rt.host.lock().expect("host").hide();
    // What to fall back to, if this is what the last plan chose (SPEC.md Phase 9, 9.4).
    let planned = crate::commands::playback::planned_for(&target);
    let (backend, fallbacks) = planned
        .map(|p| (p.backend, p.fallbacks))
        .unwrap_or_else(|| ("this source".into(), vec![]));
    // How this show was last watched (Appendix F, I05).
    let memory = super::subtitles::memory(&state, media_item_id.map(i64::from)).await;
    rt.player.set_repeat(None, None).map_err(err)?;
    let screen = Arc::new(AppScreen {
        rt: rt.clone(),
        generation,
        memory,
        kept,
    });
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        // Only built if there is somewhere to fall back to.
        let sources = if fallbacks.is_empty() {
            None
        } else {
            crate::commands::playback::resolver(&state).await.ok()
        };
        let torrent = if fallbacks.is_empty() {
            None
        } else {
            state.torrent().await.ok()
        };
        let empty = sinephile_sources::Resolver::new(vec![]);
        let resolver = sources.as_ref().map(|(r, _)| r).unwrap_or(&empty);
        let started = fallback::start(
            screen.clone(),
            (target, backend),
            fallbacks,
            resolver,
            torrent.as_ref().map(|t| (&t.engine, &t.server)),
            start,
            Patience::default(),
        )
        .await;
        match started {
            Ok(s) => {
                if elsewhere {
                    let _ = screen.rt.player.set_paused(true);
                    let _ = screen.rt.player.set_muted(was_muted);
                }
                // Not over a pause overlay, if Pause came first.
                if !screen.superseded() && !screen.rt.player.state().paused {
                    screen.rt.host.lock().expect("host").show();
                }
                // §2.3's play → first frame budget, measured where it is spent.
                tracing::info!(
                    ready_ms,
                    first_frame_ms = t0.elapsed().as_millis(),
                    backend = %s.backend,
                    skipped = s.failed.len(),
                    hdr = screen.rt.player.video_hdr(),
                    "first frame"
                );
                // Scrub thumbnails for a file on this machine, in the background (Phase 11).
                crate::commands::thumbs::start_for(&s.open, screen.rt.player.state().video_size);
                // Its opening, recap and credits (Phase 24).
                if !screen.superseded() {
                    crate::commands::binge::opened(&state, media_item_id.map(i64::from), &s.open)
                        .await;
                    let _ = app.emit("player-parts", ());
                    // Phase 27: and what a friend is told is playing.
                    let length = screen.rt.player.state().duration;
                    super::together::opened(&state, media_item_id.map(i64::from), length).await;
                }
                // Then the subtitles (SPEC.md Phase 10), never delaying the picture.
                let still_this_film = move || OPENS.load(Ordering::SeqCst) == generation;
                let ready = tokio::sync::Notify::new();
                let subtitles = async {
                    let done = crate::commands::subtitles::open_for(
                        &state,
                        screen.rt.clone(),
                        s.open,
                        &screen.memory,
                        still_this_film,
                    )
                    .await;
                    ready.notify_one();
                    if let Err(e) = done {
                        tracing::warn!(error = %e, "subtitles could not be prepared");
                    }
                };
                // They go with the film to another screen, unless they are long in coming: then it is sent again.
                let away = async {
                    if elsewhere && still_this_film() {
                        let _ = tokio::time::timeout(SUBTITLES_FIRST, ready.notified()).await;
                        let at = start.unwrap_or(0.0);
                        super::cast::go_on(&app, &screen.rt, media_item_id, at).await;
                    }
                };
                tokio::join!(subtitles, away);
            }
            Err(FallbackError::Superseded) => {}
            Err(e) => {
                tracing::warn!(error = %e, "no first frame");
                if elsewhere {
                    let _ = screen.rt.player.set_muted(was_muted);
                    super::cast::let_go().await;
                }
                let _ = app.emit("player-failed", e.to_string());
            }
        }
    });
    Ok(())
}

/// How long a film for another screen waits for its subtitles to be ready.
const SUBTITLES_FIRST: std::time::Duration = std::time::Duration::from_secs(6);

/// The player for a television channel (Phase 25), in place of whatever it was playing: which opening it is.
pub(crate) async fn begin_channel(
    app: &AppHandle,
    state: &AppState,
) -> Result<(Arc<PlayerRuntime>, u64), String> {
    super::cast::opening(true).await;
    super::together::closed();
    let rt = runtime(app, state)?;
    let sound_busy = apply_audio(state, &rt).await;
    let _ = app.emit("player-sound-busy", sound_busy);
    let generation = OPENS.fetch_add(1, Ordering::SeqCst) + 1;
    super::faces::let_go();
    super::binge::closed();
    rt.host.lock().expect("host").hide();
    // What was set for a film is not the channel's: its shape, its shift, its subtitles.
    let p = &rt.player;
    p.set_repeat(None, None).map_err(err)?;
    p.set_subtitles(None).map_err(err)?;
    p.set_second_subtitles(None).map_err(err)?;
    p.set_audio_delay(0.0).map_err(err)?;
    p.set_framing("auto", 100).map_err(err)?;
    p.set_paused(false).map_err(err)?;
    super::playback::drop_next(state).await;
    Ok((rt, generation))
}

/// Whether this opening is still what the player is for.
pub(crate) fn is_current(generation: u64) -> bool {
    OPENS.load(Ordering::SeqCst) == generation
}

/// The player has this opening now.
pub(crate) fn loaded(generation: u64) {
    LOADED.store(generation, Ordering::SeqCst);
}

/// Every `player_open` and `player_close` counts up; a fallback loop from an older one
/// sees the count move and stops, so it never opens a copy over the next film.
static OPENS: AtomicU64 = AtomicU64::new(0);

/// Which opening the player has loaded, for its reports: until the next film is loaded they are still about the last.
static LOADED: AtomicU64 = AtomicU64::new(0);

/// The app's player as the fallback loop sees it.
struct AppScreen {
    rt: Arc<PlayerRuntime>,
    generation: u64,
    memory: super::subtitles::Memory,
    /// What a channel has shown, and how its service is asked for it.
    kept: Option<sinephile_live::plays::Play>,
}

impl Screen for AppScreen {
    fn open(&self, target: &str, start: Option<f64>) -> Result<(), String> {
        match &self.kept {
            Some(play) => {
                let channel = super::live::channel(play, target);
                self.rt.player.load_kept(&channel, start).map_err(err)?;
            }
            None => self.rt.player.load(target, start).map_err(err)?,
        }
        LOADED.store(self.generation, Ordering::SeqCst);
        Ok(())
    }
    fn wait_loaded(&self, timeout: std::time::Duration) -> Result<(), String> {
        self.rt.player.wait_loaded(timeout).map_err(err)?;
        self.memory.choose_sound(&self.rt.player);
        Ok(())
    }
    fn wait_first_frame(&self, timeout: std::time::Duration) -> Result<(), String> {
        self.rt
            .player
            .wait_first_frame(timeout)
            .map(|_| ())
            .map_err(err)
    }
    fn superseded(&self) -> bool {
        OPENS.load(Ordering::SeqCst) != self.generation
    }
}

/// A chrome panel's silhouette in CSS pixels; the page converts nothing, this does.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct CutoutRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

/// Where the page last asked the video to sit. The page lays out on mount, before
/// `player_open` has created the video window, so the request is kept and applied the
/// moment the window exists — otherwise it stays at its 1×1 creation size, and both the
/// picture and the pause still are a single pixel.
static LAST_PLACEMENT: Mutex<Option<Placement>> = Mutex::new(None);

/// Place the video and cut the chrome out of it. Coordinates are CSS pixels within the
/// window's client area; `scale` is the page's `devicePixelRatio`.
#[tauri::command]
#[specta::specta]
pub async fn player_layout(
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    scale: f64,
    cutouts: Vec<CutoutRect>,
) -> Result<(), String> {
    let placement = Placement {
        x,
        y,
        width,
        height,
        scale,
        cutouts: cutouts
            .iter()
            .map(|c| (c.x, c.y, c.width, c.height, c.radius))
            .collect(),
    };
    *LAST_PLACEMENT.lock().expect("placement") = Some(placement.clone());
    match state.player() {
        Some(rt) => rt.host.lock().expect("host").place(&placement),
        None => Ok(()),
    }
}

/// One control action. A single command for all of them keeps the IPC surface small;
/// each maps to one `Player` method.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlayerAction {
    Pause {
        paused: bool,
    },
    SeekTo {
        seconds: f64,
    },
    SeekBy {
        seconds: f64,
    },
    FrameStep {
        forward: bool,
    },
    Volume {
        percent: f64,
    },
    Mute {
        muted: bool,
    },
    Speed {
        speed: f64,
    },
    Audio {
        id: i32,
    },
    Subtitles {
        id: Option<i32>,
    },
    /// The second language's subtitles (Appendix F, I06).
    SecondSubtitles {
        id: Option<i32>,
    },
    /// Appendix F, I09: from `from` to `to`, over and over; either missing plays on.
    Repeat {
        from: Option<f64>,
        to: Option<f64>,
    },
    /// Seconds; positive plays the sound later.
    AudioDelay {
        seconds: f64,
    },
    /// The three adjustments each −100…100; `aspect` one of `sinephile_player::ASPECTS`;
    /// `zoom` a percentage, 100 untouched.
    Picture {
        brightness: i32,
        contrast: i32,
        saturation: i32,
        aspect: String,
        zoom: i32,
    },
}

#[tauri::command]
#[specta::specta]
pub async fn player_action(state: State<'_, AppState>, action: PlayerAction) -> Result<(), String> {
    let rt = state.player().ok_or("nothing is playing")?;
    let p = &rt.player;
    tracing::debug!(?action, "player action");
    if let Some(done) = super::cast::act(&action).await {
        return done;
    }
    match &action {
        // What a person chooses for one episode is what the next opens with (Appendix F, I05).
        PlayerAction::Audio { id } => {
            p.set_audio(i64::from(*id)).map_err(err)?;
            super::subtitles::chose_sound(&state, i64::from(*id)).await;
            return Ok(());
        }
        PlayerAction::Subtitles { id } => {
            p.set_subtitles(id.map(i64::from)).map_err(err)?;
            return super::subtitles::chose_subtitles(&state, id.map(i64::from)).await;
        }
        PlayerAction::SecondSubtitles { id } => {
            p.set_second_subtitles(id.map(i64::from)).map_err(err)?;
            return super::subtitles::put_in_step(&state, id.map(i64::from)).await;
        }
        _ => {}
    }
    match action {
        PlayerAction::Pause { paused } => p.set_paused(paused),
        PlayerAction::SeekTo { seconds } => p.seek_to(seconds),
        PlayerAction::SeekBy { seconds } => p.seek_by(seconds),
        PlayerAction::FrameStep { forward } => p.frame_step(forward),
        PlayerAction::Volume { percent } => p.set_volume(percent),
        PlayerAction::Mute { muted } => p.set_muted(muted),
        PlayerAction::Speed { speed } => p.set_speed(speed),
        PlayerAction::Audio { .. }
        | PlayerAction::Subtitles { .. }
        | PlayerAction::SecondSubtitles { .. } => Ok(()),
        PlayerAction::Repeat { from, to } => p.set_repeat(from, to),
        PlayerAction::AudioDelay { seconds } => p.set_audio_delay(seconds),
        PlayerAction::Picture {
            brightness,
            contrast,
            saturation,
            aspect,
            zoom,
        } => p
            .set_picture(
                i64::from(brightness),
                i64::from(contrast),
                i64::from(saturation),
            )
            .and_then(|()| p.set_framing(&aspect, i64::from(zoom))),
    }
    .map_err(err)
}

/// Appendix F, I17: the app settings for where the sound goes and whether it passes through to a receiver.
const AUDIO_DEVICE: &str = "playback.audio_device";
const PASSTHROUGH: &str = "playback.passthrough";
/// Appendix F, I04: night mode, one profile's.
const NIGHT: &str = "playback.night";

async fn night(state: &AppState) -> bool {
    let (Some(db), Ok(profile)) = (state.db(), state.profile().await) else {
        return false;
    };
    let kept = sinephile_persistence::repositories::CredentialRepository::new(&db)
        .get(profile, NIGHT)
        .await;
    matches!(kept, Ok(Some(on)) if on == "on")
}

/// Whether this profile hears films in night mode: quiet speech brought up, loud scenes held down.
#[tauri::command]
#[specta::specta]
pub async fn night_mode(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(night(&state).await)
}

#[tauri::command]
#[specta::specta]
pub async fn set_night_mode(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    sinephile_persistence::repositories::CredentialRepository::new(&db)
        .set(profile, NIGHT, if on { "on" } else { "off" })
        .await
        .map_err(err)?;
    if let Some(rt) = state.player() {
        apply_output(&state, &rt).await;
    }
    Ok(())
}

/// One sound output Windows has, for Settings, Playback.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct AudioOutputView {
    pub id: String,
    pub name: String,
}

/// What Settings shows: the outputs, the one chosen (None: Windows' default), and passthrough.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct AudioSettingsView {
    pub outputs: Vec<AudioOutputView>,
    pub device: Option<String>,
    pub passthrough: bool,
}

async fn audio_choice(state: &AppState) -> (Option<String>, bool) {
    let Some(db) = state.db() else {
        return (None, false);
    };
    let settings = sinephile_persistence::repositories::ProfileRepository::new(&db);
    let device = settings
        .setting(AUDIO_DEVICE)
        .await
        .ok()
        .flatten()
        .filter(|d| !d.is_empty());
    let passthrough = settings
        .setting(PASSTHROUGH)
        .await
        .ok()
        .flatten()
        .as_deref()
        == Some("on");
    (device, passthrough)
}

/// The chosen output, passthrough and night mode, given to the player (at its start, and when they change); the output
/// it was given. Night mode works on sound decoded here, so while it is on nothing is passed through to a receiver.
async fn apply_output(state: &AppState, rt: &PlayerRuntime) -> Option<String> {
    let (device, passthrough) = audio_choice(state).await;
    let night = night(state).await;
    let set = rt
        .player
        .set_audio_output(device.as_deref(), passthrough && !night)
        .and_then(|()| rt.player.set_night_mode(night));
    if let Err(error) = set {
        tracing::warn!(%error, "audio output");
    }
    device
}

/// The chosen output and passthrough, then whether another app holds that output for itself (Appendix F, I20): if it
/// does, this film loads without sound, so mpv does not spend 1.3 s retrying the device before the first frame. Says
/// whether it does.
async fn apply_audio(state: &AppState, rt: &PlayerRuntime) -> bool {
    let device = apply_output(state, rt).await;
    let asked = std::time::Instant::now();
    let busy = tauri::async_runtime::spawn_blocking(move || {
        sinephile_desktop::win::audio_busy(device.as_deref())
    })
    .await
    .ok()
    .flatten()
        == Some(true);
    tracing::info!(
        busy,
        ms = asked.elapsed().as_millis() as u64,
        "sound device asked"
    );
    if let Err(error) = rt.player.set_sound(!busy) {
        tracing::warn!(%error, "sound on or off");
    }
    busy
}

/// Appendix F, I20: the sound device asked again, after the person closed what held it ("Try sound again"). True if
/// the film has its sound back.
#[tauri::command]
#[specta::specta]
pub async fn player_sound_retry(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let rt = runtime(&app, &state)?;
    let busy = apply_audio(&state, &rt).await;
    Ok(!busy)
}

#[tauri::command]
#[specta::specta]
pub async fn audio_settings(state: State<'_, AppState>) -> Result<AudioSettingsView, String> {
    let outputs = tauri::async_runtime::spawn_blocking(sinephile_desktop::win::audio_outputs)
        .await
        .map_err(err)?
        .map_err(err)?
        .into_iter()
        .map(|(id, name)| AudioOutputView { id, name })
        .collect();
    let (device, passthrough) = audio_choice(&state).await;
    Ok(AudioSettingsView {
        outputs,
        device,
        passthrough,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn set_audio_settings(
    state: State<'_, AppState>,
    device: Option<String>,
    passthrough: bool,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let settings = sinephile_persistence::repositories::ProfileRepository::new(&db);
    settings
        .set_setting(AUDIO_DEVICE, device.as_deref().unwrap_or(""))
        .await
        .map_err(|e| e.to_string())?;
    settings
        .set_setting(PASSTHROUGH, if passthrough { "on" } else { "off" })
        .await
        .map_err(|e| e.to_string())?;
    if let Some(rt) = state.player() {
        apply_audio(&state, &rt).await;
    }
    Ok(())
}

/// Appendix F, I16: the frame on screen saved to Pictures\sin-e-phile, with the subtitles or without, named for
/// `title` and the moment; returns where it went.
#[tauri::command]
#[specta::specta]
pub async fn player_screenshot(
    state: State<'_, AppState>,
    subtitles: bool,
    title: String,
) -> Result<String, String> {
    let rt = state.player().ok_or("nothing is playing")?;
    let dir = sinephile_desktop::win::pictures_dir()
        .ok_or("Windows did not say where Pictures is")?
        .join("sin-e-phile");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let at = rt.player.state().position.unwrap_or(0.0);
    let path = sinephile_player::screenshot::unique(
        &dir,
        &sinephile_player::screenshot::file_name(&title, at),
    );
    rt.player.save_screenshot(&path, subtitles).map_err(err)?;
    Ok(path.to_string_lossy().into_owned())
}

/// Pause, and hand the page the frame on screen so it can draw the pause overlay over
/// it while the video window is hidden (ADR-0021). Returns a `data:` URI.
#[tauri::command]
#[specta::specta]
pub async fn player_pause_still(
    state: State<'_, AppState>,
    still: StillFor,
) -> Result<String, String> {
    let rt = state.player().ok_or("nothing is playing")?;
    if super::cast::is_on() {
        return Err("the film is on another screen".into());
    }
    match still {
        StillFor::Pause => {}
        // Whoever goes does not stop the film for those who stay.
        StillFor::Leaving => super::together::closed(),
        // Played again since the page heard of it: it stays playing.
        StillFor::Friend if !rt.player.state().paused => return Err("it is playing".into()),
        StillFor::Friend => {}
    }
    rt.player.set_paused(true).map_err(err)?;
    // The video window first, so the page (and the pause overlay) shows at once (Phase
    // 11: the overlay in < 200 ms). mpv captures the decoded frame, not the window, so
    // hiding it first does not blank the still, which fades in when it arrives.
    rt.host.lock().expect("host").hide();
    let path = std::env::temp_dir().join(format!("sinephile-still-{}.jpg", std::process::id()));
    let jpeg = rt
        .player
        .capture_still(&path, std::time::Duration::from_millis(500))
        .map_err(err)?;
    Ok(sinephile_player::still::data_uri(&jpeg))
}

/// What the still frame is for.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StillFor {
    Pause,
    Leaving,
    /// A friend paused the film (Phase 27), and the page shows it as paused.
    Friend,
}

/// One line of the stats overlay (Phase 11: "statistics for nerds").
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct StatView {
    pub name: String,
    pub value: String,
}

#[tauri::command]
#[specta::specta]
pub async fn player_stats(state: State<'_, AppState>) -> Result<Vec<StatView>, String> {
    let rt = state.player().ok_or("nothing is playing")?;
    let mut out: Vec<StatView> = rt
        .player
        .stats()
        .into_iter()
        .map(|(name, value)| StatView {
            name: name.into(),
            value,
        })
        .collect();
    // A torrent stream: the swarm, as the engine counts it.
    if let Some(torrent) = state.torrent_if_started() {
        for t in torrent
            .engine
            .list()
            .into_iter()
            .filter(|t| t.state == sinephile_torrent::State::Live && !t.finished)
        {
            out.push(StatView {
                name: "Swarm".into(),
                value: format!(
                    "{} peers · {:.1} MB/s down",
                    t.live_peers,
                    t.download_bps / 1e6
                ),
            });
        }
    }
    Ok(out)
}

/// A chapter mark, for the scrub bar and the pause overlay.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ChapterView {
    pub time: f64,
    pub title: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn player_chapters(state: State<'_, AppState>) -> Result<Vec<ChapterView>, String> {
    let rt = state.player().ok_or("nothing is playing")?;
    let own = rt.player.chapters();
    if own.len() < 2 {
        // Phase 24: a film whose file marks none has marks made for it, each where a scene starts.
        let made = super::binge::marks(&state).await;
        let view = |time| ChapterView { time, title: None };
        return Ok(made.into_iter().map(view).collect());
    }
    let view = |c: sinephile_player::Chapter| ChapterView {
        time: c.time,
        title: c.title,
    };
    Ok(own.into_iter().map(view).collect())
}

/// Show the video again after the pause overlay.
#[tauri::command]
#[specta::specta]
pub async fn player_resume_video(state: State<'_, AppState>, friend: bool) -> Result<(), String> {
    let rt = state.player().ok_or("nothing is playing")?;
    if let Some(done) = super::cast::act(&PlayerAction::Pause { paused: false }).await {
        return done;
    }
    rt.host.lock().expect("host").show();
    // A friend played it (Phase 27): it plays already, or was paused again since, and that stands.
    if friend {
        return Ok(());
    }
    rt.player.set_paused(false).map_err(err)
}

/// Stop and hide the video.
#[tauri::command]
#[specta::specta]
pub async fn player_close(state: State<'_, AppState>) -> Result<(), String> {
    OPENS.fetch_add(1, Ordering::SeqCst);
    super::faces::let_go();
    super::binge::closed();
    super::cast::let_go().await;
    super::together::closed();
    if let Some(rt) = state.player() {
        rt.host.lock().expect("host").hide();
        rt.player.stop().map_err(err)?;
    }
    super::playback::drop_next(&state).await;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct TrackView {
    pub id: i32,
    pub kind: String,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub selected: bool,
    /// The second language's subtitles (I06).
    pub second: bool,
    /// Subtitles of the foreign lines only, and ones that describe the sounds too.
    pub forced: bool,
    pub sdh: bool,
}

/// The player as the chrome draws it, a few times a second.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct PlayerStateView {
    /// Which `player_open` this is about.
    pub open: u32,
    pub position: Option<f64>,
    pub duration: Option<f64>,
    pub paused: bool,
    pub buffered_until: Option<f64>,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub hwdec: Option<String>,
    pub ended: bool,
    /// The first frame is up; before it the page shows what is opening.
    pub started: bool,
    /// The chapter playing, an index into `player_chapters`.
    pub chapter: Option<i32>,
    /// Frames the video output has dropped (the stats overlay; Phase 11 E2).
    pub dropped_frames: Option<i32>,
    /// It stopped to wait for more of the film, and why (Appendix F, I07).
    pub stall: Option<StallView>,
    pub tracks: Vec<TrackView>,
    /// It is on another screen, and all of the above is that screen's (Phase 27).
    pub elsewhere: Option<super::cast::ElsewhereView>,
}

/// Why a stream stopped: what comes against what is needed, in bytes a second, and who sends it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct StallView {
    pub coming: Option<f64>,
    pub needed: Option<f64>,
    /// How many are sending it, when it is a torrent.
    pub peers: Option<u32>,
    /// It is not the first stop: the film keeps stopping.
    pub again: bool,
}

/// The swarm the player streams from, if it does: the engine's own count of what comes, which mpv sees only once a
/// whole piece is here.
fn stall_of(state: &AppState, stall: sinephile_player::Stall) -> StallView {
    let swarm = state.torrent_if_started().and_then(|t| {
        let route = t.server.route_of(&super::subtitles::playing()?)?;
        let (id, _) = sinephile_torrent::play::streamed(&t.engine, &route)?;
        t.engine.status(&id).ok()
    });
    StallView {
        coming: swarm.as_ref().map(|s| s.download_bps).or(stall.coming),
        needed: stall.needed,
        peers: swarm.map(|s| s.live_peers),
        again: stall.again,
    }
}

fn view(state: &AppState, rt: &PlayerRuntime) -> PlayerStateView {
    let s = rt.player.state();
    let mut view = PlayerStateView {
        open: LOADED.load(Ordering::SeqCst) as u32,
        position: s.position,
        duration: s.duration,
        paused: s.paused,
        buffered_until: s.buffered_until,
        volume: s.volume,
        muted: s.muted,
        speed: s.speed,
        hwdec: s.hwdec,
        ended: s.ended,
        started: s.started,
        chapter: s.chapter.map(|c| c as i32),
        dropped_frames: s.dropped_frames.map(|n| n as i32),
        stall: s.stall.map(|stall| stall_of(state, stall)),
        tracks: rt
            .player
            .tracks()
            .into_iter()
            .map(|t| TrackView {
                id: t.id as i32,
                kind: t.kind,
                lang: t.lang,
                title: t.title,
                selected: t.selected,
                second: t.second,
                forced: t.forced,
                sdh: t.sdh,
            })
            .collect(),
        elsewhere: None,
    };
    super::cast::shown(&mut view);
    view
}

#[tauri::command]
#[specta::specta]
pub async fn player_state(state: State<'_, AppState>) -> Result<Option<PlayerStateView>, String> {
    Ok(state.player().map(|rt| view(&state, &rt)))
}

/// `player-state`, four times a second while a player exists.
pub async fn state_loop(app: AppHandle) {
    let mut tick = tokio::time::interval(std::time::Duration::from_millis(250));
    loop {
        tick.tick().await;
        match app.state::<AppState>().player() {
            Some(rt) => {
                // Phase 21: the display kept awake while playing (I18), the media flyout's play state.
                super::cast::tick(&app, &rt).await;
                let s = rt.player.state();
                let away = super::cast::paused();
                crate::commands::desktop::player_tick(
                    &app,
                    !s.idle,
                    away.unwrap_or(s.paused),
                    away.is_some(),
                );
                crate::commands::binge::tick(&rt.player, &s);
                let _ = app.emit("player-state", view(&app.state::<AppState>(), &rt));
            }
            None => crate::commands::desktop::player_tick(&app, false, false, false),
        }
    }
}

/// Debug builds only: a line from the page into the log, for real-window checks the page
/// cannot report any other way (Phase 16: is the page still running while video plays?).
/// A no-op in release builds.
#[tauri::command]
#[specta::specta]
pub fn dev_log(line: String) {
    #[cfg(debug_assertions)]
    tracing::info!(page = %line, "page");
    #[cfg(not(debug_assertions))]
    let _ = line;
}

/// Debug builds only: one of mpv's properties as text, for the probe (Phase 16).
#[tauri::command]
#[specta::specta]
pub fn dev_player_prop(state: State<'_, AppState>, name: String) -> Option<String> {
    #[cfg(debug_assertions)]
    {
        state.player().and_then(|rt| rt.player.property(&name))
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = (state, name);
        None
    }
}

/// Debug builds only: `SINEPHILE_PROBE=<ms>:<intent>,…` (e.g. `4000:subtitles_menu`), player
/// intents the probe sends on a timer, as a pad would, for real-window checks (Phase 16).
#[tauri::command]
#[specta::specta]
pub fn dev_probe_script() -> Option<String> {
    #[cfg(debug_assertions)]
    {
        std::env::var("SINEPHILE_PROBE").ok()
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

/// Debug builds only: `SINEPHILE_AUTOPLAY=<address or path>` plays it on launch, so the
/// real window can be checked without driving the UI. Compiled out of release builds.
#[tauri::command]
#[specta::specta]
pub async fn dev_autoplay() -> Result<Option<String>, String> {
    #[cfg(debug_assertions)]
    {
        let v = std::env::var("SINEPHILE_AUTOPLAY").ok();
        tracing::info!(autoplay = ?v, "dev autoplay asked");
        Ok(v)
    }
    #[cfg(not(debug_assertions))]
    {
        Ok(None)
    }
}
