//! The catalogue keeping itself current (SPEC.md Phase 16, ADR-0030 made automatic).
//! **Thin**: what a refresh does is `sinephile_catalogue::freshness::refresh`; this runs it
//! on a timer, says when it last ran, and lets Settings ask for one now.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use sinephile_metadata_api::tmdb::{Tmdb, TmdbError};
use sinephile_metadata_api::Transport;
use sinephile_persistence::repositories::{
    CredentialRepository, EpisodeRepository, MediaRepository, ProfileRepository, TmdbAccess,
};

use crate::state::AppState;

/// One refresh at a time: the timer's and "refresh now" never overlap.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// What stage A is doing while the first run's catalogue is built ("Building search").
static BUILDING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// A refresh is running on a catalogue that is not ready yet: the first run's build.
/// Library scans wait for it (there is nothing to identify against, and they would fight
/// it for the database); it scans every folder when it ends, however it ends.
static FIRST_BUILD: AtomicBool = AtomicBool::new(false);

/// Whether the first run's catalogue is being built right now.
pub fn first_build_running() -> bool {
    FIRST_BUILD.load(Ordering::SeqCst)
}

/// How often the publisher is asked. Each ask is one HEAD request; the download happens
/// only when IMDb has republished, which it does about once a day.
const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);
/// How often a followed anime's next airing is asked of AniList.
const AIRING_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct CatalogueStatus {
    /// When the last refresh that did something finished (UTC, ISO 8601).
    pub refreshed_at: Option<String>,
    pub titles_added: Option<i32>,
    pub episodes_added: Option<i32>,
    pub running: bool,
    /// Search and identification can work: titles loaded and the first run's stage A
    /// done (Phase 16). Until then onboarding shows `building`, and Home waits.
    pub ready: bool,
    /// While the first run's catalogue is built: what it is doing ("Building search"),
    /// and how far the whole build has come, 0 to 100.
    pub building: Option<String>,
    pub percent: i32,
}

#[tauri::command]
#[specta::specta]
pub async fn catalogue_status(state: State<'_, AppState>) -> Result<CatalogueStatus, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let raw = ProfileRepository::new(&db)
        .setting(sinephile_catalogue::freshness::LAST_REFRESH)
        .await
        .map_err(|e| e.to_string())?;
    let ready = sinephile_catalogue::bootstrap::ready(&db)
        .await
        .map_err(|e| e.to_string())?;
    let mut out = CatalogueStatus {
        running: RUNNING.load(Ordering::SeqCst),
        ready,
        percent: 100,
        ..Default::default()
    };
    if !ready {
        out.percent = sinephile_catalogue::bootstrap::percent(&db)
            .await
            .map_err(|e| e.to_string())?;
        let step = BUILDING.lock().expect("building").clone();
        out.building = match step {
            Some(label) => Some(label),
            None if out.running => Some(sinephile_catalogue::bootstrap::label("load").into()),
            None => None,
        };
    }
    if let Some(v) = raw.and_then(|r| serde_json::from_str::<serde_json::Value>(&r).ok()) {
        out.refreshed_at = v["at"].as_str().map(str::to_string);
        out.titles_added = v["titles_added"].as_i64().map(|n| n as i32);
        out.episodes_added = v["episodes_added"].as_i64().map(|n| n as i32);
    }
    Ok(out)
}

/// One source the app keeps current, as Settings lists it (ADR-0054 step 7).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SourceStatus {
    pub name: String,
    /// ISO 8601 UTC; `None` before its first update.
    pub updated_at: Option<String>,
    pub detail: String,
}

/// Each source the app keeps current: when it last updated and what it did
/// (`sinephile_catalogue::current`).
#[tauri::command]
#[specta::specta]
pub async fn staying_current(state: State<'_, AppState>) -> Result<Vec<SourceStatus>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    Ok(sinephile_catalogue::current::sources(&db)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|s| SourceStatus {
            name: s.name.to_string(),
            updated_at: s.updated_at,
            detail: s.detail,
        })
        .collect())
}

/// "Refresh now": a refresh whatever the publisher says, in the background.
#[tauri::command]
#[specta::specta]
pub async fn refresh_catalogue(app: AppHandle) -> Result<bool, String> {
    Ok(start(app, true))
}

/// A show's episodes, read from the catalogue's files when its page is opened and it has none (Phase 24): how many were
/// found. Files of it in the library are given theirs.
#[tauri::command]
#[specta::specta]
pub async fn find_episodes(
    app: AppHandle,
    state: State<'_, AppState>,
    series: i32,
) -> Result<i32, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let dir = state.data_dir().ok_or("the data folder is not open")?;
    if RUNNING.load(Ordering::SeqCst) {
        return Err(
            "The catalogue is updating. Its episodes can be looked up when that is done.".into(),
        );
    }
    let started = std::time::Instant::now();
    let found = sinephile_catalogue::episodes_load::load_show(
        &db,
        &dir.join("datasets"),
        i64::from(series),
    )
    .await
    .map_err(|e| e.to_string())?;
    tracing::info!(
        series,
        found,
        ms = started.elapsed().as_millis() as u32,
        "a show's episodes read"
    );
    if found > 0 {
        tauri::async_runtime::spawn(async move {
            crate::commands::library::scan_all(&app).await;
        });
    }
    Ok(found as i32)
}

/// The library's scans that waited for the first build: started once search works, or
/// when the build stops without it (a machine offline at first run still lists its files).
fn release_waiting_scans(app: &AppHandle) {
    if FIRST_BUILD.swap(false, Ordering::SeqCst) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            crate::commands::library::scan_all(&app).await;
        });
    }
}

/// Start a refresh unless one is running; `false` if one was.
fn start(app: AppHandle, force: bool) -> bool {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return false;
    }
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        if let (Some(db), Some(dir)) = (state.db(), state.data_dir()) {
            let first = !sinephile_catalogue::bootstrap::ready(&db)
                .await
                .unwrap_or(true);
            FIRST_BUILD.store(first, Ordering::SeqCst);
            let _ = app.emit("catalogue-refreshing", true);
            let transport = state.http.clone();
            let outcome = sinephile_catalogue::freshness::refresh(
                &db,
                transport.as_ref(),
                &dir.join("datasets"),
                force,
            )
            .await;
            tracing::info!(?outcome, "catalogue freshness");
            let refreshed = matches!(
                outcome,
                sinephile_catalogue::freshness::Outcome::Refreshed { .. }
            );
            // Phase 16: a fresh install's stage A (search), then alternate titles, then the
            // catch-up that makes whatever arrived searchable.
            let progress = app.clone();
            let anilist: Arc<dyn sinephile_metadata_api::Transport> = state.http.clone();
            let report =
                sinephile_catalogue::bootstrap::run(&db, &dir.join("datasets"), anilist, |step| {
                    use sinephile_catalogue::bootstrap::{label, STAGE_A};
                    if !STAGE_A.contains(&step) {
                        // Stage A is behind it: search works, and the library can be matched.
                        // On a new install, search by meaning starts now too (ADR-0050).
                        if FIRST_BUILD.load(Ordering::SeqCst) {
                            crate::commands::assets::fetch_meaning_for_setup(&progress);
                        }
                        release_waiting_scans(&progress);
                    }
                    *BUILDING.lock().expect("building") = Some(label(step).to_string());
                    let _ = progress.emit("catalogue-building", step);
                })
                .await;
            *BUILDING.lock().expect("building") = None;
            release_waiting_scans(&app);
            match &report {
                Ok(r) => {
                    tracing::info!(
                        ?r,
                        memory_mb = sinephile_desktop::win::private_mb() as u32,
                        "catalogue built"
                    );
                    // The catalogue is searchable: an installed copy builds its meaning index
                    // now, from the files the installer carried (ADR-0053). Downloads nothing.
                    crate::commands::assets::build_meaning_when_on_disk(&app);
                    // What it gained gets its meaning (ADR-0054 step 2).
                    crate::commands::assets::extend_meaning(&app);
                    if r.akas || refreshed {
                        // Files named by their romaji or English titles are worth another look, and a show in the
                        // library may have gained its episodes (Phase 24).
                        crate::commands::library::scan_all(&app).await;
                    }
                    // A rebuilt item-item matrix changes what Home recommends (ADR-0054).
                    if refreshed || r.built || r.akas || r.indexed > 0 || r.neighbours {
                        let _ = app.emit("catalogue-refreshed", ());
                    }
                }
                Err(error) => {
                    tracing::error!(%error, "catalogue build stopped; it resumes on the next check")
                }
            }
        }
        RUNNING.store(false, Ordering::SeqCst);
        let _ = app.emit("catalogue-refreshing", false);
    });
    true
}

/// The timers: the catalogue checked hourly (launch included), and the next airing of
/// every followed anime every six hours.
pub async fn keep_current(app: AppHandle) {
    let state = app.state::<AppState>();
    while state.db().is_none() || state.data_dir().is_none() {
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    // Phase 20 (I58): the database's own check, once a launch, for System status.
    crate::commands::backup::check_at_launch(&state).await;
    let mut last_airing: Option<std::time::Instant> = None;
    loop {
        start(app.clone(), false);
        showing_now(&app).await;
        live_neighbours(&app).await;
        regions(&app).await;
        crate::commands::reading::keep_works(&app).await;
        playable(&app).await;
        listed(&app).await;
        // Phase 20: every signed-in profile's sync, hourly (Trakt's, and AniList's since Phase 26), in the background like the rest of this loop.
        crate::commands::sync::sync_signed_in(&state).await;
        crate::commands::anilist::sync_signed_in(&app).await;
        // A copy of every profile a day, the newest seven kept (I58).
        crate::commands::backup::daily(&state).await;
        if last_airing.is_none_or(|t| t.elapsed() >= AIRING_EVERY) {
            last_airing = Some(std::time::Instant::now());
            airing(&app).await;
        }
        tokio::time::sleep(CHECK_EVERY).await;
    }
}

/// AniList's next airing for each followed anime that has an AniList id (ADR-0030 layer 2).
async fn airing(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(db) = state.db() else { return };
    let Ok(followed) = sinephile_catalogue::refresh::followed_series(&db).await else {
        return;
    };
    let http: Arc<dyn Transport> = state.http.clone();
    let client = sinephile_metadata_api::AniList::owned(http).await;
    let media = MediaRepository::new(&db);
    for series in followed {
        let Ok(Some(id)) = media.external_id(series, "anilist").await else {
            continue;
        };
        let Ok(id) = id.parse::<i64>() else { continue };
        if let Ok(Some(m)) = client.media(id).await {
            if let Some(next) = m.next_airing {
                let _ = EpisodeRepository::new(&db)
                    .set_next_airing(series, next.episode, next.airing_at)
                    .await;
            }
        }
    }
}

// ---- TMDB, with the viewer's own key (Phase 16, ADR-0013, ADR-0027) ----------------------

/// Today, UTC, `YYYY-MM-DD`.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    sinephile_subtitles::utc_day(secs)
}

/// AniList's and TMDB's recommendations beside MovieLens for what each profile loved, each
/// title a week apart (ADR-0054 step 3, `sinephile_catalogue::live`). Hourly, so a title
/// loved today is asked about within the hour.
async fn live_neighbours(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(db) = state.db() else { return };
    match sinephile_catalogue::live::at_launch(&db, state.http.clone()).await {
        Ok(report) => {
            tracing::info!(
                ?report,
                memory_mb = sinephile_desktop::win::private_mb() as u32,
                "live neighbours"
            );
            if report.anilist_rows + report.tmdb_rows > 0 {
                let _ = app.emit("catalogue-refreshed", ());
            }
        }
        Err(error) => tracing::warn!(%error, "live neighbours stopped; the next check resumes"),
    }
}

/// Playable now (Appendix F, I41, `sinephile_sources::playable`): the built-in Internet Archive source's most watched
/// films, matched to the catalogue weekly while that source is on.
async fn playable(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(db) = state.db() else { return };
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    match sinephile_sources::playable::at_launch(&db, state.http.as_ref(), secs).await {
        Ok(report) => {
            tracing::info!(
                ?report,
                memory_mb = sinephile_desktop::win::private_mb() as u32,
                "playable now"
            );
            if matches!(report, sinephile_sources::playable::Report::Refreshed { matched, .. } if matched > 0)
            {
                let _ = app.emit("catalogue-refreshed", ());
            }
        }
        Err(error) => tracing::warn!(%error, "playable now stopped; the next check resumes"),
    }
}

/// The daily check of listed titles (Phase 20, 20.2, `sinephile_playback::daily_check`): the sources asked about what
/// is on any list, for Available now, Hard to find and Newly available. Off in Settings, Sources.
async fn listed(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(db) = state.db() else { return };
    let Ok((resolver, _)) = crate::commands::playback::resolver(&state).await else {
        return;
    };
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    match sinephile_playback::daily_check(&db, &resolver, secs, Duration::from_secs(1)).await {
        Ok(Some(asked)) => {
            tracing::info!(asked, "the lists' sources checked");
            // Phase 21: what this check found newly available, as a Windows notification.
            notify_newly_available(app, &db, secs).await;
        }
        Ok(None) => {}
        Err(error) => tracing::warn!(%error, "the lists' check stopped; tomorrow's resumes"),
    }
}

/// The titles on the profile's lists that became available since `since` (this check's start), as one notification.
async fn notify_newly_available(app: &AppHandle, db: &sinephile_persistence::Db, since: i64) {
    let state = app.state::<AppState>();
    let Ok(me) = state.profile().await else {
        return;
    };
    let Ok(ids) =
        sinephile_persistence::repositories::availability::AvailabilityRepository::new(db)
            .newly_listed(me, &sinephile_persistence::time::iso_of(since))
            .await
    else {
        return;
    };
    let media = sinephile_persistence::repositories::media::MediaRepository::new(db);
    let mut titles = Vec::new();
    for id in ids {
        if let Ok(Some(item)) = media.by_id(id).await {
            titles.push(item.primary_title);
        }
    }
    if let Some(xml) = sinephile_desktop::toast::newly_available(&titles) {
        crate::commands::desktop::notify_if_away(app, xml);
    }
}

/// Countries and movements from Wikidata (Phase 18, ADR-0055, `sinephile_catalogue::regions`):
/// what profiles met, then the most voted, 6,000 titles an hour until every one is asked.
async fn regions(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(db) = state.db() else { return };
    match sinephile_catalogue::regions::at_launch(&db, state.http.clone()).await {
        Ok(report) => {
            tracing::info!(
                ?report,
                memory_mb = sinephile_desktop::win::private_mb() as u32,
                "countries and movements"
            );
            if report.countries + report.movements > 0 {
                let _ = app.emit("catalogue-refreshed", ());
            }
        }
        Err(error) => {
            tracing::warn!(%error, "countries and movements stopped; the next check resumes")
        }
    }
}

/// For each profile with its own key, what is showing now, once a day.
async fn showing_now(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(db) = state.db() else { return };
    let Ok(profiles) = ProfileRepository::new(&db).all().await else {
        return;
    };
    let day = today();
    for p in profiles {
        let Ok(TmdbAccess::Configured(key)) =
            CredentialRepository::new(&db).tmdb_access(p.id).await
        else {
            continue;
        };
        if sinephile_catalogue::now::fetched_on(&db, p.id)
            .await
            .ok()
            .flatten()
            .as_deref()
            == Some(day.as_str())
        {
            continue;
        }
        let tmdb = Tmdb::new(state.http.clone(), key);
        match sinephile_catalogue::now::refresh(&db, &tmdb, p.id, &day).await {
            Ok(n) => {
                tracing::info!(profile = p.id, matched = n, "showing now, from TMDB");
                let _ = app.emit("catalogue-refreshed", ());
            }
            Err(error) => tracing::warn!(%error, profile = p.id, "showing now not fetched"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct TmdbStatus {
    /// This profile has its own key saved.
    pub has_key: bool,
    /// When "showing now" was last fetched with it.
    pub fetched_on: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn tmdb_status(state: State<'_, AppState>) -> Result<TmdbStatus, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let has_key = matches!(
        CredentialRepository::new(&db)
            .tmdb_access(me)
            .await
            .map_err(|e| e.to_string())?,
        TmdbAccess::Configured(_)
    );
    Ok(TmdbStatus {
        has_key,
        fetched_on: sinephile_catalogue::now::fetched_on(&db, me)
            .await
            .map_err(|e| e.to_string())?,
    })
}

/// Save this profile's own TMDB key, checked first: a refused key is not saved. Then what
/// is showing now is fetched with it, in the background.
#[tauri::command]
#[specta::specta]
pub async fn set_tmdb_key(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let key = key.trim().to_string();
    match Tmdb::new(state.http.clone(), key.clone()).check().await {
        Err(TmdbError::BadKey) => return Err(
            "TMDB did not accept that key. Copy the 'API Key' from your TMDB account's API page."
                .into(),
        ),
        Err(e) => tracing::warn!(error = %e, "could not check the TMDB key; saved unchecked"),
        Ok(()) => {}
    }
    CredentialRepository::new(&db)
        .set_tmdb_key(me, &key)
        .await
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn(async move { showing_now(&app).await });
    Ok(())
}

/// Remove this profile's key and what was fetched with it (ADR-0027).
#[tauri::command]
#[specta::specta]
pub async fn clear_tmdb_key(state: State<'_, AppState>) -> Result<bool, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let creds = CredentialRepository::new(&db);
    let (removed, _) = creds.clear_tmdb_key(me).await.map_err(|e| e.to_string())?;
    creds
        .set(me, sinephile_catalogue::now::NOW_KEY, "")
        .await
        .map_err(|e| e.to_string())?;
    Ok(removed)
}
