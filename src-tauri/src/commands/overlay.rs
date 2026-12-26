//! The pause overlay's data (SPEC.md Phase 11). **Thin**: credits and filmographies are
//! `MediaRepository`'s, "more like this" is the search engine's.
//!
//! Fetched when playback starts, not when pause is pressed, so the overlay paints at once.
//! What is not here, deliberately: trivia, goofs and soundtrack have no free, legal
//! source (IMDb's datasets omit them; scraping is ruled out by §2.1), and Rotten Tomatoes
//! has no free API. Headshots need the user's own TMDB key (Phase 4); without one the
//! cast is typographic.

use serde::{Deserialize, Serialize};
use tauri::State;

use sinephile_persistence::repositories::media::Credit;
use sinephile_persistence::repositories::{EpisodeRepository, MediaRepository};
use sinephile_persistence::Db;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct PersonView {
    pub person_id: i32,
    pub name: String,
    /// For the cast: who they play. For the crew: what they did.
    pub part: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RatingView {
    pub source: String,
    /// Out of ten.
    pub score: f64,
    pub votes: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct TitleView {
    pub id: i32,
    pub title: String,
    pub year: Option<i32>,
    pub kind: String,
    /// Their part in it, in a filmography.
    pub part: Option<String>,
}

/// Which show an episode belongs to, and where in it: the pause screen names the show
/// first (Phase 16, the author: it did not say what show or which episode).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ShowPlace {
    pub id: i32,
    /// The show's name.
    pub title: String,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    /// The episode's own name, when the catalogue has one (not "Episode #1.2").
    pub episode_title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct PauseDetails {
    /// For an episode: its show, season and number.
    pub show: Option<ShowPlace>,
    pub cast: Vec<PersonView>,
    pub crew: Vec<PersonView>,
    pub ratings: Vec<RatingView>,
    /// Empty without the semantic index (Tier 0 before it is downloaded).
    pub more_like_this: Vec<TitleView>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The roles that are crew, in the order the overlay names them.
const CREW: [&str; 6] = [
    "director",
    "creator",
    "writer",
    "composer",
    "cinematographer",
    "editor",
];

/// The cast members the pause screen lists, and Phase 23 compares a frame with.
const BILLED: usize = 24;

/// Whose cast the pause screen shows for this title, and all their credits: an episode's show's, as the author asked
/// (an episode's own credits are often a handful of guests), unless the show has none.
async fn credits_of(db: &Db, id: i64) -> Result<(i64, Vec<Credit>), String> {
    let media = MediaRepository::new(db);
    if let Some((series, ..)) = EpisodeRepository::new(db)
        .placement(id)
        .await
        .map_err(err)?
    {
        let of_show = media.credits(series, 60).await.map_err(err)?;
        if !of_show.is_empty() {
            return Ok((series, of_show));
        }
    }
    Ok((id, media.credits(id, 60).await.map_err(err)?))
}

/// The billed cast, for `commands::faces`, and the title they are listed under.
pub async fn billed(db: &Db, id: i64) -> Result<(i64, Vec<Credit>), String> {
    let (title, credits) = credits_of(db, id).await?;
    let cast = credits
        .into_iter()
        .filter(|c| c.role == "actor")
        .take(BILLED);
    Ok((title, cast.collect()))
}

#[tauri::command]
#[specta::specta]
pub async fn pause_details(state: State<'_, AppState>, id: i32) -> Result<PauseDetails, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let media = MediaRepository::new(&db);
    let mut item_id = i64::from(id);
    let (_, credits) = credits_of(&db, item_id).await?;
    let mut show = None;
    if let Some((series, season, episode)) = EpisodeRepository::new(&db)
        .placement(item_id)
        .await
        .map_err(err)?
    {
        let episode_title = media.by_id(item_id).await.map_err(err)?.and_then(|m| {
            sinephile_taste::continuing::episode_name(&m.primary_title).map(str::to_string)
        });
        if let Some(s) = media.by_id(series).await.map_err(err)? {
            show = Some(ShowPlace {
                id: series as i32,
                title: s.primary_title,
                season: season.map(|n| n as i32),
                episode: episode.map(|n| n as i32),
                episode_title,
            });
        }
        item_id = series;
    }
    let cast = credits
        .iter()
        .filter(|c| c.role == "actor")
        .take(BILLED)
        .map(|c| PersonView {
            person_id: c.person_id as i32,
            name: c.name.clone(),
            part: c.character.clone(),
        })
        .collect();
    let mut crew: Vec<PersonView> = Vec::new();
    for role in CREW {
        for c in credits.iter().filter(|c| c.role == role).take(3) {
            crew.push(PersonView {
                person_id: c.person_id as i32,
                name: c.name.clone(),
                part: Some(role.to_string()),
            });
        }
    }
    let item = media.by_id(item_id).await.map_err(err)?;
    let ratings = item
        .as_ref()
        .and_then(|i| i.rating.map(|r| (r, i.rating_votes)))
        .map(|(r, votes)| RatingView {
            source: "IMDb".into(),
            score: r as f64 / 10.0,
            votes: votes.map(|v| v.min(i64::from(i32::MAX)) as i32),
        })
        .into_iter()
        .collect();

    let more_like_this = match (
        state.engine(),
        sinephile_catalogue::embed::document_for(&db, item_id).await,
    ) {
        (Some(engine), Ok(Some(document))) => engine
            .lock()
            .await
            .similar(&db, &document, item_id, 8)
            .await
            .map_err(err)?
            .unwrap_or_default()
            .into_iter()
            .map(|h| TitleView {
                id: h.media_item_id as i32,
                title: h.title,
                year: h.year.map(|y| y as i32),
                kind: h.kind,
                part: None,
            })
            .collect(),
        _ => vec![],
    };
    Ok(PauseDetails {
        show,
        cast,
        crew,
        ratings,
        more_like_this,
    })
}

/// A cast or crew member's other work, from the overlay.
#[tauri::command]
#[specta::specta]
pub async fn filmography(
    state: State<'_, AppState>,
    person_id: i32,
) -> Result<Vec<TitleView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    Ok(MediaRepository::new(&db)
        .filmography(i64::from(person_id), 40)
        .await
        .map_err(err)?
        .into_iter()
        .map(|a| TitleView {
            id: a.media_item_id as i32,
            title: a.title,
            year: a.year.map(|y| y as i32),
            kind: a.kind,
            part: a.character.or(Some(a.role)),
        })
        .collect())
}
