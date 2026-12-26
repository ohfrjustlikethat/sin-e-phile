//! Who is on screen (Phase 23, ADR-0064), wiring only: `crates/faces` gathers, looks and decides.
//!
//! While a film plays on Tier 2 with the models here, its cast's published photos are read in the background into
//! numbers. When it is paused, the frame the pause screen already has is compared with them, within 400 ms or not at
//! all. The models are loaded when a film begins and let go when the player closes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use sinephile_artwork::{portraits::Fetcher, posters};
use sinephile_faces::gather::{gather, Photos, Unanswered};
use sinephile_faces::{gallery, on_screen, Faces};
use sinephile_metadata_api::portraits::PORTRAITS_PER_REQUEST;
use sinephile_metadata_api::tmdb::Tmdb;
use sinephile_metadata_api::Wikipedia;
use sinephile_persistence::repositories::{CredentialRepository, MediaRepository, TmdbAccess};
use specta::Type;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

/// The models, from a film's beginning to the player's closing.
static LOADED: Mutex<Option<Faces>> = Mutex::new(None);
/// The title whose cast is wanted now; 0 when nothing plays.
static WATCHING: AtomicI64 = AtomicI64::new(0);

/// Whether the pause screen can say who is on screen.
#[derive(Debug, Clone, Serialize, Type)]
pub struct FacesView {
    /// This PC's tier runs it (Tier 2, `Capability::FaceRecognition`).
    pub allowed: bool,
    /// Its models are here.
    pub ready: bool,
    /// What fetching them takes, for the button.
    pub bytes: f64,
}

/// Progress of fetching the models, as the `faces-model` event.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct FacesModelProgress {
    pub done: f64,
    pub of: f64,
}

/// Someone on screen: whose name to say, and their face in this frame as a `data:` address.
#[derive(Debug, Clone, Serialize, Type)]
pub struct OnScreenView {
    pub person_id: i32,
    pub face: String,
}

/// The models' folder, when this PC runs them and they are here.
fn models(state: &AppState) -> (FacesView, Option<PathBuf>) {
    let allowed = state
        .effective_tier()
        .allows(crate::tiers::Capability::FaceRecognition);
    let dir = state.data_dir().map(|d| sinephile_faces::dir_in(&d));
    let ready = dir.as_deref().is_some_and(sinephile_faces::present);
    let bytes = sinephile_faces::FILES.iter().map(|f| f.1).sum::<u64>() as f64;
    let view = FacesView {
        allowed,
        ready,
        bytes,
    };
    (view, dir.filter(|_| allowed && ready))
}

fn cache(state: &AppState) -> Option<PathBuf> {
    Some(state.data_dir()?.join("cache").join("cast-faces"))
}

#[tauri::command]
#[specta::specta]
pub fn faces_status(state: State<'_, AppState>) -> FacesView {
    models(&state).0
}

/// Fetch the models (Settings, Playback's button, which says their size first), each checked against its pinned hash.
#[tauri::command]
#[specta::specta]
pub async fn faces_get(app: AppHandle) -> Result<(), String> {
    let data = app
        .state::<AppState>()
        .data_dir()
        .ok_or("the data folder is not open yet")?;
    let assets = sinephile_catalogue::assets::face_assets(&data);
    let of = sinephile_catalogue::assets::total_bytes(&assets) as f64;
    let mut before = 0.0;
    for asset in &assets {
        sinephile_catalogue::assets::download(asset, |p| {
            let done = before + p.downloaded as f64;
            let _ = app.emit("faces-model", FacesModelProgress { done, of });
        })
        .await
        .map_err(|e| e.to_string())?;
        before += asset.bytes as f64;
    }
    Ok(())
}

/// Forget the models and the cast's numbers (Settings): the feature is off again.
#[tauri::command]
#[specta::specta]
pub async fn faces_remove(state: State<'_, AppState>) -> Result<(), String> {
    let_go();
    let folders = [
        state.data_dir().map(|d| sinephile_faces::dir_in(&d)),
        cache(&state),
    ];
    for folder in folders.into_iter().flatten().filter(|f| f.is_dir()) {
        std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The cast's photos, from Wikidata and Commons, and from TMDB when the profile has a key.
struct Cast {
    title: i64,
    models: PathBuf,
    http: Arc<sinephile_metadata_api::HttpTransport>,
    fetcher: Fetcher,
    /// From TMDB, by the names the catalogue gives this cast.
    keyed: Vec<(i64, Vec<String>)>,
}

impl Photos for Cast {
    async fn of(&self, people: &[i64]) -> Result<Vec<(i64, Vec<String>)>, Unanswered> {
        let mut out = self.keyed.clone();
        let wiki = Wikipedia::new(self.http.as_ref()).await;
        for some in people.chunks(PORTRAITS_PER_REQUEST) {
            let found = wiki.portraits_for(some).await.map_err(|_| Unanswered)?;
            out.extend(found.into_iter().map(|p| (p.person, p.urls)));
        }
        Ok(out)
    }

    async fn numbers(&self, addresses: &[String]) -> Result<Option<Vec<f32>>, Unanswered> {
        let Some(bytes) = self
            .fetcher
            .picture(addresses)
            .await
            .map_err(|_| Unanswered)?
        else {
            return Ok(None);
        };
        let models = self.models.clone();
        tauri::async_runtime::spawn_blocking(move || {
            with_models(&models, |faces| gallery::portrait(faces, &bytes))
        })
        .await
        .map_err(|_| Unanswered)?
        .map_err(|_| Unanswered)
    }

    fn wanted(&self) -> bool {
        WATCHING.load(Ordering::SeqCst) == self.title
    }
}

/// Runs `f` with the models, loading them if this is the first use since a film began. Refused once nothing is
/// playing, or a photo read as the player closed would load them again with no one left to let them go.
fn with_models<T>(dir: &Path, f: impl FnOnce(&mut Faces) -> T) -> Result<T, String> {
    let mut loaded = LOADED.lock().map_err(|e| e.to_string())?;
    if WATCHING.load(Ordering::SeqCst) == 0 {
        return Err("nothing is playing".to_string());
    }
    if loaded.is_none() {
        *loaded = Some(Faces::load(dir).map_err(|e| e.to_string())?);
    }
    loaded
        .as_mut()
        .map(f)
        .ok_or_else(|| "the face models are not loaded".to_string())
}

/// A film began: load the models and learn its cast in the background. Does nothing, and asks no one anything, unless
/// this PC runs it and its models were fetched.
#[tauri::command]
#[specta::specta]
pub async fn faces_watch(state: State<'_, AppState>, id: i32) -> Result<(), String> {
    WATCHING.store(0, Ordering::SeqCst);
    let (Some(dir), Some(cache), Some(db)) = (models(&state).1, cache(&state), state.db()) else {
        return Ok(());
    };
    let (title, credits) = super::overlay::billed(&db, i64::from(id)).await?;
    let media = MediaRepository::new(&db);
    let genres = media.genres(title).await.map_err(|e| e.to_string())?;
    // A drawn face is no one's: its cast are voices.
    if genres.iter().any(|g| g == "Animation") {
        return Ok(());
    }
    let cast: Vec<i64> = credits.iter().map(|c| c.person_id).collect();
    let me = state.profile().await?;
    let key = match CredentialRepository::new(&db).tmdb_access(me).await {
        Ok(TmdbAccess::Configured(key)) => Some(key),
        _ => None,
    };
    let imdb = media
        .external_id(title, "imdb")
        .await
        .map_err(|e| e.to_string())?;
    let http = state.http.clone();
    WATCHING.store(title, Ordering::SeqCst);
    tauri::async_runtime::spawn(async move {
        let warm = dir.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || with_models(&warm, |_| ())).await;
        let mut keyed = Vec::new();
        let has_key = key.is_some();
        if let (Some(key), Some(imdb)) = (key, imdb) {
            // TMDB not answering is no reason to do without the other source.
            let photos = Tmdb::new(http.clone(), key).cast_photos(&imdb).await;
            for (name, url) in photos.unwrap_or_default() {
                if let Some(c) = credits.iter().find(|c| c.name == name) {
                    keyed.push((c.person_id, vec![url]));
                }
            }
        }
        let sources = Cast {
            title,
            models: dir,
            http,
            fetcher: Fetcher::new(),
            keyed,
        };
        let ended = gather(&cache, title, &cast, has_key, &sources).await;
        tracing::info!(title, ?ended, "the cast's photos");
    });
    Ok(())
}

/// Who is in the paused frame, left to right. Empty when no one can be named, when nothing is known of the cast yet,
/// or when 400 ms were not enough: the cast list is below either way.
#[tauri::command]
#[specta::specta]
pub async fn faces_on_screen(
    state: State<'_, AppState>,
    id: i32,
    still: String,
) -> Result<Vec<OnScreenView>, String> {
    let until = Instant::now() + on_screen::BUDGET;
    let (Some(dir), Some(cache), Some(db)) = (models(&state).1, cache(&state), state.db()) else {
        return Ok(Vec::new());
    };
    let (title, _) = super::overlay::billed(&db, i64::from(id)).await?;
    if WATCHING.load(Ordering::SeqCst) != title {
        return Ok(Vec::new());
    }
    let found = tauri::async_runtime::spawn_blocking(move || {
        let cast = gallery::Gallery::open(&cache, title).known();
        let Some(frame) = posters::data_url_bytes(&still) else {
            return Ok(Vec::new());
        };
        with_models(&dir, |faces| {
            on_screen::on_screen(faces, &cast, &frame, until).unwrap_or_default()
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(found
        .into_iter()
        .map(|o| OnScreenView {
            person_id: o.person as i32,
            face: posters::jpeg_data_url(&o.face),
        })
        .collect())
}

/// The player closed: the gathering stops at its next photo, and the models' memory is given back.
pub fn let_go() {
    WATCHING.store(0, Ordering::SeqCst);
    // Off this thread: a photo being read holds the models for a moment.
    std::thread::spawn(|| {
        if let Ok(mut loaded) = LOADED.lock() {
            if WATCHING.load(Ordering::SeqCst) == 0 {
                *loaded = None;
            }
        }
    });
}
