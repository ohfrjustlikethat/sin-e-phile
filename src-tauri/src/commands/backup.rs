//! Back up and restore (Phase 20, Appendix F, I58). **Thin**: the backup is `sinephile_persistence::backup`'s; this
//! keeps the launch's integrity check, the daily copy, and the file pickers.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _, State};

use sinephile_persistence::backup;

use crate::state::AppState;

/// What SQLite's check found at launch; empty when the database is sound, `None` before it has run.
static INTEGRITY: Mutex<Option<Vec<String>>> = Mutex::new(None);

fn now_iso() -> String {
    sinephile_downloads::now_iso()
}

/// The daily copies' folder: `backups` in the data folder.
fn folder(state: &AppState) -> Option<std::path::PathBuf> {
    state.data_dir().map(|d| d.join("backups"))
}

/// At launch: the database's check when a week has passed since the last (Appendix F, I65: it reads the whole file,
/// 27 s for the development catalogue), otherwise what the last one found; kept for System status. Never repairs or
/// restores by itself.
pub(crate) async fn check_at_launch(state: &AppState) {
    use sinephile_persistence::care;
    use sinephile_persistence::repositories::ProfileRepository;
    let Some(db) = state.db() else { return };
    let settings = ProfileRepository::new(&db);
    let now = now_iso();
    let last = settings.setting(care::CHECKED_AT).await.ok().flatten();
    let found = if care::check_due(last.as_deref(), &now) {
        let found = db
            .quick_check()
            .await
            .unwrap_or_else(|e| vec![e.to_string()]);
        let _ = settings.set_setting(care::CHECKED_AT, &now).await;
        let _ = settings
            .set_setting(care::CHECK_FOUND, &found.join("\n"))
            .await;
        tracing::info!(problems = found.len(), "database checked (weekly)");
        found
    } else {
        settings
            .setting(care::CHECK_FOUND)
            .await
            .ok()
            .flatten()
            .map(|s| {
                s.lines()
                    .filter(|l| !l.is_empty())
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default()
    };
    if !found.is_empty() {
        tracing::error!(?found, "the database failed its check");
    }
    if let Ok(mut i) = INTEGRITY.lock() {
        *i = Some(found);
    }
}

/// What SQLite chooses its indexes by, counted when that is due, or `now` because the catalogue has just grown a part. After
/// the build and the refresh, never beside them: they write.
pub(crate) async fn count_for_plans(state: &AppState, grown: bool) {
    use sinephile_persistence::care;
    use sinephile_persistence::repositories::ProfileRepository;
    let Some(db) = state.db() else { return };
    let (settings, now) = (ProfileRepository::new(&db), now_iso());
    let schema = db.schema_version().await.ok().flatten().unwrap_or(0);
    let last = settings.setting(care::COUNTED).await.ok().flatten();
    if !grown && !care::count_due(last.as_deref(), schema, &now) {
        return;
    }
    let started = std::time::Instant::now();
    match db.count_for_plans().await {
        Ok(()) => {
            let _ = settings
                .set_setting(care::COUNTED, &care::counted(schema, &now))
                .await;
            tracing::info!(
                ms = started.elapsed().as_millis() as u64,
                "the database counted for its plans"
            );
        }
        Err(error) => tracing::warn!(%error, "the database was not counted for its plans"),
    }
}

/// Today's copy, from the launch loop: once a day, the newest seven kept.
pub(crate) async fn daily(state: &AppState) {
    let (Some(db), Some(dir)) = (state.db(), folder(state)) else {
        return;
    };
    let now = now_iso();
    match backup::daily(&db, &dir, &now[..10], &now).await {
        Ok(Some(path)) => tracing::info!(path = %path.display(), "daily backup"),
        Ok(None) => {}
        Err(error) => tracing::warn!(%error, "the daily backup failed; tomorrow's tries again"),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct CopyView {
    pub day: String,
    pub bytes: f64,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct BackupsView {
    pub copies: Vec<CopyView>,
    /// What the launch's check found: empty when sound; `None` while it has not run.
    pub integrity: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RestoredView {
    pub profile: String,
    pub watches: i32,
    pub ratings: i32,
    pub watchlist: i32,
    pub lists: i32,
    pub unmatched: i32,
}

#[tauri::command]
#[specta::specta]
pub async fn backups(state: State<'_, AppState>) -> Result<BackupsView, String> {
    let copies = folder(&state)
        .map(|d| backup::copies(&d))
        .unwrap_or_default()
        .into_iter()
        .map(|(p, day, bytes)| CopyView {
            day,
            bytes: bytes as f64,
            path: p.display().to_string(),
        })
        .collect();
    Ok(BackupsView {
        copies,
        integrity: INTEGRITY.lock().ok().and_then(|i| i.clone()),
    })
}

fn owner(app: &AppHandle) -> Option<isize> {
    app.get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
}

/// Write a backup of every profile into a folder Windows' picker asks for. The file, or `None` when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn back_up_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let owner = owner(&app);
    let Some(folder) = tauri::async_runtime::spawn_blocking(move || {
        std::thread::spawn(move || crate::commands::library::picker::folder(owner))
            .join()
            .unwrap_or(None)
    })
    .await
    .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let now = now_iso();
    let path =
        std::path::PathBuf::from(folder).join(format!("{}{}.json", backup::PREFIX, &now[..10]));
    let b = backup::make(&db, &now).await.map_err(|e| e.to_string())?;
    backup::write(&path, &b).map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}

/// Restore a backup: `path` (a daily copy), or one Windows' picker asks for. Each profile by name, added to what is
/// here; nothing is removed. What each profile received, or an empty list when the picker was cancelled.
#[tauri::command]
#[specta::specta]
pub async fn restore_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    path: Option<String>,
) -> Result<Vec<RestoredView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let path = match path {
        Some(p) => p,
        None => {
            let owner = owner(&app);
            let picked = tauri::async_runtime::spawn_blocking(move || {
                std::thread::spawn(move || {
                    crate::commands::library::picker::file(
                        owner,
                        "Choose a sin-e-phile backup",
                        Some(("Backup", "*.json")),
                    )
                })
                .join()
                .unwrap_or(None)
            })
            .await
            .map_err(|e| e.to_string())?;
            match picked {
                Some(p) => p,
                None => return Ok(Vec::new()),
            }
        }
    };
    let b = backup::read(std::path::Path::new(&path))
        .map_err(|e| format!("That is not a backup this app can read: {e}"))?;
    let done = backup::restore(&db, &b).await.map_err(|e| e.to_string())?;
    Ok(done
        .into_iter()
        .map(|(profile, s)| RestoredView {
            profile,
            watches: s.watch_events as i32,
            ratings: s.ratings as i32,
            watchlist: s.watchlist as i32,
            lists: s.lists as i32,
            unmatched: s.unmatched.len() as i32,
        })
        .collect())
}
