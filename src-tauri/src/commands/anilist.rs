//! AniList for what is read (Phase 26, ADR-0067): signing in with the person's own app, how the last sync went, Sync now,
//! and choosing a rating's other value. **Thin**: everything is `sinephile_sync::anilist`'s; this runs it off the
//! commands' path.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use sinephile_persistence::repositories::{
    CredentialRepository, ProfileRepository, SyncRepository, WorkRepository,
};
use sinephile_sync::anilist::{self, SERVICE};

use super::sync::ConflictView;
use crate::state::AppState;

/// Between questions: AniList takes thirty a minute from one address, and the airing times ask too.
const PAUSE: Duration = Duration::from_millis(2_200);
/// After the last page of something, before AniList is told: the next part may be finished as quickly.
const SOON: Duration = Duration::from_secs(20);

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Settings, Sync: everything the person sees of AniList for the profile here.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct AniListStatus {
    pub client_id: Option<String>,
    /// Where their app comes back to: what to give AniList when making it.
    pub comes_back_to: String,
    pub signed_in: bool,
    pub name: Option<String>,
    pub synced_at: Option<String>,
    /// The last sync's report, as JSON.
    pub moved: Option<String>,
    pub conflicts: Vec<ConflictView>,
    /// Read here, and AniList does not seem to have them.
    pub unplaced: Vec<String>,
    pub last_error: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn anilist_status(state: State<'_, AppState>) -> Result<AniListStatus, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let repo = SyncRepository::new(&db);
    let kept = repo.state(me, SERVICE).await.map_err(text)?;
    let conflicts = repo.conflicts(me, SERVICE).await.map_err(text)?;
    let ids: Vec<i64> = conflicts.iter().map(|c| c.media_item_id).collect();
    let works = WorkRepository::new(&db).works(&ids).await.map_err(text)?;
    let title = |id: i64| works.iter().find(|w| w.id == id).map(|w| w.title.clone());
    Ok(AniListStatus {
        client_id: anilist::client_id(&db, me).await.map_err(text)?,
        comes_back_to: anilist::COMES_BACK_TO.to_owned(),
        signed_in: anilist::token(&db, me).await.map_err(text)?.is_some(),
        name: CredentialRepository::new(&db)
            .get(me, anilist::NAME)
            .await
            .map_err(text)?
            .filter(|n| !n.is_empty()),
        synced_at: kept.synced_at,
        moved: kept.moved,
        conflicts: conflicts
            .into_iter()
            .map(|c| ConflictView {
                id: c.id as i32,
                title: title(c.media_item_id).unwrap_or_default(),
                kept: c.kept,
                other: c.other,
                other_at: c.other_at,
                other_side: c.other_side,
            })
            .collect(),
        unplaced: repo
            .unplaced(me, SERVICE)
            .await
            .map_err(text)?
            .into_iter()
            .map(|u| u.title)
            .collect(),
        last_error: kept.last_error,
    })
}

/// Keep the number of the person's own app, and open the page where they say yes to it.
#[tauri::command]
#[specta::specta]
pub async fn open_anilist_sign_in(
    state: State<'_, AppState>,
    client_id: String,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    anilist::set_client_id(&db, me, &client_id)
        .await
        .map_err(text)?;
    let id = anilist::client_id(&db, me)
        .await
        .map_err(text)?
        .ok_or("Give the client ID of your AniList app first.")?;
    crate::shell::open_in_browser(&anilist::sign_in_at(&id))
}

/// Sign in with the token AniList showed, and sync for the first time in the background.
#[tauri::command]
#[specta::specta]
pub async fn anilist_sign_in(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
) -> Result<AniListStatus, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    anilist::sign_in(&db, state.http.as_ref(), me, &token)
        .await
        .map_err(text)?;
    tauri::async_runtime::spawn(async move { run(&app, me).await });
    anilist_status(state).await
}

/// Sync the profile here now, and say what moved.
#[tauri::command]
#[specta::specta]
pub async fn anilist_sync_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AniListStatus, String> {
    run(&app, state.profile().await?).await;
    anilist_status(state).await
}

/// Sign out: the token is forgotten, and with `forget` what was synced is too, so signing in again is a first sync.
#[tauri::command]
#[specta::specta]
pub async fn anilist_sign_out(state: State<'_, AppState>, forget: bool) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    anilist::sign_out(&db, me).await.map_err(text)?;
    if forget {
        SyncRepository::new(&db)
            .forget(me, SERVICE)
            .await
            .map_err(text)?;
    }
    Ok(())
}

/// Settle a rating both sides changed: with the one not kept, or as it is.
#[tauri::command]
#[specta::specta]
pub async fn anilist_settle(
    app: AppHandle,
    state: State<'_, AppState>,
    conflict: i32,
    other: bool,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let repo = SyncRepository::new(&db);
    let c = repo
        .conflict(me, i64::from(conflict))
        .await
        .map_err(text)?
        .ok_or("that rating is not this profile's")?;
    if other {
        let halves: i64 = c.other.parse().map_err(|_| "not a rating")?;
        ProfileRepository::new(&db)
            .rate(me, c.media_item_id, Some(halves))
            .await
            .map_err(text)?;
    }
    repo.resolve_conflict(me, c.id).await.map_err(text)?;
    if other {
        tauri::async_runtime::spawn(async move { run(&app, me).await });
    }
    Ok(())
}

/// One sync of a profile, when it is signed in.
async fn run(app: &AppHandle, profile: i64) {
    let state = app.state::<AppState>();
    let Some(db) = state.db() else { return };
    if !matches!(anilist::token(&db, profile).await, Ok(Some(_))) {
        return;
    }
    match anilist::sync(&db, state.http.as_ref(), profile, now(), PAUSE).await {
        Ok(report) => {
            tracing::info!(?report, "anilist synced");
            if report.added + report.read_in + report.ratings_in + report.saved_in > 0 {
                super::reading::changed(app);
            }
        }
        Err(error) => tracing::info!(%error, "anilist sync stopped"),
    }
}

/// Something was read, or marked read: AniList is told in a while, once for however much is read by then.
pub(crate) fn soon(app: &AppHandle, profile: i64) {
    static WAITING: AtomicBool = AtomicBool::new(false);
    if WAITING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SOON).await;
        WAITING.store(false, Ordering::SeqCst);
        run(&app, profile).await;
    });
}

/// Every signed-in profile's sync, from the launch loop (hourly).
pub(crate) async fn sync_signed_in(app: &AppHandle) {
    let Some(db) = app.state::<AppState>().db() else {
        return;
    };
    let Ok(profiles) = ProfileRepository::new(&db).all().await else {
        return;
    };
    for p in profiles {
        run(app, p.id).await;
    }
}
