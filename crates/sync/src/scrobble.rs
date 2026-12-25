//! Scrobbling (docs/specs/sync.md, rule 9): the player tells Trakt it started, paused and stopped, with the exact
//! progress; Trakt decides whether a stop counts as watched (`action: scrobble`) or keeps the place (`pause`). What it
//! answers is recorded so the next sync neither sends the watch again nor brings back one this app did not count:
//!
//! - Trakt counted it and so did the app: the app's watch is linked to it.
//! - Trakt counted it and the app did not (it counts the credits, or 90%): Trakt's watch is linked to nothing here, on
//!   purpose, and the disagreement is returned for the caller to log.
//! - The app counted it and Trakt did not: the next sync sends the app's watch as history.

use serde_json::{json, Value};
use sinephile_metadata_api::Transport;
use sinephile_persistence::model::IdSource;
use sinephile_persistence::repositories::{MediaRepository, SyncRepository};
use sinephile_persistence::time::iso_of;
use sinephile_persistence::Db;

use crate::api::{Client, TraktError};
use crate::engine::kind_word;
use crate::{auth, SERVICE};

/// The player's moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Start,
    Pause,
    Stop,
}

/// What Trakt answered, and whether it and the app disagree on a stop.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// "start", "pause" or "scrobble".
    pub action: String,
    pub progress: f64,
    pub disagreement: Option<String>,
}

/// Tell Trakt about `media_item_id` at `progress` percent. `counted_here` is the start of the watch the app recorded
/// for this viewing, when it counted it as watched. `None` back when the title has no IMDb id to name it by, the
/// profile is not signed in, or Trakt had just been told (409).
#[allow(clippy::too_many_arguments)]
pub async fn scrobble(
    db: &Db,
    http: &dyn Transport,
    profile: i64,
    media_item_id: i64,
    progress: f64,
    moment: Moment,
    counted_here: Option<&str>,
    now: i64,
) -> Result<Option<Answer>, TraktError> {
    if auth::load(db, profile).await?.is_none() {
        return Ok(None);
    }
    let media = MediaRepository::new(db);
    let Some(tt) = media
        .external_id(media_item_id, IdSource::Imdb.as_str())
        .await?
    else {
        return Ok(None);
    };
    let Some(kind) = media
        .by_id(media_item_id)
        .await?
        .and_then(|m| kind_word(m.kind))
    else {
        return Ok(None);
    };
    let (client_id, access) = auth::current(db, http, profile, now).await?;
    let c = Client::new(http, &client_id, &access);
    let path = match moment {
        Moment::Start => "/scrobble/start",
        Moment::Pause => "/scrobble/pause",
        Moment::Stop => "/scrobble/stop",
    };
    let progress = progress.clamp(0.0, 100.0);
    let mut body = json!({ "progress": (progress * 100.0).round() / 100.0 });
    body[kind] = json!({ "ids": { "imdb": tt } });
    let v = match c.post(path, &body).await {
        Ok(v) => v,
        Err(TraktError::Refused(409, _)) => return Ok(None),
        Err(e) => return Err(e),
    };
    let action = v
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let id = v.get("id").and_then(|i| {
        i.as_i64()
            .map(|n| n.to_string())
            .or_else(|| i.as_str().map(String::from))
    });
    let mut disagreement = None;
    if moment == Moment::Stop {
        let repo = SyncRepository::new(db);
        match (action.as_str(), counted_here) {
            ("scrobble", Some(started)) => {
                repo.link(
                    profile,
                    SERVICE,
                    "watch",
                    media_item_id,
                    started,
                    id.as_deref().unwrap_or(""),
                    Some(&iso_of(now)),
                    &iso_of(now),
                )
                .await?;
            }
            ("scrobble", None) => {
                let id = id.unwrap_or_default();
                repo.link(
                    profile,
                    SERVICE,
                    "watch",
                    media_item_id,
                    &format!("scrobble:{id}"),
                    &id,
                    Some(&iso_of(now)),
                    &iso_of(now),
                )
                .await?;
                disagreement = Some(format!(
                    "Trakt counted it watched at {progress:.0}%; this app did not, so it is not a watch here"
                ));
            }
            (_, Some(_)) => {
                disagreement = Some(format!(
                    "this app counted it watched; Trakt kept the place at {progress:.0}%, and the next sync sends the watch"
                ));
            }
            _ => {}
        }
    }
    Ok(Some(Answer {
        action,
        progress: v
            .get("progress")
            .and_then(Value::as_f64)
            .unwrap_or(progress),
        disagreement,
    }))
}
