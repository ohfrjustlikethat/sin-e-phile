//! Importing a viewing history (SPEC.md Phase 14). **Thin**: reading and matching are
//! `sinephile_imports`'; this asks for the file and records it for the profile watching.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _, State};

use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct UnmatchedView {
    pub title: String,
    pub year: Option<i32>,
    pub why: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ImportView {
    /// "Letterboxd" | "Trakt" | "IMDb" | "MyAnimeList" | "Netflix" | "Kodi"
    pub from: String,
    pub entries: u32,
    pub matched: u32,
    pub ratings: u32,
    pub watches: u32,
    pub watchlist: u32,
    /// Works read, or read further.
    pub read: u32,
    /// What could not be placed, in words (the first hundred).
    pub unmatched: Vec<UnmatchedView>,
    pub unmatched_total: u32,
}

/// Windows' file picker for an export. `None` when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn pick_import_file(app: AppHandle) -> Result<Option<String>, String> {
    let owner = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize);
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::spawn(move || {
            crate::commands::library::picker::file(
                owner,
                "Choose your Letterboxd, Trakt, IMDb, MyAnimeList, Netflix or Kodi export",
                None,
            )
        })
        .join()
        .unwrap_or(None)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Read an export and record it for the profile watching.
#[tauri::command]
#[specta::specta]
pub async fn import_history(
    state: State<'_, AppState>,
    path: String,
) -> Result<ImportView, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    let p = std::path::PathBuf::from(&path);
    let (format, entries) =
        tauri::async_runtime::spawn_blocking(move || sinephile_imports::read(&p))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
    record(&db, profile, format, &entries).await
}

/// Record what an export (or a server) held for the profile, and say what happened.
async fn record(
    db: &sinephile_persistence::Db,
    profile: i64,
    format: sinephile_imports::Format,
    entries: &[sinephile_imports::Entry],
) -> Result<ImportView, String> {
    let now = sinephile_downloads::now_iso()
        .replace('T', " ")
        .replace('Z', "");
    let s = sinephile_imports::import(db, profile, entries, &now)
        .await
        .map_err(|e| e.to_string())?;
    Ok(ImportView {
        from: format.name().into(),
        entries: s.entries as u32,
        matched: s.matched as u32,
        ratings: s.ratings as u32,
        watches: s.watches as u32,
        watchlist: s.watchlist as u32,
        read: s.read as u32,
        unmatched_total: s.unmatched.len() as u32,
        unmatched: s
            .unmatched
            .into_iter()
            .take(100)
            .map(|u| UnmatchedView {
                title: u.title,
                year: u.year.map(|y| y as i32),
                why: u.why,
            })
            .collect(),
    })
}

/// Write this profile's history for another service (Phase 20, 20.3): `format` "letterboxd" (a `.zip` Letterboxd
/// imports) or "myanimelist" (MyAnimeList's XML, which AniList imports too), into a folder Windows' picker asks for.
/// The file written, or `None` when the picker was cancelled.
#[tauri::command]
#[specta::specta]
pub async fn export_history(
    app: AppHandle,
    state: State<'_, AppState>,
    format: String,
) -> Result<Option<String>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    let owner = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize);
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
    let day = sinephile_downloads::now_iso()
        .chars()
        .take(10)
        .collect::<String>();
    let folder = std::path::PathBuf::from(folder);
    let path = match format.as_str() {
        "letterboxd" => {
            let files = sinephile_imports::letterboxd::export(&db, profile)
                .await
                .map_err(|e| e.to_string())?;
            let path = folder.join(format!("sin-e-phile-letterboxd-{day}.zip"));
            sinephile_imports::letterboxd::write_zip(&path, &files).map_err(|e| e.to_string())?;
            path
        }
        "myanimelist" => {
            let xml = sinephile_imports::mal::export(&db, profile)
                .await
                .map_err(|e| e.to_string())?;
            let path = folder.join(format!("sin-e-phile-myanimelist-{day}.xml"));
            std::fs::write(&path, xml).map_err(|e| e.to_string())?;
            path
        }
        other => return Err(format!("{other} is not an export the app writes")),
    };
    Ok(Some(path.display().to_string()))
}

/// Show a file the app wrote (an export) in Explorer.
#[tauri::command]
#[specta::specta]
pub async fn show_export(path: String) -> Result<(), String> {
    crate::shell::show_in_explorer(std::path::Path::new(&path))
}

/// Watched state from the person's own Jellyfin server (Phase 20, I60): its address, an API key made in its Dashboard,
/// and whose history (the only user when left empty). The key is used for this import and not kept.
#[tauri::command]
#[specta::specta]
pub async fn import_jellyfin(
    state: State<'_, AppState>,
    server: String,
    key: String,
    user: Option<String>,
) -> Result<ImportView, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let profile = state.profile().await?;
    // The address is the person's, as an add-on's is: the transport for addresses the app did not choose.
    let entries = sinephile_imports::jellyfin::read(
        state.untrusted_http.as_ref(),
        &server,
        &key,
        user.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())?;
    record(&db, profile, sinephile_imports::Format::Jellyfin, &entries).await
}
