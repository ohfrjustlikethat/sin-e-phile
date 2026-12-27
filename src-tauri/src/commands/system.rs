use crate::state::AppState;
use crate::tiers::{Capability, HardwareProfile, Tier};
use tauri::State;

/// The detected hardware profile and the tier in force.
///
/// Drives the Settings screen (§8: shown "in plain language. This is a nice UI
/// moment, not an apology").
#[tauri::command]
#[specta::specta]
pub fn get_hardware_profile(state: State<'_, AppState>) -> HardwareProfile {
    state.hardware_profile()
}

/// Override the detected tier, or clear the override with `None`.
///
/// §8 requires a manual override. Someone whose GPU is misdetected, or who wants
/// to see the Tier 0 experience, should not have to fight the app.
#[tauri::command]
#[specta::specta]
pub fn set_tier_override(state: State<'_, AppState>, tier: Option<Tier>) -> HardwareProfile {
    state.set_tier_override(tier)
}

/// Whether a capability is available under the effective tier.
///
/// The ONLY way a feature may ask about hardware (§8).
#[tauri::command]
#[specta::specta]
pub fn has_capability(state: State<'_, AppState>, capability: Capability) -> bool {
    state.effective_tier().allows(capability)
}

/// Where portable data lives, for the Settings screen to show honestly.
/// An interface error, written to the log in every build (Phase 16: the author saw "something broke in the
/// interface" and the error itself went only to the page's console, so nothing could be read afterwards).
#[tauri::command]
#[specta::specta]
pub fn log_ui_error(message: String, stack: Option<String>) {
    let cut = |s: &str| s.chars().take(4000).collect::<String>();
    tracing::error!(message = %cut(&message), stack = %cut(stack.as_deref().unwrap_or("")), "interface error");
}

/// What System status checks beyond the other commands (Appendix F, I54).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct SystemTools {
    /// FFprobe's version; `None` when it is not on the PATH.
    pub ffprobe: Option<String>,
    /// libmpv is where the player looks for it.
    pub libmpv: bool,
    /// Free space on the drive the data is on, in bytes.
    pub free_bytes: Option<f64>,
}

#[tauri::command]
#[specta::specta]
pub async fn system_tools(state: State<'_, AppState>) -> Result<SystemTools, String> {
    let dir = state.data_dir();
    tokio::task::spawn_blocking(move || SystemTools {
        ffprobe: sinephile_library::probe::ffprobe_version(),
        libmpv: sinephile_player::dll_path().is_file(),
        free_bytes: dir
            .as_deref()
            .and_then(sinephile_downloads::measure::free_space)
            .map(|b| b as f64),
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn get_data_dir() -> String {
    crate::logging::data_dir().to_string_lossy().into_owned()
}

/// Deliberately panic, to prove the crash handler works.
///
/// Phase 1 exit criterion: "a deliberately-triggered panic writes a crash log and
/// shows a graceful error screen." An exit criterion that cannot be exercised is
/// not evidence, so the trigger ships — in debug builds only.
#[tauri::command]
#[specta::specta]
pub fn debug_trigger_panic() {
    #[cfg(debug_assertions)]
    panic!("deliberate panic from debug_trigger_panic (Phase 1 exit criterion)");
}

/// The frontend has painted. Reveal the window and record cold start.
///
/// This is what makes Phase 1's "< 2 s to interactive" a real measurement rather
/// than a measurement of window creation.
#[tauri::command]
#[specta::specta]
pub fn frontend_ready(window: tauri::Window) -> u32 {
    let elapsed_ms = crate::PROCESS_START
        .get()
        .map(|t| t.elapsed().as_millis().min(u32::MAX as u128) as u32)
        .unwrap_or(0);

    tracing::info!(
        cold_start_ms = elapsed_ms,
        memory_mb = sinephile_desktop::win::private_mb() as u32,
        "frontend interactive"
    );
    let _ = window.show();
    if crate::commands::shell::start_minimized() {
        // Started with Windows (ADR-0060): on the taskbar, not in the way.
        let _ = window.minimize();
    } else {
        let _ = window.set_focus();
    }
    elapsed_ms
}

/// Answered once the library is open, as every command but a few is (`sinephile_desktop::held`): while there is no answer
/// the page says it is being got ready, and an error is why it cannot be opened.
#[tauri::command]
#[specta::specta]
pub fn library_open(state: tauri::State<'_, crate::state::AppState>) -> Result<(), String> {
    match (state.db(), state.unopened()) {
        (None, Some(why)) => Err(why),
        _ => Ok(()),
    }
}

/// Phase 22: Home's rails have painted with their titles, the first time this run: §2.3's "cold start to interactive
/// home screen", logged as `home_interactive_ms` beside `cold_start_ms` (the first painted frame). The page calls it
/// once; later calls log nothing.
#[tauri::command]
#[specta::specta]
pub fn home_ready() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let elapsed_ms = crate::PROCESS_START
            .get()
            .map(|t| t.elapsed().as_millis().min(u32::MAX as u128) as u32)
            .unwrap_or(0);
        tracing::info!(
            home_interactive_ms = elapsed_ms,
            memory_mb = sinephile_desktop::win::private_mb() as u32,
            "home interactive"
        );
    });
}

/// The official pages where a viewer signs up for their own keys (Phase 16's first run,
/// ADR-0013, ADR-0027). The page names one; it never passes an address, so nothing else
/// can be opened this way.
fn sign_up_page(which: &str) -> Option<&'static str> {
    match which {
        "opensubtitles" => Some("https://www.opensubtitles.com/en/consumers"),
        "tmdb" => Some("https://www.themoviedb.org/settings/api"),
        "anilist" => Some("https://anilist.co/settings/developer"),
        _ => None,
    }
}

/// Open one of `sign_up_page`'s pages in the default browser.
#[tauri::command]
#[specta::specta]
pub fn open_sign_up(which: String) -> Result<(), String> {
    let url = sign_up_page(&which).ok_or("no such page")?;
    std::process::Command::new("explorer")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Appendix F, I64: the pad's system menu. `exit` closes the app; `sleep` puts the PC to sleep; `shutdown` shuts it
/// down, after the menu's own confirmation.
#[tauri::command]
#[specta::specta]
pub async fn system_power(app: tauri::AppHandle, action: String) -> Result<(), String> {
    match action.as_str() {
        // As closing the window does: downloads running are asked about first (Appendix F, I50).
        "exit" => {
            crate::commands::closing::request_quit(app);
            Ok(())
        }
        // Returns when the PC wakes.
        "sleep" => tauri::async_runtime::spawn_blocking(sinephile_desktop::win::sleep)
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.message()),
        "shutdown" => sinephile_desktop::win::shut_down().map_err(|e| e.message()),
        other => Err(format!("there is no {other} in the system menu")),
    }
}
