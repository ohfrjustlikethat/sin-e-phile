//! The desktop around the player (Phase 21, 21.2), wiring only: `crates/desktop` decides what the display, the media
//! keys' flyout and the taskbar show; this module feeds it the player's and the downloads' state.

use std::sync::{Arc, Mutex};

use serde_json::json;
use sinephile_desktop::awake::Awake;
use sinephile_desktop::progress::{self, Bar};
use sinephile_desktop::{media, win};
use sinephile_persistence::model::MediaKind;
use sinephile_persistence::repositories::{episodes::EpisodeRepository, media::MediaRepository};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

struct Desktop {
    media: Option<Arc<win::MediaControls>>,
    display: Option<win::KeepAwake>,
    /// The PC itself, while a channel is recorded; and what wakes it for the next recording.
    recording: Option<win::KeepAwake>,
    /// The PC itself, while a film is on another screen: this one may sleep.
    away: Option<win::KeepAwake>,
    alarm: Option<win::Alarm>,
    awake: Awake,
    status: Option<win::Status>,
    bar: Option<Bar>,
}

static DESKTOP: Mutex<Option<Desktop>> = Mutex::new(None);

/// On the main thread, once the window exists: the media controls, the taskbar button and the display request.
pub fn setup(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let hwnd = match window.hwnd() {
        Ok(h) => h.0 as isize,
        Err(error) => {
            tracing::warn!(%error, "no window handle; media keys and the taskbar bar are off");
            return;
        }
    };
    let handle = app.clone();
    let media = win::MediaControls::for_window(hwnd, move |b| on_button(&handle, b))
        .inspect_err(|error| tracing::warn!(%error, "media keys unavailable"))
        .ok()
        .map(Arc::new);
    // The taskbar button's bar and toolbar live on this (the main) thread, added when Windows creates the button.
    let toolbar = app.clone();
    if let Err(error) = win::taskbar::install(hwnd, move |id| on_toolbar(&toolbar, id)) {
        tracing::warn!(%error, "taskbar toolbar unavailable");
    }
    let display = win::KeepAwake::display()
        .inspect_err(|error| tracing::warn!(%error, "display request unavailable"))
        .ok();
    let recording = win::KeepAwake::system()
        .inspect_err(|error| tracing::warn!(%error, "system request unavailable"))
        .ok();
    let away = win::KeepAwake::system()
        .inspect_err(|error| tracing::warn!(%error, "system request unavailable"))
        .ok();
    let alarm = win::Alarm::new()
        .inspect_err(
            |error| tracing::warn!(%error, "no timer; this PC is not woken for a recording"),
        )
        .ok();
    *DESKTOP.lock().expect("desktop") = Some(Desktop {
        media,
        display,
        recording,
        away,
        alarm,
        awake: Awake::default(),
        status: None,
        bar: None,
    });
}

/// A media key or flyout button, as the window's own player intent (the keyboard's path), so Stop leaves the player
/// as Back does rather than stopping it underneath the page.
fn on_button(app: &AppHandle, button: win::Button) {
    use win::Button as B;
    let paused = app
        .state::<AppState>()
        .player()
        .map(|rt| super::cast::paused().unwrap_or_else(|| rt.player.state().paused));
    let intent = match button {
        B::Play if paused == Some(true) => json!({ "kind": "toggle_pause" }),
        B::Pause if paused == Some(false) => json!({ "kind": "toggle_pause" }),
        B::Play | B::Pause => return,
        B::Stop => json!({ "kind": "back" }),
        B::Next => json!({ "kind": "episode", "next": true }),
        B::Previous => json!({ "kind": "episode", "next": false }),
        B::FastForward => json!({ "kind": "seek", "seconds": 10 }),
        B::Rewind => json!({ "kind": "seek", "seconds": -10 }),
    };
    tracing::debug!(?button, "media key");
    let _ = app.emit("media-key", intent);
}

/// A thumbnail toolbar button, as the player's own intent.
fn on_toolbar(app: &AppHandle, id: u32) {
    let intent = match id {
        win::taskbar::BACK => json!({ "kind": "seek", "seconds": -10 }),
        win::taskbar::PLAY_PAUSE => json!({ "kind": "toggle_pause" }),
        win::taskbar::FORWARD => json!({ "kind": "seek", "seconds": 10 }),
        _ => return,
    };
    let _ = app.emit("media-key", intent);
}

fn now_seconds() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// The player's state, a few times a second: the display kept awake or not (I18), the flyout's play state. With the film
/// on another screen (`away`) it is the PC that is kept awake, and not its display.
pub fn player_tick(app: &AppHandle, open: bool, paused: bool, away: bool) {
    let mut guard = DESKTOP.lock().expect("desktop");
    let Some(d) = guard.as_mut() else {
        return;
    };
    let awake = d.awake.update(open && !away, paused, now_seconds());
    if let Some(r) = d.away.as_mut() {
        if let Err(error) = r.keep_awake(away) {
            tracing::warn!(%error, "system request");
        }
    }
    if let Some(r) = d.display.as_mut() {
        if let Err(error) = r.keep_awake(awake) {
            tracing::warn!(%error, "display request");
        }
    }
    let status = match (open, paused) {
        (false, _) => win::Status::Closed,
        (true, true) => win::Status::Paused,
        (true, false) => win::Status::Playing,
    };
    if d.status != Some(status) {
        d.status = Some(status);
        if let Some(m) = &d.media {
            let _ = m.status(status);
        }
        let _ = app.run_on_main_thread(move || win::taskbar::playing(status));
    }
}

/// Phase 25: the PC kept from sleeping while something records.
pub fn recording(running: bool) {
    let mut guard = DESKTOP.lock().expect("desktop");
    if let Some(r) = guard.as_mut().and_then(|d| d.recording.as_mut()) {
        if let Err(error) = r.keep_awake(running) {
            tracing::warn!(%error, "system request");
        }
    }
}

/// Phase 25: the PC woken at a moment (seconds since 1970) for a recording, or at none.
pub fn wake_at(at: Option<i64>) {
    let guard = DESKTOP.lock().expect("desktop");
    if let Some(alarm) = guard.as_ref().and_then(|d| d.alarm.as_ref()) {
        match alarm.set(at) {
            Ok(()) => tracing::debug!(?at, "the next recording"),
            Err(error) => tracing::warn!(%error, "this PC is not woken for the next recording"),
        }
    }
}

/// The screen's height in pixels: a picture taller than that is work nobody sees.
pub fn screen_height(app: &AppHandle) -> Option<u32> {
    let window = app.get_webview_window("main")?;
    let monitor = window.current_monitor().ok().flatten()?;
    Some(monitor.size().height)
}

/// The downloads, as the taskbar button's bar.
pub fn downloads(app: &AppHandle, items: &[progress::Item]) {
    let mut guard = DESKTOP.lock().expect("desktop");
    let Some(d) = guard.as_mut() else {
        return;
    };
    let bar = progress::bar(items);
    // Appendix F, I50: the tray's tooltip, while the window is hidden and downloads carry on.
    let fraction = match bar {
        progress::Bar::Normal(f) | progress::Bar::Paused(f) | progress::Bar::Error(f) => Some(f),
        progress::Bar::None | progress::Bar::Indeterminate => None,
    };
    let downloading = items
        .iter()
        .filter(|i| i.state == progress::State::Downloading)
        .count();
    crate::commands::closing::tray_progress(downloading, fraction);
    if d.bar != Some(bar) {
        d.bar = Some(bar);
        let _ = app.run_on_main_thread(move || win::taskbar::progress(bar));
    }
}

/// What is playing, for the media keys' flyout: the window's title, and the catalogue's year, series, numbers and
/// poster when it is a catalogue title.
#[tauri::command]
#[specta::specta]
pub async fn now_playing(
    state: State<'_, AppState>,
    title: String,
    media_item_id: Option<i32>,
) -> Result<(), String> {
    let mut playing = media::NowPlaying {
        title,
        ..Default::default()
    };
    let mut art = None;
    let mut episode = false;
    if let (Some(id), Some(db)) = (media_item_id, state.db()) {
        let media_repo = MediaRepository::new(&db);
        if let Ok(Some(item)) = media_repo.by_id(i64::from(id)).await {
            playing.year = item.release_year.map(|y| y as i32);
            if item.kind == MediaKind::Episode {
                episode = true;
                playing.title = item.primary_title.clone();
                if let Ok(Some((series, Some(season), Some(number)))) =
                    EpisodeRepository::new(&db).placement(item.id).await
                {
                    playing.episode = Some((season as u32, number as u32));
                    playing.series = media_repo
                        .by_id(series)
                        .await
                        .ok()
                        .flatten()
                        .map(|s| s.primary_title);
                }
            }
        }
        art = crate::commands::artwork::poster(state.clone(), id)
            .await
            .ok()
            .flatten()
            .and_then(|url| sinephile_artwork::posters::data_url_bytes(&url));
    }
    let display = media::display(&playing);
    let controls = DESKTOP
        .lock()
        .expect("desktop")
        .as_ref()
        .and_then(|d| d.media.clone());
    if let Some(controls) = controls {
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = controls.show(&display, art.as_deref(), episode) {
                tracing::warn!(%error, "media flyout");
            }
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The taskbar button's jump list from Continue watching (Phase 21), set on the main thread, which owns COM. Run
/// when the library opens and whenever a viewing ends.
pub async fn refresh_jump_list(app: AppHandle) {
    use sinephile_desktop::jump;
    let state = app.state::<AppState>();
    let Some(db) = state.db() else {
        return;
    };
    let Ok(me) = state.profile().await else {
        return;
    };
    let Ok(picked) = sinephile_taste::continuing::continuing(&db, me, jump::MAX_WATCHING).await
    else {
        return;
    };
    let media_repo = MediaRepository::new(&db);
    let mut watching = Vec::new();
    for c in picked {
        if let Ok(Some(item)) = media_repo.by_id(c.card).await {
            let title = match &c.note {
                Some(note) => format!("{} · {note}", item.primary_title),
                None => item.primary_title,
            };
            watching.push(jump::Watching {
                media_item_id: c.card,
                title,
            });
        }
    }
    let entries = jump::continue_watching(&watching);
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let _ = app.run_on_main_thread(move || {
        if let Err(error) = win::set_jump_list(&exe, &entries, &jump::tasks()) {
            tracing::warn!(%error, "jump list");
        }
    });
}

/// A Windows notification (`toast` XML), only when the window is not in front: in front, the page's own notice is
/// enough. On the main thread, which owns COM.
pub fn notify_if_away(app: &AppHandle, xml: String) {
    let away = app
        .get_webview_window("main")
        .and_then(|w| w.is_focused().ok())
        .is_none_or(|focused| !focused);
    if !away {
        return;
    }
    let _ = app.run_on_main_thread(move || {
        if let Err(error) = win::notify(sinephile_desktop::toast::APP_ID, &xml) {
            tracing::warn!(%error, "notification");
        }
    });
}

/// Whether to start in TV mode (Appendix F, I63): asked with `--tv`, or a controller is connected at launch.
#[tauri::command]
#[specta::specta]
pub fn start_in_tv() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    sinephile_shell::args::wants_tv(&args) || win::controller_connected()
}
