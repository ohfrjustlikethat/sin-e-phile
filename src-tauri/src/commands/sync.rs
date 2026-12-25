//! Trakt (Phase 20, 20.4; ADR-0059): sign-in with the person's own client id by the device flow, the sync's state for
//! Settings, Sync now, signing out, choosing a conflict's other value, and scrobbling. **Thin**: everything is
//! `sinephile_sync`'s; this holds the device code between polls and runs the sync off the command's path.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::State;

use sinephile_persistence::repositories::{
    CredentialRepository, MediaRepository, ProfileRepository, SyncRepository,
};
use sinephile_sync::auth::{self, Poll};
use sinephile_sync::scrobble::{scrobble, Moment};
use sinephile_sync::SERVICE;

use crate::state::AppState;

/// The device code each profile is waiting on, between the code shown and the person approving it.
static WAITING: Mutex<Option<HashMap<i64, String>>> = Mutex::new(None);

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ConflictView {
    pub id: i32,
    pub title: String,
    pub kept: String,
    pub other: String,
    pub other_at: String,
    /// "here" or "service": where the value not kept came from.
    pub other_side: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct UnplacedView {
    pub title: String,
    pub year: Option<i32>,
    pub kind: String,
}

/// Settings, Sync: everything the person sees of Trakt for the profile watching.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct TraktStatus {
    pub client_id: Option<String>,
    pub signed_in: bool,
    pub synced_at: Option<String>,
    /// The last sync's report, as JSON (what moved in and out).
    pub moved: Option<String>,
    pub queued: i32,
    pub conflicts: Vec<ConflictView>,
    pub unplaced: Vec<UnplacedView>,
    pub last_error: Option<String>,
}

/// What signing in shows: the code to type and where.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct DeviceCodeView {
    pub user_code: String,
    pub verification_url: String,
    pub expires_in: i32,
    pub interval: i32,
}

#[tauri::command]
#[specta::specta]
pub async fn trakt_status(state: State<'_, AppState>) -> Result<TraktStatus, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let repo = SyncRepository::new(&db);
    let st = repo.state(me, SERVICE).await.map_err(|e| e.to_string())?;
    let media = MediaRepository::new(&db);
    let mut conflicts = Vec::new();
    for c in repo
        .conflicts(me, SERVICE)
        .await
        .map_err(|e| e.to_string())?
    {
        let title = media
            .by_id(c.media_item_id)
            .await
            .map_err(|e| e.to_string())?
            .map(|m| m.primary_title)
            .unwrap_or_default();
        conflicts.push(ConflictView {
            id: c.id as i32,
            title,
            kept: c.kept,
            other: c.other,
            other_at: c.other_at,
            other_side: c.other_side,
        });
    }
    Ok(TraktStatus {
        client_id: auth::client_id(&db, me).await.map_err(|e| e.to_string())?,
        signed_in: auth::load(&db, me)
            .await
            .map_err(|e| e.to_string())?
            .is_some(),
        synced_at: st.synced_at,
        moved: st.moved,
        queued: repo
            .queue(me, SERVICE)
            .await
            .map_err(|e| e.to_string())?
            .len() as i32,
        conflicts,
        unplaced: repo
            .unplaced(me, SERVICE)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|u| UnplacedView {
                title: u.title,
                year: u.year.map(|y| y as i32),
                kind: u.kind,
            })
            .collect(),
        last_error: st.last_error,
    })
}

/// The person's own Trakt client id (their Development app's); empty clears it.
#[tauri::command]
#[specta::specta]
pub async fn set_trakt_client_id(
    state: State<'_, AppState>,
    client_id: String,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    CredentialRepository::new(&db)
        .set(me, auth::CLIENT_ID, client_id.trim())
        .await
        .map_err(|e| e.to_string())
}

/// Start signing in: Trakt's code for the person to approve on its activation page.
#[tauri::command]
#[specta::specta]
pub async fn trakt_sign_in(state: State<'_, AppState>) -> Result<DeviceCodeView, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let client_id = auth::client_id(&db, me)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Paste your Trakt app's client id first.")?;
    let code = auth::device_code(state.http.as_ref(), &client_id)
        .await
        .map_err(|e| e.to_string())?;
    WAITING
        .lock()
        .map_err(|e| e.to_string())?
        .get_or_insert_with(HashMap::new)
        .insert(me, code.device_code.clone());
    Ok(DeviceCodeView {
        user_code: code.user_code,
        verification_url: code.verification_url,
        expires_in: code.expires_in as i32,
        interval: code.interval as i32,
    })
}

/// Whether the person has approved the code: "pending", "slow_down", "denied", "expired" or "signed_in". Signed in,
/// the tokens are kept and a first sync starts in the background.
#[tauri::command]
#[specta::specta]
pub async fn trakt_poll(state: State<'_, AppState>) -> Result<String, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let client_id = auth::client_id(&db, me)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("no client id")?;
    let Some(code) = WAITING
        .lock()
        .map_err(|e| e.to_string())?
        .as_ref()
        .and_then(|w| w.get(&me).cloned())
    else {
        return Ok("expired".into());
    };
    let polled = auth::poll(state.http.as_ref(), &client_id, &code)
        .await
        .map_err(|e| e.to_string())?;
    Ok(match polled {
        Poll::Pending => "pending".into(),
        Poll::SlowDown => "slow_down".into(),
        Poll::Denied | Poll::Expired => {
            if let Ok(mut w) = WAITING.lock() {
                w.get_or_insert_with(HashMap::new).remove(&me);
            }
            if polled == Poll::Denied {
                "denied"
            } else {
                "expired"
            }
            .into()
        }
        Poll::Token(tokens) => {
            auth::save(&db, me, &tokens)
                .await
                .map_err(|e| e.to_string())?;
            if let Ok(mut w) = WAITING.lock() {
                w.get_or_insert_with(HashMap::new).remove(&me);
            }
            run_in_background(&state, me);
            "signed_in".into()
        }
    })
}

/// Sync the profile watching now, and say what moved (off the app's way: other commands go on meanwhile).
#[tauri::command]
#[specta::specta]
pub async fn trakt_sync_now(state: State<'_, AppState>) -> Result<TraktStatus, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let http = state.http.clone();
    let _ = sinephile_sync::sync(&db, http.as_ref(), me, now(), Duration::from_secs(1)).await;
    trakt_status(state).await
}

/// Sign out of Trakt: the token is revoked and forgotten; with `forget`, what this profile synced is forgotten too,
/// so signing in again starts as a first sync.
#[tauri::command]
#[specta::specta]
pub async fn trakt_sign_out(state: State<'_, AppState>, forget: bool) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    if let (Some(cid), Some(tokens)) = (
        auth::client_id(&db, me).await.map_err(|e| e.to_string())?,
        auth::load(&db, me).await.map_err(|e| e.to_string())?,
    ) {
        auth::revoke(state.http.as_ref(), &cid, &tokens.access_token).await;
    }
    auth::forget(&db, me).await.map_err(|e| e.to_string())?;
    if forget {
        SyncRepository::new(&db)
            .forget(me, SERVICE)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Use the value not kept in a conflict instead (rule 4): it becomes this profile's rating now, so the next sync
/// sends it to Trakt as the newer.
#[tauri::command]
#[specta::specta]
pub async fn trakt_use_other(state: State<'_, AppState>, conflict: i32) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let repo = SyncRepository::new(&db);
    let c = repo
        .conflict(me, i64::from(conflict))
        .await
        .map_err(|e| e.to_string())?
        .ok_or("that conflict is not this profile's")?;
    let halves: i64 = c.other.parse().map_err(|_| "not a rating")?;
    ProfileRepository::new(&db)
        .rate(me, c.media_item_id, Some(halves))
        .await
        .map_err(|e| e.to_string())?;
    repo.resolve_conflict(me, c.id)
        .await
        .map_err(|e| e.to_string())?;
    run_in_background(&state, me);
    Ok(())
}

/// Keep the value Trakt's sync kept, and stop offering the other.
#[tauri::command]
#[specta::specta]
pub async fn trakt_keep(state: State<'_, AppState>, conflict: i32) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    SyncRepository::new(&db)
        .resolve_conflict(me, i64::from(conflict))
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The player's moment for Trakt: "start" (or resumed) or "pause", at `progress` percent. Fire and forget: a
/// failure is logged, never shown, and never waits on the player.
#[tauri::command]
#[specta::specta]
pub async fn trakt_scrobble(
    state: State<'_, AppState>,
    id: i32,
    progress: f64,
    moment: String,
) -> Result<(), String> {
    let Some(db) = state.db() else { return Ok(()) };
    let me = state.profile().await?;
    if crate::commands::profiles::is_private(me) {
        return Ok(());
    }
    let http = state.http.clone();
    let moment = if moment == "pause" {
        Moment::Pause
    } else {
        Moment::Start
    };
    tauri::async_runtime::spawn(async move {
        if let Err(error) = scrobble(
            &db,
            http.as_ref(),
            me,
            i64::from(id),
            progress,
            moment,
            None,
            now(),
        )
        .await
        {
            tracing::info!(%error, "trakt scrobble not sent");
        }
    });
    Ok(())
}

/// The stop, from `end_viewing`: `counted` is the start of the watch the app recorded when it counted the viewing.
pub(crate) fn scrobble_stop(
    state: &AppState,
    profile: i64,
    id: i64,
    progress: f64,
    counted: Option<String>,
) {
    let (Some(db), http) = (state.db(), state.http.clone()) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        match scrobble(
            &db,
            http.as_ref(),
            profile,
            id,
            progress,
            Moment::Stop,
            counted.as_deref(),
            now(),
        )
        .await
        {
            Ok(Some(a)) => {
                if let Some(d) = a.disagreement {
                    tracing::info!(disagreement = %d, "trakt scrobble");
                }
            }
            Ok(None) => {}
            Err(error) => tracing::info!(%error, "trakt scrobble stop not sent"),
        }
    });
}

/// A sync of one profile off every command's path (rule 8).
pub(crate) fn run_in_background(state: &AppState, profile: i64) {
    let (Some(db), http) = (state.db(), state.http.clone()) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        match sinephile_sync::sync(&db, http.as_ref(), profile, now(), Duration::from_secs(1)).await
        {
            Ok(report) => tracing::info!(?report, "trakt synced"),
            Err(error) => tracing::info!(%error, "trakt sync stopped"),
        }
    });
}

/// Every signed-in profile's sync, from the launch loop (hourly).
pub(crate) async fn sync_signed_in(state: &AppState) {
    let Some(db) = state.db() else { return };
    let Ok(profiles) = ProfileRepository::new(&db).all().await else {
        return;
    };
    for p in profiles {
        if auth::load(&db, p.id).await.ok().flatten().is_some() {
            let _ = sinephile_sync::sync(
                &db,
                state.http.as_ref(),
                p.id,
                now(),
                Duration::from_secs(1),
            )
            .await;
        }
    }
}
