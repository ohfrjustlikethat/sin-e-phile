//! A show's episodes, several at a time (Phase 24; Appendix F, I12 and I13): a season into the download queue, the next
//! few kept on this PC, and a random one. **Thin**: which episodes is `sinephile_binge::season`'s rule, and finding and
//! queueing them is `sinephile_playback::season`'s.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sinephile_binge::season::{random, to_fetch, Wanted};
use sinephile_persistence::repositories::{
    EpisodeRepository, MediaRepository, ProfileRepository, RunEpisode,
};
use sinephile_playback::season::{fetch, Fetched, Room};
use tauri::{AppHandle, Emitter, Manager as _, State};

use crate::state::AppState;

/// A season on its way into the queue, for the show's page.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SeasonFetchView {
    pub series: i32,
    pub season: Option<i32>,
    pub asked: u32,
    pub done: u32,
    pub added: u32,
    /// The numbers of the episodes no source has.
    pub missing: Vec<i32>,
    /// It stopped because the next one would not fit.
    pub full: bool,
    pub running: bool,
    pub error: Option<String>,
}

/// The last season asked for of each show, until the app closes.
static FETCHES: LazyLock<Mutex<HashMap<i32, SeasonFetchView>>> = LazyLock::new(Mutex::default);
/// One show at a time: the sources are asked about every episode, and politely.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Queue a season's missing episodes, in the background. Answers as soon as it knows how many there are.
#[tauri::command]
#[specta::specta]
pub async fn download_season(
    app: AppHandle,
    state: State<'_, AppState>,
    series: i32,
    season: Option<i32>,
    audio: Option<String>,
    preferred: Option<String>,
) -> Result<SeasonFetchView, String> {
    let running = |f: &SeasonFetchView| f.running && f.season == season;
    if let Some(now) = FETCHES.lock().expect("fetches").get(&series) {
        if running(now) {
            return Ok(now.clone());
        }
    }
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let run = EpisodeRepository::new(&db)
        .run(me, i64::from(series))
        .await
        .map_err(err)?;
    let ids = to_fetch(&run, Wanted::Season(season.map(i64::from)));
    let view = SeasonFetchView {
        series,
        season,
        asked: ids.len() as u32,
        done: 0,
        added: 0,
        missing: Vec::new(),
        full: false,
        running: !ids.is_empty(),
        error: None,
    };
    show(&app, view.clone());
    if !ids.is_empty() {
        let first = view.clone();
        tauri::async_runtime::spawn(async move {
            let say = |f: &Fetched, running: bool, error: Option<String>| {
                show(
                    &app,
                    SeasonFetchView {
                        done: f.done as u32,
                        added: f.added as u32,
                        missing: numbers(&run, &f.missing),
                        full: f.full,
                        running,
                        error,
                        ..first.clone()
                    },
                );
            };
            let mut last = Fetched::default();
            let result = queue(
                &app,
                &ids,
                audio,
                preferred,
                "Its season, downloaded together",
                |f| {
                    last = f.clone();
                    say(f, true, None);
                },
            )
            .await;
            say(&last, false, result.err());
        });
    }
    Ok(view)
}

fn show(app: &AppHandle, view: SeasonFetchView) {
    FETCHES
        .lock()
        .expect("fetches")
        .insert(view.series, view.clone());
    let _ = app.emit("season-fetch", view);
}

fn numbers(run: &[RunEpisode], ids: &[i64]) -> Vec<i32> {
    run.iter()
        .filter(|e| ids.contains(&e.media_item_id))
        .filter_map(|e| e.number.map(|n| n as i32))
        .collect()
}

/// The season on its way, or the last one asked for, for a page opened again.
#[tauri::command]
#[specta::specta]
pub fn season_fetch(series: i32) -> Option<SeasonFetchView> {
    FETCHES.lock().expect("fetches").get(&series).cloned()
}

async fn queue(
    app: &AppHandle,
    ids: &[i64],
    audio: Option<String>,
    preferred: Option<String>,
    reason: &str,
    said: impl FnMut(&Fetched) + Send,
) -> Result<Fetched, String> {
    let _turn = TURN.lock().await;
    let state = app.state::<AppState>();
    let db = state.db().ok_or("the library is still opening")?;
    let (resolver, _) = crate::commands::playback::resolver(&state).await?;
    let ctx = crate::commands::playback::choice(&state, audio, None, preferred);
    let (used, budget) = crate::commands::downloads::kept(&state, &db).await?;
    let free = crate::commands::downloads::free_disk;
    let room = Room {
        free_disk: &free,
        budget,
        used,
    };
    fetch(&db, &resolver, ids, &ctx, &room, reason, said)
        .await
        .map_err(err)
}

/// Keep the next `episodes` of a show on this PC; 0 is no longer.
#[tauri::command]
#[specta::specta]
pub async fn keep_next(
    app: AppHandle,
    state: State<'_, AppState>,
    series: i32,
    episodes: i32,
    audio: Option<String>,
    preferred: Option<String>,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    ProfileRepository::new(&db)
        .keep_next(
            me,
            i64::from(series),
            i64::from(episodes.clamp(0, 10)),
            audio.as_deref(),
            preferred.as_deref(),
        )
        .await
        .map_err(err)?;
    tauri::async_runtime::spawn(top_up(app));
    Ok(())
}

/// Every show whose next episodes are kept, brought up to date. Said only in the log: nobody is waiting for it.
pub async fn top_up(app: AppHandle) {
    let Some(db) = app.state::<AppState>().db() else {
        return;
    };
    let kept = match ProfileRepository::new(&db).kept_shows().await {
        Ok(kept) => kept,
        Err(error) => return tracing::warn!(%error, "the kept shows could not be read"),
    };
    for show in kept {
        let run = match EpisodeRepository::new(&db)
            .run(show.profile_id, show.series_id)
            .await
        {
            Ok(run) => run,
            Err(error) => {
                tracing::warn!(%error, "a kept show could not be read");
                continue;
            }
        };
        let ids = to_fetch(&run, Wanted::Next(show.episodes as usize));
        if ids.is_empty() {
            continue;
        }
        let (audio, quality) = (show.audio, show.quality);
        match queue(
            &app,
            &ids,
            audio,
            quality,
            "The next of a show you keep on this PC",
            |_| {},
        )
        .await
        {
            Ok(f) => tracing::info!(show.series_id, ?f, "next episodes"),
            Err(error) => tracing::warn!(show.series_id, %error, "next episodes"),
        }
    }
}

/// The kept shows, a little after launch and every three hours: new episodes come out while the app is open.
pub async fn top_up_loop(app: AppHandle) {
    tokio::time::sleep(Duration::from_secs(90)).await;
    loop {
        top_up(app.clone()).await;
        tokio::time::sleep(Duration::from_secs(3 * 3600)).await;
    }
}

/// Any episode of a show, not the one given nor one of the last few played. `here`: any that is on this PC.
#[tauri::command]
#[specta::specta]
pub async fn random_episode(
    state: State<'_, AppState>,
    series: i32,
    after: Option<i32>,
    here: bool,
) -> Result<Option<crate::commands::series::EpisodeView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let episodes = EpisodeRepository::new(&db);
    let run = episodes.run(me, i64::from(series)).await.map_err(err)?;
    let draw = f64::from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos()),
    ) / 1e9;
    let Some(id) = random(&run, after.map(i64::from), here, draw) else {
        return Ok(None);
    };
    let season = run
        .iter()
        .find(|e| e.media_item_id == id)
        .and_then(|e| e.season);
    Ok(episodes
        .episodes_of(i64::from(series), season)
        .await
        .map_err(err)?
        .into_iter()
        .find(|e| e.media_item_id == id)
        .map(Into::into))
}

/// What the show's page says about fetching it: how many episodes each season is missing, how many of the next are
/// kept, and whether to offer a random one.
pub(crate) async fn facts(
    db: &sinephile_persistence::Db,
    profile: i64,
    series: i64,
) -> Result<(HashMap<Option<i64>, usize>, i64, bool), String> {
    let run = EpisodeRepository::new(db)
        .run(profile, series)
        .await
        .map_err(err)?;
    let mut missing = HashMap::new();
    for e in &run {
        missing
            .entry(e.season)
            .or_insert_with(|| to_fetch(&run, Wanted::Season(e.season)).len());
    }
    let kept = ProfileRepository::new(db)
        .kept_shows()
        .await
        .map_err(err)?
        .into_iter()
        .find(|k| k.profile_id == profile && k.series_id == series)
        .map_or(0, |k| k.episodes);
    let genres = MediaRepository::new(db).genres(series).await.map_err(err)?;
    Ok((
        missing,
        kept,
        sinephile_binge::season::any_will_do(&genres, &run),
    ))
}
