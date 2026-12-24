//! What a title's page shows beyond the title itself (Phase 19, 19.5): a person's films and shows, and more like this.
//! **Thin**: the readers are `SearchRepository::works_of` and `Engine::similar`; this turns them into cards.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use tauri::State;

use sinephile_persistence::repositories::{MatchReason, ProfileRepository, SearchRepository};

use crate::commands::home::{home_cards, HomeCard};
use crate::state::AppState;

/// One of a person's films or shows, and their part in it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct PersonWork {
    pub card: HomeCard,
    /// "directed" (or created), "written", "starring".
    pub part: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct PersonWorksView {
    pub works: Vec<PersonWork>,
    /// Which of them this profile has seen: finished, or rated.
    pub seen: Vec<i32>,
}

/// How many of a person's titles a page lists: more than anyone's filmography in the browsable catalogue.
const WORKS: i64 = 400;

/// A person's films and shows (Appendix F, I46), with what this profile has seen of them.
#[tauri::command]
#[specta::specta]
pub async fn person_works(
    state: State<'_, AppState>,
    person_id: i32,
) -> Result<PersonWorksView, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let hits = SearchRepository::new(&db)
        .works_of(i64::from(person_id), WORKS)
        .await
        .map_err(|e| e.to_string())?;
    let ids: Vec<i64> = hits.iter().map(|h| h.media_item_id).collect();
    let cards = home_cards(&db, &ids).await?;
    let works = cards
        .into_iter()
        .zip(hits.iter())
        .map(|(card, hit)| PersonWork {
            card,
            part: match hit.why {
                MatchReason::Directed => "directed",
                MatchReason::Written => "written",
                _ => "starring",
            }
            .into(),
        })
        .collect();
    let profiles = ProfileRepository::new(&db);
    let mut seen: HashSet<i64> = profiles
        .viewings(me)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|v| v.completed)
        .map(|v| v.media_item_id)
        .collect();
    seen.extend(
        profiles
            .ratings(me)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|(id, _, _)| id),
    );
    let mine: HashSet<i64> = ids.iter().copied().collect();
    Ok(PersonWorksView {
        works,
        seen: seen.intersection(&mine).map(|id| *id as i32).collect(),
    })
}

/// More like this for a title's page: the meaning index's nearest to its own document, as cards. Empty without the
/// meaning index (the page shows nothing rather than a weaker guess).
#[tauri::command]
#[specta::specta]
pub async fn more_like_this(state: State<'_, AppState>, id: i32) -> Result<Vec<HomeCard>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let (Some(engine), Ok(Some(document))) = (
        state.engine(),
        sinephile_catalogue::embed::document_for(&db, i64::from(id)).await,
    ) else {
        return Ok(Vec::new());
    };
    let near = engine
        .lock()
        .await
        .similar(&db, &document, i64::from(id), 20)
        .await
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let ids: Vec<i64> = near.iter().map(|h| h.media_item_id).collect();
    home_cards(&db, &ids).await
}

/// One file on this PC that is taken to be a title.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct TitleFile {
    pub file_id: i32,
    /// The file's own name, without its folders.
    pub name: String,
}

/// The files on this PC matched to a title (or its episodes): what "Fix the match" on its page fixes (Appendix F, I23).
#[tauri::command]
#[specta::specta]
pub async fn title_files(state: State<'_, AppState>, id: i32) -> Result<Vec<TitleFile>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let files = sinephile_persistence::repositories::LibraryRepository::new(&db)
        .files_for_item(i64::from(id))
        .await
        .map_err(|e| e.to_string())?;
    Ok(files
        .into_iter()
        .map(|f| TitleFile {
            file_id: f.id as i32,
            name: std::path::Path::new(&f.path)
                .file_name()
                .map_or_else(|| f.path.clone(), |n| n.to_string_lossy().into_owned()),
        })
        .collect())
}

/// One cast member's photo, as a `data:` URL, by the name the title page shows (Appendix F, I80).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct CastPhoto {
    pub name: String,
    pub url: String,
}

/// How many of a title's cast are given photos: the leading players the page shows first.
const CAST_PHOTOS: usize = 12;

/// The cast's photos for a title, with the profile's own TMDB key only (Appendix F, I80; ADR-0013): TMDB's credits
/// for the title matched to the catalogue's cast by name, each kept by the poster cache. Without a key, none.
#[tauri::command]
#[specta::specta]
pub async fn cast_photos(state: State<'_, AppState>, id: i32) -> Result<Vec<CastPhoto>, String> {
    use sinephile_persistence::repositories::{CredentialRepository, MediaRepository, TmdbAccess};
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let Ok(TmdbAccess::Configured(key)) = CredentialRepository::new(&db).tmdb_access(me).await
    else {
        return Ok(Vec::new());
    };
    let media = MediaRepository::new(&db);
    let Some(imdb) = media
        .external_id(i64::from(id), "imdb")
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(Vec::new());
    };
    let cast: HashSet<String> = media
        .credits(i64::from(id), 40)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|c| c.name)
        .collect();
    let listed = sinephile_metadata_api::tmdb::Tmdb::new(state.http.clone(), key)
        .cast_photos(&imdb)
        .await
        .unwrap_or_default();
    let mut out = Vec::new();
    for (name, url) in listed
        .into_iter()
        .filter(|(n, _)| cast.contains(n))
        .take(CAST_PHOTOS)
    {
        if let Some(data) = crate::commands::artwork::cached_image(&state, &[url]).await {
            out.push(CastPhoto { name, url: data });
        }
    }
    Ok(out)
}

/// One of a title's extras, as its page offers it (Appendix F, I15).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ExtraView {
    pub label: String,
    /// The file, as the player opens it.
    pub path: String,
}

/// A title's extras found beside it in the library: featurettes, interviews, deleted scenes (I15).
#[tauri::command]
#[specta::specta]
pub async fn title_extras(state: State<'_, AppState>, id: i32) -> Result<Vec<ExtraView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    Ok(
        sinephile_persistence::repositories::LibraryRepository::new(&db)
            .extras_of(i64::from(id))
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|(path, label)| ExtraView { label, path })
            .collect(),
    )
}

/// Show a title's file on this PC in Explorer (Appendix F, I22: a tile's menu). By the title's id, so only the
/// library's own files are shown.
#[tauri::command]
#[specta::specta]
pub async fn title_show(state: State<'_, AppState>, id: i32) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let file = sinephile_persistence::repositories::LibraryRepository::new(&db)
        .files_for_item(i64::from(id))
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|f| f.missing_since.is_none())
        .ok_or("it is not on this PC")?;
    crate::shell::show_in_explorer(std::path::Path::new(&file.path))
}
