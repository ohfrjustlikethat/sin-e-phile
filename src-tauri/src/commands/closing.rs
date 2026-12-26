//! Appendix F, I50: closing the window while downloads run. The decision is `sinephile_downloads::closing`; this is
//! the window's close, the question to the frontend, and the tray that keeps downloading, and recording (Phase 25).

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};

use sinephile_downloads::closing::{closing, running, tray_line, Closing, OnClose, Work};
use sinephile_persistence::repositories::{DownloadRepository, ProfileRepository};

use crate::state::AppState;

/// Settings, Downloads: what closing the window does while downloads run ("ask", "tray" or "quit").
pub const ON_CLOSE: &str = "downloads.on_close";

/// The tray icon, while the window is hidden and downloads carry on.
static TRAY: Mutex<Option<TrayIcon>> = Mutex::new(None);
/// What its tooltip says goes on, and how far the downloads are.
static GOES_ON: Mutex<(Work, Option<f64>)> = Mutex::new((
    Work {
        downloads: 0,
        recordings: 0,
    },
    None,
));

async fn choice(app: &AppHandle) -> OnClose {
    let Some(db) = app.state::<AppState>().db() else {
        return OnClose::Ask;
    };
    OnClose::parse(
        ProfileRepository::new(&db)
            .setting(ON_CLOSE)
            .await
            .ok()
            .flatten()
            .as_deref(),
    )
}

async fn running_now(app: &AppHandle) -> Work {
    let Some(db) = app.state::<AppState>().db() else {
        return Work::default();
    };
    let open = DownloadRepository::new(&db).open().await;
    Work {
        downloads: running(&open.unwrap_or_default()),
        recordings: super::live::recordings_due(&db).await,
    }
}

/// What the page asks about before the app closes.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct StillRunning {
    pub downloads: i32,
    pub recordings: i32,
}

/// The window asked to close, or the pad's system menu chose Exit: quit, ask, or go to the tray.
pub fn request_quit(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let work = running_now(&app).await;
        match closing(work, choice(&app).await) {
            Closing::Quit => app.exit(0),
            Closing::Ask(work) => {
                // The window may be minimised; the question must be seen.
                show(&app);
                let asked = StillRunning {
                    downloads: work.downloads as i32,
                    recordings: work.recordings as i32,
                };
                let _ = app.emit("quit-asked", asked);
            }
            Closing::Tray => to_tray(&app),
        }
    });
}

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Back from the tray: the window, and no tray icon.
fn from_tray(app: &AppHandle) {
    show(app);
    if let Ok(mut t) = TRAY.lock() {
        t.take();
    }
}

/// Hide the window and keep downloading, with a tray icon to come back by or quit from.
fn to_tray(app: &AppHandle) {
    let made = (|| -> tauri::Result<TrayIcon> {
        let open = MenuItem::with_id(app, "open", "Open sin·e·phile", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, "quit", "Quit and stop everything", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&open, &quit])?;
        let mut tray = TrayIconBuilder::with_id("downloads")
            .tooltip(tooltip())
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| match event.id().as_ref() {
                "open" => from_tray(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    from_tray(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            tray = tray.icon(icon.clone());
        }
        tray.build(app)
    })();
    match made {
        Ok(tray) => {
            if let Ok(mut t) = TRAY.lock() {
                *t = Some(tray);
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.hide();
            }
        }
        // Without a tray icon there would be no way back: stay open rather than vanish.
        Err(error) => tracing::warn!(%error, "no tray icon; the window stays"),
    }
}

/// The tray's tooltip, from the downloads loop: how many and how far.
pub fn tray_progress(downloads: usize, fraction: Option<f64>) {
    {
        let mut on = GOES_ON.lock().expect("goes on");
        on.0.downloads = downloads;
        on.1 = fraction;
    }
    retell();
}

/// The same, from the recordings loop: how many are running or due.
pub fn tray_recordings(recordings: usize) {
    GOES_ON.lock().expect("goes on").0.recordings = recordings;
    retell();
}

fn tooltip() -> String {
    let on = GOES_ON.lock().expect("goes on");
    tray_line(on.0, on.1)
}

fn retell() {
    if let Ok(t) = TRAY.lock() {
        if let Some(tray) = t.as_ref() {
            let _ = tray.set_tooltip(Some(tooltip()));
        }
    }
}

/// The answer to "quit-asked": "quit", "tray" or "cancel"; `remember` makes quit or tray the choice every time.
#[tauri::command]
#[specta::specta]
pub async fn quit_choice(
    app: AppHandle,
    state: State<'_, AppState>,
    choice: String,
    remember: bool,
) -> Result<(), String> {
    let picked = OnClose::parse(Some(&choice));
    if remember && choice != "cancel" {
        let db = state.db().ok_or("the library is still opening")?;
        ProfileRepository::new(&db)
            .set_setting(ON_CLOSE, picked.as_str())
            .await
            .map_err(|e| e.to_string())?;
    }
    match choice.as_str() {
        "quit" => app.exit(0),
        "tray" => to_tray(&app),
        _ => {}
    }
    Ok(())
}

/// Settings, Downloads: what closing does while downloads run, from now on.
#[tauri::command]
#[specta::specta]
pub async fn set_on_close(state: State<'_, AppState>, choice: String) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    ProfileRepository::new(&db)
        .set_setting(ON_CLOSE, OnClose::parse(Some(&choice)).as_str())
        .await
        .map_err(|e| e.to_string())
}

/// What closing does now, for Settings, Downloads.
#[tauri::command]
#[specta::specta]
pub async fn on_close(app: AppHandle) -> Result<String, String> {
    Ok(choice(&app).await.as_str().to_string())
}
