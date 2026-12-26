//! AniList's API, as this app speaks it for somebody signed in (its schema read 2026-12-27): one address, GraphQL, their
//! token as a bearer. It answers 400 for a token it no longer knows, 401 for none, and 429 with `Retry-After` past
//! thirty questions a minute.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};

use sinephile_metadata_api::anilist::ENDPOINT;
use sinephile_metadata_api::{Request, Transport};

use super::settle::{Far, Status, Tell, There};
use crate::api::{LONGEST_WAIT, TIMEOUT};

/// Lines of a list in one answer; AniList gives no more.
const LINES: usize = 500;
/// Works told of in one answer.
pub const WORKS: usize = 50;
/// A list is not longer than this many answers.
const ANSWERS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ListError {
    #[error("AniList could not be reached: {0}")]
    Network(String),
    #[error("AniList no longer accepts this sign-in; sign in again")]
    SignedOut,
    #[error("AniList asked for a pause; the rest goes with the next sync")]
    Busy(Option<Duration>),
    #[error("AniList answered {0}; it is tried again later")]
    Server(u16),
    #[error("AniList refused: {0}")]
    Refused(String),
    #[error("AniList's answer could not be read: {0}")]
    Unreadable(String),
    #[error("{0}")]
    Pasted(&'static str),
    #[error("the database: {0}")]
    Db(String),
}

impl From<sinephile_persistence::DbError> for ListError {
    fn from(e: sinephile_persistence::DbError) -> Self {
        ListError::Db(e.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Viewer {
    pub id: i64,
    pub name: String,
}

/// A line of somebody's list.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub id: i64,
    pub there: There,
    pub work: Media,
}

/// A work, as AniList tells of it.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Media {
    pub id: i64,
    /// `MANGA`, `NOVEL` or `ONE_SHOT`.
    pub format: Option<String>,
    pub country_of_origin: Option<String>,
    pub is_adult: Option<bool>,
    /// `FINISHED`, `RELEASING`, `NOT_YET_RELEASED`, `CANCELLED` or `HIATUS`.
    pub status: Option<String>,
    pub chapters: Option<i64>,
    pub volumes: Option<i64>,
    // The rest only when asked for whole ([`Client::works`]).
    pub genres: Option<Vec<String>>,
    pub description: Option<String>,
    pub start_date: Option<Date>,
    pub title: Option<Titles>,
    pub synonyms: Option<Vec<String>>,
    pub staff: Option<Staff>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Date {
    pub year: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Titles {
    pub romaji: Option<String>,
    pub english: Option<String>,
    pub native: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Staff {
    pub edges: Vec<Hand>,
}

/// Somebody who worked on it, and at what: "Story & Art", "Illustration", "Translator (French)".
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Hand {
    pub role: Option<String>,
    pub node: Person,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Person {
    pub name: FullName,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FullName {
    pub full: Option<String>,
}

const SHORT: &str = "id format countryOfOrigin isAdult status chapters volumes";
const WHOLE: &str = "id format countryOfOrigin isAdult status chapters volumes genres \
    description(asHtml: false) startDate { year } title { romaji english native } synonyms \
    staff(perPage: 6, sort: RELEVANCE) { edges { role node { name { full } } } }";
const LINE: &str = "id status progress progressVolumes score(format: POINT_100) updatedAt";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLine {
    id: i64,
    status: Option<String>,
    progress: Option<i64>,
    progress_volumes: Option<i64>,
    score: Option<f64>,
    updated_at: Option<i64>,
    #[serde(default)]
    media: Media,
}

impl RawLine {
    fn read(self) -> Line {
        Line {
            id: self.id,
            there: There {
                // One with no status is on a list of the person's own making only: known, and nothing said of it.
                status: self
                    .status
                    .as_deref()
                    .and_then(Status::of)
                    .unwrap_or(Status::Paused),
                far: Far {
                    chapter: self.progress.unwrap_or(0),
                    volume: self.progress_volumes.unwrap_or(0),
                },
                halves: halves(self.score.unwrap_or(0.0)),
                at: self.updated_at.unwrap_or(0),
            },
            work: self.media,
        }
    }
}

/// A score out of a hundred as half stars; 0 is none.
pub fn halves(score: f64) -> Option<i64> {
    (score > 0.0).then(|| ((score / 10.0).round() as i64).clamp(1, 10))
}

/// A signed-in conversation for one profile.
pub struct Client<'a> {
    http: &'a dyn Transport,
    token: String,
}

impl<'a> Client<'a> {
    pub fn new(http: &'a dyn Transport, token: &str) -> Self {
        Self {
            http,
            token: token.to_owned(),
        }
    }

    /// Ask, and once more after a pause AniList asked for, when it is a short one.
    async fn ask(&self, query: &str, variables: Value) -> Result<Value, ListError> {
        match self.ask_once(query, &variables).await {
            Err(ListError::Busy(Some(wait))) if wait <= LONGEST_WAIT => {
                tokio::time::sleep(wait).await;
                self.ask_once(query, &variables).await
            }
            answer => answer,
        }
    }

    async fn ask_once(&self, query: &str, variables: &Value) -> Result<Value, ListError> {
        let body = json!({ "query": query, "variables": variables }).to_string();
        let request = Request::post_json(ENDPOINT, body)
            .header("authorization", format!("Bearer {}", self.token))
            .header("accept", "application/json")
            .wait(TIMEOUT);
        let answer = self
            .http
            .send(request)
            .await
            .map_err(|e| ListError::Network(e.to_string()))?;
        let said: Option<Value> = serde_json::from_str(&answer.body).ok();
        let wrong = said
            .as_ref()
            .and_then(|v| v.pointer("/errors/0/message"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        match (answer.status, wrong) {
            (401, _) => Err(ListError::SignedOut),
            (_, Some(wrong)) if wrong.eq_ignore_ascii_case("invalid token") => {
                Err(ListError::SignedOut)
            }
            (429, _) => Err(ListError::Busy(answer.retry_after())),
            (status @ 500..=599, _) => Err(ListError::Server(status)),
            (_, Some(wrong)) => Err(ListError::Refused(wrong)),
            (200..=299, None) => said
                .and_then(|mut v| v.get_mut("data").map(Value::take))
                .ok_or_else(|| ListError::Unreadable("no data in it".into())),
            (status, None) => Err(ListError::Refused(format!("status {status}"))),
        }
    }

    /// Whose token it is.
    pub async fn viewer(&self) -> Result<Viewer, ListError> {
        let mut data = self.ask("{ Viewer { id name } }", json!({})).await?;
        read(data["Viewer"].take())
    }

    /// Everything on somebody's list of what they read, each line once.
    pub async fn list(&self, user: i64) -> Result<Vec<Line>, ListError> {
        let query = format!(
            "query ($user: Int, $chunk: Int) {{ MediaListCollection(userId: $user, type: MANGA, chunk: $chunk, \
             perChunk: {LINES}, forceSingleCompletedList: true) {{ hasNextChunk lists {{ entries {{ {LINE} \
             media {{ {SHORT} }} }} }} }} }}"
        );
        let mut lines: Vec<Line> = Vec::new();
        // A line on two of somebody's own lists is given twice.
        let mut seen = std::collections::HashSet::new();
        for chunk in 1..=ANSWERS {
            let mut data = self
                .ask(&query, json!({ "user": user, "chunk": chunk }))
                .await?;
            let all = &mut data["MediaListCollection"];
            for list in all["lists"].as_array_mut().into_iter().flatten() {
                let entries: Vec<RawLine> = read(list["entries"].take())?;
                lines.extend(
                    entries
                        .into_iter()
                        .filter(|line| seen.insert(line.id))
                        .map(RawLine::read),
                );
            }
            if all["hasNextChunk"].as_bool() != Some(true) {
                break;
            }
        }
        Ok(lines)
    }

    /// Works told of whole, by their ids: at most [`WORKS`].
    pub async fn works(&self, ids: &[i64]) -> Result<Vec<Media>, ListError> {
        let query = format!(
            "query ($ids: [Int]) {{ Page(perPage: {WORKS}) {{ media(id_in: $ids, type: MANGA) {{ {WHOLE} }} }} }}"
        );
        let mut data = self.ask(&query, json!({ "ids": ids })).await?;
        read(data["Page"]["media"].take())
    }

    /// Works called something like this, the likeliest first.
    pub async fn called(&self, name: &str) -> Result<Vec<Media>, ListError> {
        let query = format!(
            "query ($name: String) {{ Page(perPage: 8) {{ media(search: $name, type: MANGA) {{ {WHOLE} }} }} }}"
        );
        let mut data = self.ask(&query, json!({ "name": name })).await?;
        read(data["Page"]["media"].take())
    }

    /// Say something of a work. Returns the line as it stands now, without its work.
    pub async fn tell(&self, work: i64, tell: &Tell) -> Result<Line, ListError> {
        let said: Vec<(&str, &str, Value)> = [
            tell.status
                .map(|s| ("status", "MediaListStatus", json!(s.name()))),
            tell.chapter.map(|n| ("progress", "Int", json!(n))),
            tell.volume.map(|n| ("progressVolumes", "Int", json!(n))),
            tell.halves.map(|n| ("scoreRaw", "Int", json!(n * 10))),
        ]
        .into_iter()
        .flatten()
        .collect();
        let kinds: String = said
            .iter()
            .map(|(n, k, _)| format!(", ${n}: {k}"))
            .collect();
        let names: String = said.iter().map(|(n, ..)| format!(", {n}: ${n}")).collect();
        let query = format!(
            "mutation ($mediaId: Int{kinds}) {{ SaveMediaListEntry(mediaId: $mediaId{names}) {{ {LINE} }} }}"
        );
        let mut variables = json!({ "mediaId": work });
        for (name, _, value) in said {
            variables[name] = value;
        }
        let mut data = self.ask(&query, variables).await?;
        Ok(read::<RawLine>(data["SaveMediaListEntry"].take())?.read())
    }

    /// Take a line off the list.
    pub async fn forget(&self, line: i64) -> Result<(), ListError> {
        let query = "mutation ($id: Int) { DeleteMediaListEntry(id: $id) { deleted } }";
        self.ask(query, json!({ "id": line })).await.map(|_| ())
    }
}

fn read<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, ListError> {
    serde_json::from_value(value).map_err(|e| ListError::Unreadable(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::halves;

    #[test]
    fn a_score_out_of_a_hundred_is_half_stars() {
        let told: Vec<Option<i64>> = [0.0, 1.0, 14.0, 15.0, 85.0, 84.0, 100.0]
            .map(halves)
            .to_vec();
        let stars = [None, Some(1), Some(1), Some(2), Some(9), Some(8), Some(10)];
        assert_eq!(told, stars);
    }
}
