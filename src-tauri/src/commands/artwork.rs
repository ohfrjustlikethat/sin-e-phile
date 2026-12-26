//! Posters (Phase 16, ADR-0048) and a title's backdrop (round 9, ADR-0052). **Thin**: which
//! addresses to try and how an image is fetched, kept and refused are
//! `sinephile_artwork::posters`'s; this reads the profile's choices and hands the page a
//! `data:` URL.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use tauri::State;

use sinephile_artwork::posters::{data_url, is_imdb_id, sources};
use sinephile_artwork::{Art, ArtworkCache, Posters};
use sinephile_metadata_api::tmdb::Tmdb;

use sinephile_persistence::repositories::{CredentialRepository, MediaRepository, TmdbAccess};

use crate::state::AppState;

/// The profile's switch for the keyless posters ("on" or absent).
const SHOW_POSTERS: &str = "artwork.posters";
/// Phase 22, D96: hover previews for films on this PC, per profile; on unless switched off.
const SHOW_PREVIEWS: &str = "artwork.previews";

/// One fetcher for the app's life: its session memory of misses and its limit of four at
/// once are shared by every card.
static POSTERS: OnceLock<Posters> = OnceLock::new();
/// A library title's own pictures, made once and kept (Appendix F, I24).
static LOCAL: OnceLock<ArtworkCache> = OnceLock::new();
/// FFmpeg runs for two pictures at most at once: a rail of new titles must not start twenty.
static LOCAL_TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
/// Files with no picture of that kind to give, this run: not asked of FFmpeg again.
static LOCAL_MISSES: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
    std::sync::Mutex::new(None);

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ArtworkView {
    /// The keyless posters are switched on for this profile.
    pub posters: bool,
    /// This profile has a TMDB key, so TMDB's posters are used.
    pub tmdb: bool,
    /// Hover previews for films on this PC (D96): on unless switched off.
    pub previews: bool,
}

/// Whether this profile chose artwork at all (posters without a key, or its own TMDB key): until it does, the app
/// fetches no remote image, an add-on's logo included (Appendix F, I81).
pub(crate) async fn artwork_chosen(db: &sinephile_persistence::Db, me: i64) -> bool {
    keyless_on(db, me).await
        || matches!(
            CredentialRepository::new(db).tmdb_access(me).await,
            Ok(TmdbAccess::Configured(_))
        )
}

/// The first of `urls` that gives an image, as a `data:` URL, through the poster cache.
pub(crate) async fn cached_image(state: &State<'_, AppState>, urls: &[String]) -> Option<String> {
    let dir = state.data_dir()?;
    let posters = POSTERS.get_or_init(|| {
        Posters::new(ArtworkCache::new(
            dir.join("cache").join("posters"),
            ArtworkCache::DEFAULT_BUDGET,
        ))
    });
    posters.first(urls).await.map(|webp| data_url(&webp))
}

async fn keyless_on(db: &sinephile_persistence::Db, me: i64) -> bool {
    CredentialRepository::new(db)
        .get(me, SHOW_POSTERS)
        .await
        .ok()
        .flatten()
        .as_deref()
        == Some("on")
}

#[tauri::command]
#[specta::specta]
pub async fn artwork_settings(state: State<'_, AppState>) -> Result<ArtworkView, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let tmdb = matches!(
        CredentialRepository::new(&db).tmdb_access(me).await,
        Ok(TmdbAccess::Configured(_))
    );
    Ok(ArtworkView {
        posters: keyless_on(&db, me).await,
        tmdb,
        previews: previews_on(&db, me).await,
    })
}

async fn previews_on(db: &sinephile_persistence::Db, me: i64) -> bool {
    CredentialRepository::new(db)
        .get(me, SHOW_PREVIEWS)
        .await
        .ok()
        .flatten()
        .as_deref()
        != Some("off")
}

/// Switch hover previews on or off for this profile (Settings → Library; Phase 22, D96).
#[tauri::command]
#[specta::specta]
pub async fn set_show_previews(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    CredentialRepository::new(&db)
        .set(me, SHOW_PREVIEWS, if on { "on" } else { "off" })
        .await
        .map_err(|e| e.to_string())
}

/// Phase 22, D96: frame `index` of a hover preview for a title on this PC, as a `data:` URL; `None` when previews are
/// off for this profile, the title has no file here, or its length is not known. The frame is cut the first time
/// (`sinephile_player::preview`) and kept; after the last frame, every preview is kept within its budget.
#[tauri::command]
#[specta::specta]
pub async fn preview_frame(
    state: State<'_, AppState>,
    id: i32,
    index: u32,
) -> Result<Option<String>, String> {
    use sinephile_player::preview;
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    if !previews_on(&db, me).await {
        return Ok(None);
    }
    let files = sinephile_persistence::repositories::LibraryRepository::new(&db)
        .files_for_item(i64::from(id))
        .await
        .map_err(|e| e.to_string())?;
    let Some((film, duration, key)) = files.into_iter().find_map(|f| {
        let duration = f.duration_seconds.filter(|d| *d > 0)?;
        let key = f
            .content_hash
            .clone()
            .unwrap_or_else(|| format!("file-{}", f.id));
        Some((std::path::PathBuf::from(f.path), duration as f64, key))
    }) else {
        return Ok(None);
    };
    let root = crate::logging::data_dir().join("cache").join("previews");
    let made = tauri::async_runtime::spawn_blocking(move || {
        let dir = root.join(&key);
        let path = preview::frame(&film, &dir, duration, index)?;
        if index + 1 >= preview::FRAMES {
            if let Err(error) = sinephile_player::thumbs::trim(&root, preview::BUDGET_BYTES, &dir) {
                tracing::warn!(%error, "hover previews not trimmed");
            }
        }
        std::fs::read(path)
    })
    .await
    .map_err(|e| e.to_string())?;
    match made {
        Ok(jpeg) => Ok(Some(sinephile_artwork::posters::jpeg_data_url(&jpeg))),
        Err(error) => {
            tracing::warn!(%error, id, index, "no preview frame");
            Ok(None)
        }
    }
}

/// Switch the keyless posters on or off for this profile (onboarding, Settings → Library).
#[tauri::command]
#[specta::specta]
pub async fn set_show_posters(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    CredentialRepository::new(&db)
        .set(me, SHOW_POSTERS, if on { "on" } else { "off" })
        .await
        .map_err(|e| e.to_string())
}

/// A title's poster as a `data:` URL, or `None`: no source chosen, no IMDb id, or no poster.
#[tauri::command]
#[specta::specta]
pub async fn poster(state: State<'_, AppState>, id: i32) -> Result<Option<String>, String> {
    image(&state, id, Art::Poster).await
}

/// A title's backdrop, the wide still across the top of its page, as a `data:` URL; `None` as
/// for a poster.
#[tauri::command]
#[specta::specta]
pub async fn backdrop(state: State<'_, AppState>, id: i32) -> Result<Option<String>, String> {
    image(&state, id, Art::Backdrop).await
}

async fn image(state: &State<'_, AppState>, id: i32, art: Art) -> Result<Option<String>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    // Appendix F, I24: a library title's own chosen picture first, whatever the profile chose about artwork (it
    // asks no one anything); a frame from the film only when nothing better is found.
    if let Some(own) = local_picture(state, &db, id, art, false).await {
        return Ok(Some(own));
    }
    let keyless = keyless_on(&db, me).await;
    let key = match CredentialRepository::new(&db).tmdb_access(me).await {
        Ok(TmdbAccess::Configured(key)) => Some(key),
        _ => None,
    };
    if !keyless && key.is_none() {
        return Ok(local_picture(state, &db, id, art, true).await);
    }
    let Some(imdb) = MediaRepository::new(&db)
        .external_id(i64::from(id), "imdb")
        .await
        .map_err(|e| e.to_string())?
        .filter(|i| is_imdb_id(i))
    else {
        return Ok(None);
    };
    let tmdb = match key {
        Some(key) => tmdb_address(&db, state, key, i64::from(id), art, &imdb).await,
        None => None,
    };
    let urls = sources(art, tmdb, keyless, &imdb);
    match cached_image(state, &urls).await {
        Some(found) => Ok(Some(found)),
        None => Ok(local_picture(state, &db, id, art, true).await),
    }
}

/// TMDB's address for a title's picture, from what was learnt before while it stands (Appendix F, I82: an address a
/// month, "none" a week), else asked of TMDB and kept. A TMDB that does not answer is not "none": nothing is kept.
async fn tmdb_address(
    db: &sinephile_persistence::Db,
    state: &State<'_, AppState>,
    key: String,
    id: i64,
    art: Art,
    imdb: &str,
) -> Option<String> {
    use sinephile_persistence::repositories::ArtworkRepository;
    let kind = match art {
        Art::Poster => "poster",
        Art::Backdrop => "backdrop",
    };
    let repo = ArtworkRepository::new(db);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    if let Ok(Some(known)) = repo.address(id, kind).await {
        let fetched = sinephile_persistence::time::secs_of(&known.fetched_at).unwrap_or(0);
        if sinephile_artwork::addresses::still_good(known.url.is_some(), fetched, now) {
            return known.url;
        }
    }
    let tmdb = Tmdb::new(state.http.clone(), key);
    let asked = match art {
        Art::Poster => tmdb.poster_url(imdb).await,
        Art::Backdrop => tmdb.backdrop_url(imdb).await,
    };
    let found = asked.ok()?;
    let _ = repo
        .set_address(
            id,
            kind,
            found.as_deref(),
            &sinephile_persistence::time::iso_of(now),
        )
        .await;
    found
}

/// A library title's own picture (Appendix F, I24), kept once made: `frame` false asks only for its chosen one (beside
/// the file, or its cover), true for a frame from the film. `None` when the title has no file on this PC.
async fn local_picture(
    state: &State<'_, AppState>,
    db: &sinephile_persistence::Db,
    id: i32,
    art: Art,
    frame: bool,
) -> Option<String> {
    let file = sinephile_persistence::repositories::LibraryRepository::new(db)
        .files_for_item(i64::from(id))
        .await
        .ok()?
        .into_iter()
        .find(|f| f.missing_since.is_none() && !f.ignored)?;
    let dir = state.data_dir()?;
    let cache = LOCAL.get_or_init(|| {
        ArtworkCache::new(
            dir.join("cache").join("local-art"),
            ArtworkCache::DEFAULT_BUDGET,
        )
    });
    let kind = match (art, frame) {
        (Art::Poster, false) => "poster",
        (Art::Backdrop, false) => "backdrop",
        (_, true) => "frame",
    };
    let key = format!(
        "local:{kind}:{}:{}:{}",
        file.path,
        file.size_bytes,
        file.modified_at.as_deref().unwrap_or("")
    );
    if let Some(p) = cache.get(&key) {
        if let Ok(webp) = std::fs::read(p) {
            return Some(data_url(&webp));
        }
    }
    if LOCAL_MISSES
        .lock()
        .ok()?
        .get_or_insert_with(Default::default)
        .contains(&key)
    {
        return None;
    }
    let _turn = LOCAL_TURNS.acquire().await.ok()?;
    let path = std::path::PathBuf::from(&file.path);
    let duration = file.duration_seconds;
    let at = key.clone();
    let made = tokio::task::spawn_blocking(move || {
        let bytes = if frame {
            sinephile_artwork::local::ffmpeg(&sinephile_artwork::local::frame_args(
                &path,
                sinephile_artwork::local::frame_at(duration),
            ))
        } else {
            sinephile_artwork::local::curated(&path, art)
        }?;
        let stored = cache.put(&at, &bytes).ok()?;
        std::fs::read(stored.path).ok()
    })
    .await
    .ok()
    .flatten();
    match made {
        Some(webp) => Some(data_url(&webp)),
        None => {
            if let Ok(mut misses) = LOCAL_MISSES.lock() {
                misses.get_or_insert_with(Default::default).insert(key);
            }
            None
        }
    }
}

// ── Profile pictures (Phase 16, brief item 11) ─────────────────────────────────────────
// **Thin**: decoding, the automatic square and the cut are `sinephile_artwork::avatar`'s.

/// A picture being chosen: its preview, its size, and the square chosen automatically.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct PicturePreview {
    /// A `data:` URL of the preview.
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub crop: CropView,
}

/// A square in fractions of the picture: `x` and `side` of its width, `y` of its height.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type)]
pub struct CropView {
    pub x: f64,
    pub y: f64,
    pub side: f64,
}

fn read_picture(path: &str) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path)
        .map_err(|e| format!("could not read it: {e}"))?
        .len();
    if size > sinephile_artwork::avatar::MAX_FILE_BYTES {
        return Err("that file is too large to be a picture".into());
    }
    std::fs::read(path).map_err(|e| format!("could not read it: {e}"))
}

fn picture_path(dir: &std::path::Path, profile: i32) -> std::path::PathBuf {
    dir.join("profiles").join(format!("{profile}.webp"))
}

/// Windows' file picker, for a profile picture.
#[tauri::command]
#[specta::specta]
pub async fn pick_picture(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri::Manager;
    let owner = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize);
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::spawn(move || {
            crate::commands::library::picker::file(owner, "Choose a picture for this profile", None)
        })
        .join()
        .unwrap_or(None)
    })
    .await
    .map_err(|e| e.to_string())
}

/// The chosen picture, ready for the crop to be adjusted.
#[tauri::command]
#[specta::specta]
pub async fn picture_preview(path: String) -> Result<PicturePreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_picture(&path)?;
        let p = sinephile_artwork::avatar::preview(&bytes)
            .map_err(|_| "that file is not a picture this app can read".to_string())?;
        Ok(PicturePreview {
            url: data_url(&p.webp),
            width: p.width,
            height: p.height,
            crop: CropView {
                x: p.crop.x,
                y: p.crop.y,
                side: p.crop.side,
            },
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Cut the chosen square from the picture and keep it as `profile`'s picture.
#[tauri::command]
#[specta::specta]
pub async fn set_profile_picture(
    state: State<'_, AppState>,
    profile: i32,
    path: String,
    crop: CropView,
) -> Result<(), String> {
    let dir = state.data_dir().ok_or("the data folder is not open")?;
    let to = picture_path(&dir, profile);
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_picture(&path)?;
        let made = sinephile_artwork::avatar::avatar(
            &bytes,
            sinephile_artwork::avatar::Crop {
                x: crop.x,
                y: crop.y,
                side: crop.side,
            },
        )
        .map_err(|_| "that file is not a picture this app can read".to_string())?;
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&to, made).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// `profile`'s picture as a `data:` URL, or `None`: it has none.
#[tauri::command]
#[specta::specta]
pub async fn profile_picture(
    state: State<'_, AppState>,
    profile: i32,
) -> Result<Option<String>, String> {
    let Some(dir) = state.data_dir() else {
        return Ok(None);
    };
    Ok(std::fs::read(picture_path(&dir, profile))
        .ok()
        .map(|webp| data_url(&webp)))
}

/// Take `profile`'s picture away: its coloured initial shows again.
#[tauri::command]
#[specta::specta]
pub async fn clear_profile_picture(state: State<'_, AppState>, profile: i32) -> Result<(), String> {
    let dir = state.data_dir().ok_or("the data folder is not open")?;
    match std::fs::remove_file(picture_path(&dir, profile)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
