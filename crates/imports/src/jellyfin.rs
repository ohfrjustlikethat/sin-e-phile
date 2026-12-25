//! Watched state from the person's own Jellyfin server (Phase 20, Appendix F, I60): asked of its API with their API key
//! (Jellyfin's Dashboard, API Keys), never a file. `GET /Users` finds the user; `GET /Users/{id}/Items` with
//! `Filters=IsPlayed` lists the films and shows they played, each with its year, its IMDb id when Jellyfin has one, and
//! when it was last played. A film played is a watch on that day; a show played through is the show watched (Jellyfin
//! marks a series played when every episode is). The server is the person's, like their own files: no address ships.

use serde::Deserialize;
use sinephile_metadata_api::{Request, Transport};

use crate::{Entry, ImportError, Kind};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct User {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Items {
    #[serde(default)]
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    name: String,
    #[serde(default)]
    production_year: Option<i64>,
    #[serde(rename = "Type")]
    kind: String,
    #[serde(default)]
    provider_ids: std::collections::HashMap<String, String>,
    #[serde(default)]
    user_data: Option<UserData>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserData {
    #[serde(default)]
    played: bool,
    #[serde(default)]
    last_played_date: Option<String>,
}

async fn get(http: &dyn Transport, url: String, key: &str) -> Result<String, ImportError> {
    let r = http
        .send(
            Request::get(url.clone())
                .header("X-Emby-Token", key)
                .header("Accept", "application/json"),
        )
        .await
        .map_err(|e| ImportError::Read("the Jellyfin server".into(), e.to_string()))?;
    match r.status {
        200 => Ok(r.body),
        401 | 403 => Err(ImportError::Read(
            "the Jellyfin server".into(),
            "it refused the API key".into(),
        )),
        s => Err(ImportError::Read(
            "the Jellyfin server".into(),
            format!("it answered {s}"),
        )),
    }
}

/// The films and shows `user` (by name; the only user when `None`) played on the server at `server`.
pub async fn read(
    http: &dyn Transport,
    server: &str,
    key: &str,
    user: Option<&str>,
) -> Result<Vec<Entry>, ImportError> {
    let server = server.trim().trim_end_matches('/');
    if !(server.starts_with("http://") || server.starts_with("https://")) {
        return Err(ImportError::Unknown(format!(
            "{server}: an address starting http:// or https://"
        )));
    }
    let users: Vec<User> = serde_json::from_str(&get(http, format!("{server}/Users"), key).await?)
        .map_err(|e| ImportError::Read("the Jellyfin server's users".into(), e.to_string()))?;
    let me = match user.map(str::trim).filter(|u| !u.is_empty()) {
        Some(name) => users.iter().find(|u| u.name.eq_ignore_ascii_case(name)),
        None if users.len() == 1 => users.first(),
        None => None,
    }
    .ok_or_else(|| {
        let names: Vec<&str> = users.iter().map(|u| u.name.as_str()).collect();
        ImportError::Unknown(format!(
            "which Jellyfin user? The server has {}",
            names.join(", ")
        ))
    })?;
    let url = format!(
        "{server}/Users/{}/Items?IncludeItemTypes=Movie,Series&Recursive=true&Filters=IsPlayed&Fields=ProviderIds,UserData",
        me.id
    );
    let items: Items = serde_json::from_str(&get(http, url, key).await?)
        .map_err(|e| ImportError::Read("the Jellyfin server's items".into(), e.to_string()))?;
    Ok(items
        .items
        .into_iter()
        .filter(|i| i.user_data.as_ref().is_some_and(|u| u.played))
        .filter_map(|i| {
            let kind = match i.kind.as_str() {
                "Movie" => Kind::Film,
                "Series" => Kind::Series,
                _ => return None,
            };
            let day = i
                .user_data
                .and_then(|u| u.last_played_date)
                .filter(|d| d.len() >= 10)
                .map(|d| d[..10].to_string());
            let imdb = i
                .provider_ids
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("imdb"))
                .map(|(_, v)| v.clone())
                .filter(|v| v.starts_with("tt"));
            Some(Entry {
                title: i.name,
                year: i.production_year,
                imdb,
                kind: Some(kind),
                watches: vec![day],
                ..Default::default()
            })
        })
        .collect())
}
