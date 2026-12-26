//! AniList (`SPEC.md` Phase 4).
//!
//! # Why this client first
//!
//! **AniList needs no key.** ADR-0027 makes every key per-user and optional, so
//! AniList is the one enrichment source that works for everybody on first run. It
//! also answers two things nothing else does:
//!
//! - **romaji, english and native titles as asserted facts** (§6.2), rather than the
//!   script heuristic `title.akas` forces on us;
//! - **airing schedules** — the next episode's air time — which is the missing half
//!   of the weekly-TV freshness problem in `docs/specs/catalogue-freshness.md`.
//!
//! # It is GraphQL, which changes one thing
//!
//! Every request is a `POST` to the same URL with a different body, so **the URL is
//! useless as a cache key** — every AniList response would overwrite the last one.
//! The key is the endpoint plus a readable description of the operation, so
//! `https://graphql.anilist.co#Media(id:5114)`.
//!
//! Readable rather than a hash on purpose: the cache is a table in the user's own
//! database, and being able to see what is in it — by eye, in a query — is worth
//! more than the few bytes a digest would save.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Duration;

use serde::Deserialize;

use crate::backoff::{self, Backoff};
use crate::cache::Resource;
use crate::limiter::{Limit, RateLimiter};
use crate::store::{CacheStore, Store};
use crate::transport::{Request, Transport, TransportError};

/// `anilist.co` is on `tools/guard/allowlist.txt` as a metadata source (ADR-0010).
pub const ENDPOINT: &str = "https://graphql.anilist.co";
pub const HOST: &str = "graphql.anilist.co";

/// AniList documents 90 requests per minute.
///
/// It has run degraded at a third of that for long periods, which is exactly what
/// `Retry-After` is for: the limiter is penalised from the response rather than
/// guessing a lower number here and being permanently slow for nothing.
pub fn default_limit() -> Limit {
    Limit::per_window(90, Duration::from_secs(60))
}

#[derive(Debug, thiserror::Error)]
pub enum AniListError {
    #[error("anilist transport: {0}")]
    Transport(#[from] TransportError),
    #[error("anilist returned {status}: {body}")]
    Status { status: u16, body: String },
    #[error("anilist response was not the shape we expected: {0}")]
    Shape(String),
    #[error("anilist: {0}")]
    Api(String),
}

/// One title, as AniList knows it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Media {
    pub id: i64,
    /// MAL's id for the same title, when AniList has it. The cross-mapping subtask
    /// (4.5) needs this and nothing else provides it for free.
    #[serde(rename = "idMal")]
    pub id_mal: Option<i64>,
    pub title: Titles,
    /// `TV`, `MOVIE`, `OVA`, `ONA`, `SPECIAL`, `MUSIC`.
    pub format: Option<String>,
    /// `FINISHED`, `RELEASING`, `NOT_YET_RELEASED`, `CANCELLED`, `HIATUS`.
    pub status: Option<String>,
    pub episodes: Option<i64>,
    #[serde(rename = "seasonYear")]
    pub season_year: Option<i64>,
    /// The next episode and when it airs. `None` for anything finished — which is
    /// the honest answer, not a gap.
    #[serde(rename = "nextAiringEpisode")]
    pub next_airing: Option<AiringEpisode>,
    /// ISO 3166 country of production (`JP`, `KR`, `CN`, `TW`).
    #[serde(rename = "countryOfOrigin", default)]
    pub country_of_origin: Option<String>,
}

/// The three title forms §6.2 names.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Titles {
    pub romaji: Option<String>,
    pub english: Option<String>,
    pub native: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AiringEpisode {
    /// Unix seconds.
    #[serde(rename = "airingAt")]
    pub airing_at: i64,
    /// Seconds from now. AniList computes this server-side, so it is not subject to
    /// the client's clock being wrong.
    #[serde(rename = "timeUntilAiring")]
    pub time_until_airing: i64,
    pub episode: i64,
}

impl Media {
    /// Is this a series or a film, in `media_kind` terms (ADR-0025)?
    ///
    /// AniList's `format` is authoritative here in a way IMDb's `titleType` is not:
    /// this is where a title becomes `anime_film` or `anime_series` rather than
    /// plain `film`, and it is a fact rather than an inference from country or genre.
    pub fn media_kind(&self) -> &'static str {
        match self.format.as_deref() {
            Some("MOVIE") => "anime_film",
            _ => "anime_series",
        }
    }

    /// Currently airing, so its schedule is worth polling.
    pub fn is_releasing(&self) -> bool {
        self.status.as_deref() == Some("RELEASING")
    }

    /// The language of the original soundtrack, from where it was made: what tells a
    /// dub from the original (SPEC.md Phase 9). Only the countries whose animation has
    /// one language; anywhere else is `None` rather than a guess.
    pub fn original_language(&self) -> Option<&'static str> {
        match self.country_of_origin.as_deref()? {
            "JP" => Some("ja"),
            "KR" => Some("ko"),
            "CN" | "TW" => Some("zh"),
            _ => None,
        }
    }
}

const MEDIA_FIELDS: &str = "
    id
    idMal
    title { romaji english native }
    format
    status
    episodes
    seasonYear
    nextAiringEpisode { airingAt timeUntilAiring episode }
    countryOfOrigin
";

/// How the client holds its transport.
///
/// Borrowed is right for a test, which builds a `FakeTransport` on the stack and
/// wants it back afterwards to assert on what was requested. Owned is right for
/// anything that must outlive its caller's stack frame — a background ingestion step,
/// and from Phase 11 a client living in Tauri's managed state, neither of which can
/// hold a borrow of anything.
enum TransportRef<'a> {
    Borrowed(&'a dyn Transport),
    Owned(std::sync::Arc<dyn Transport>),
}

impl TransportRef<'_> {
    fn get(&self) -> &dyn Transport {
        match self {
            TransportRef::Borrowed(t) => *t,
            TransportRef::Owned(t) => t.as_ref(),
        }
    }
}

pub struct AniList<'a> {
    transport: TransportRef<'a>,
    /// Optional, so the client is usable in a test or a context with no database.
    cache: Option<&'a CacheStore<'a>>,
    limiter: RateLimiter,
    backoff: Backoff,
}

impl<'a> AniList<'a> {
    pub async fn new(transport: &'a dyn Transport) -> Self {
        let limiter = RateLimiter::new();
        limiter.configure(HOST, default_limit()).await;
        Self {
            transport: TransportRef::Borrowed(transport),
            cache: None,
            limiter,
            backoff: Backoff::default(),
        }
    }

    /// A client that owns its transport, and so borrows nothing.
    ///
    /// `AniList<'static>` can be put in an `Arc` and shared with a spawned task or a
    /// long-running job step. The borrowing constructor cannot, and the error when it
    /// is tried is an unhelpful lifetime one rather than an obvious missing feature.
    pub async fn owned(transport: std::sync::Arc<dyn Transport>) -> AniList<'static> {
        let limiter = RateLimiter::new();
        limiter.configure(HOST, default_limit()).await;
        AniList {
            transport: TransportRef::Owned(transport),
            cache: None,
            limiter,
            backoff: Backoff::default(),
        }
    }

    /// Read and write through a cache.
    ///
    /// Without one the client still works and simply talks to the network every
    /// time — which is right for a test, and wrong for the application.
    pub fn with_cache(mut self, cache: &'a CacheStore<'a>) -> Self {
        self.cache = Some(cache);
        self
    }

    /// Share a limiter with the other clients. The limit is per host, so this only
    /// matters when something else also talks to AniList — but taking a shared one
    /// is what makes that correct by construction rather than by luck.
    pub async fn with_limiter(transport: &'a dyn Transport, limiter: RateLimiter) -> Self {
        limiter.configure(HOST, default_limit()).await;
        Self {
            transport: TransportRef::Borrowed(transport),
            cache: None,
            limiter,
            backoff: Backoff::default(),
        }
    }

    /// One title by AniList id.
    pub async fn media(&self, id: i64) -> Result<Option<Media>, AniListError> {
        let query =
            format!("query ($id: Int) {{ Media(id: $id, type: ANIME) {{ {MEDIA_FIELDS} }} }}");
        self.media_query(
            &key(&format!("Media(id:{id})")),
            Resource::Detail,
            &query,
            &format!(r#"{{"id":{id}}}"#),
        )
        .await
    }

    /// Up to 50 anime by AniList id, with their descriptions as plain text ([`plain`]):
    /// ADR-0054, what an anime the catalogue just gained means, with no key.
    pub async fn descriptions(&self, ids: &[i64]) -> Result<Vec<(i64, String)>, AniListError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids = &ids[..ids.len().min(50)];
        let query = "query ($ids: [Int]) { Page(perPage: 50) { \
                     media(id_in: $ids, type: ANIME) { id description(asHtml: false) } } }";
        let variables = serde_json::json!({ "ids": ids }).to_string();
        let body = format!(
            r#"{{"query":{},"variables":{variables}}}"#,
            json_string(query)
        );
        let response = self.execute(&body).await?;

        #[derive(Deserialize)]
        struct Described {
            id: i64,
            description: Option<String>,
        }
        #[derive(Deserialize)]
        struct Described50 {
            media: Vec<Described>,
        }
        #[derive(Deserialize)]
        struct Data {
            #[serde(rename = "Page")]
            page: Described50,
        }
        let parsed: GraphQlResponse<Data> = serde_json::from_str(&response.body)
            .map_err(|e| AniListError::Shape(format!("{e}: {}", truncate(&response.body))))?;
        if let Some(errors) = parsed.errors {
            return Err(AniListError::Api(
                errors
                    .iter()
                    .map(|e| e.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; "),
            ));
        }
        Ok(parsed
            .data
            .map(|d| d.page.media)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|m| Some((m.id, plain(m.description.as_deref()?)?)))
            .collect())
    }

    /// The community's recommendations for up to 50 anime, manga or light novels (ADR-0054 step 3, no key): for each,
    /// the titles its people recommend with their vote, best first, at most ten, leaving out the ones voted down. An
    /// anime's are anime and a manga's are manga or novels; the two share one row of ids, so nothing says which is asked.
    pub async fn recommendations(
        &self,
        ids: &[i64],
    ) -> Result<Vec<(i64, Vec<(i64, i64)>)>, AniListError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids = &ids[..ids.len().min(50)];
        let query = "query ($ids: [Int]) { Page(perPage: 50) { \
                     media(id_in: $ids) { id \
                     recommendations(sort: RATING_DESC, perPage: 10) { \
                     nodes { rating mediaRecommendation { id } } } } } }";
        let variables = serde_json::json!({ "ids": ids }).to_string();
        let body = format!(
            r#"{{"query":{},"variables":{variables}}}"#,
            json_string(query)
        );
        let response = self.execute(&body).await?;

        #[derive(Deserialize)]
        struct Target {
            id: i64,
        }
        #[derive(Deserialize)]
        struct Node {
            rating: Option<i64>,
            #[serde(rename = "mediaRecommendation")]
            target: Option<Target>,
        }
        #[derive(Deserialize)]
        struct Nodes {
            nodes: Vec<Node>,
        }
        #[derive(Deserialize)]
        struct Recommended {
            id: i64,
            recommendations: Option<Nodes>,
        }
        #[derive(Deserialize)]
        struct Fifty {
            media: Vec<Recommended>,
        }
        #[derive(Deserialize)]
        struct Data {
            #[serde(rename = "Page")]
            page: Fifty,
        }
        let parsed: GraphQlResponse<Data> = serde_json::from_str(&response.body)
            .map_err(|e| AniListError::Shape(format!("{e}: {}", truncate(&response.body))))?;
        if let Some(errors) = parsed.errors {
            return Err(AniListError::Api(
                errors
                    .iter()
                    .map(|e| e.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; "),
            ));
        }
        Ok(parsed
            .data
            .map(|d| d.page.media)
            .unwrap_or_default()
            .into_iter()
            .map(|m| {
                let mut recs: Vec<(i64, i64)> = m
                    .recommendations
                    .map(|r| r.nodes)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|n| Some((n.target?.id, n.rating.unwrap_or(0))))
                    .filter(|(_, rating)| *rating > 0)
                    .collect();
                recs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
                (m.id, recs)
            })
            .collect())
    }

    /// One title by MyAnimeList id — the cross-mapping AniList gives away free.
    pub async fn media_by_mal(&self, mal_id: i64) -> Result<Option<Media>, AniListError> {
        let query =
            format!("query ($id: Int) {{ Media(idMal: $id, type: ANIME) {{ {MEDIA_FIELDS} }} }}");
        self.media_query(
            &key(&format!("Media(idMal:{mal_id})")),
            Resource::Detail,
            &query,
            &format!(r#"{{"id":{mal_id}}}"#),
        )
        .await
    }

    /// Search by title. AniList matches romaji, english and native, which is the
    /// behaviour §6.2 wants and is why this beats matching against our own rows.
    pub async fn search(&self, title: &str) -> Result<Option<Media>, AniListError> {
        let query =
            format!("query ($q: String) {{ Media(search: $q, type: ANIME) {{ {MEDIA_FIELDS} }} }}");
        let variables = serde_json::json!({ "q": title }).to_string();
        self.media_query(
            &key(&format!("Media(search:{title})")),
            Resource::Search,
            &query,
            &variables,
        )
        .await
    }

    /// The cached-then-network path, with the cache as the fallback when the
    /// network fails.
    ///
    /// The order is the point. A fresh entry short-circuits before the rate limiter
    /// is even touched. A failure falls back to a stale entry rather than
    /// propagating, because "graceful offline behaviour" means a month-old cast list
    /// beats an error — and the failure is still logged, so it is degraded rather
    /// than hidden.
    /// One page of the anime catalogue, most popular first.
    ///
    /// # AniList stops paginating at 5,000 entries
    ///
    /// Past that depth every request is a `400` — "Page depth exceeds maximum allowed
    /// for API requests (5000 entries)". So an unfiltered popularity sweep can reach
    /// the top 5,000 anime and no further, however patiently it pages. `pageInfo.total`
    /// does not warn you: it reports exactly `5000` for any query, including one whose
    /// real total is far smaller, so it is a trap rather than a bound.
    ///
    /// `season_year` is how the whole catalogue is reachable. Each year holds well
    /// under 5,000 entries, so a per-year sweep never approaches the cap. `None` gives
    /// the unfiltered popularity ordering, which is still the right first pass.
    ///
    /// `per_page` is capped at AniList's maximum of 50 — asking for more is silently
    /// truncated, which would look like the catalogue ending early.
    pub async fn page(
        &self,
        page: i64,
        per_page: i64,
        season_year: Option<i64>,
    ) -> Result<Page, AniListError> {
        let per_page = per_page.clamp(1, 50);
        // The filter is added to the query text rather than always declared, because a
        // declared-but-null `seasonYear` is not the same as an absent one: AniList
        // treats the null as "no filter" on some fields and as "match nothing" on
        // others, and depending on which would be a silent, untestable difference.
        let (declare, filter) = match season_year {
            Some(_) => (", $seasonYear: Int", ", seasonYear: $seasonYear"),
            None => ("", ""),
        };

        // SORTED BY ID WHEN A YEAR IS GIVEN, and the difference is not cosmetic.
        //
        // Offset pagination is only complete while the ordering holds still. Popularity
        // does not: an entry whose rank rises between page 4 being read and page 5
        // being requested moves onto page 4 and is never seen at all. Two full
        // popularity-ordered sweeps four minutes apart in wall-clock terms but
        // seventeen minutes long returned 14,737 and 14,344 entries — a 2.7% spread
        // with no code change between them.
        //
        // Ids are immutable, so an id-ordered sweep is complete by construction rather
        // than by luck. Within a year the two orderings cover the same set; only the
        // ORDER differs, and the order now means "the earlier entry", which is exactly
        // what the caller's first-claim-wins rule wants.
        //
        // The unfiltered pass keeps popularity, because it is capped at 5,000 entries
        // and there the question is which 5,000, not whether the sweep is complete.
        let sort = match season_year {
            Some(_) => "ID",
            None => "POPULARITY_DESC",
        };
        let query = format!(
            "query ($page: Int, $perPage: Int{declare}) {{
                 Page(page: $page, perPage: $perPage) {{
                     pageInfo {{ hasNextPage }}
                     media(type: ANIME{filter}, sort: {sort}) {{ {MEDIA_FIELDS} }}
                 }}
             }}"
        );
        let variables = match season_year {
            Some(year) => {
                format!(r#"{{"page":{page},"perPage":{per_page},"seasonYear":{year}}}"#)
            }
            None => format!(r#"{{"page":{page},"perPage":{per_page}}}"#),
        };
        let cache_key = key(&format!("Page({page},{per_page},{season_year:?})"));

        let body = format!(
            r#"{{"query":{},"variables":{variables}}}"#,
            json_string(&query)
        );

        // Catalogue pages are deliberately NOT cached. They are read once during
        // ingestion, and caching twenty thousand titles' worth of pages would put a
        // second copy of the anime catalogue in the user's database for no benefit.
        let _ = &cache_key;
        let response = self.execute(&body).await?;

        let parsed: GraphQlResponse<PageData> = serde_json::from_str(&response.body)
            .map_err(|e| AniListError::Shape(format!("{e}: {}", truncate(&response.body))))?;

        if let Some(errors) = parsed.errors {
            return Err(AniListError::Api(
                errors
                    .iter()
                    .map(|e| e.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; "),
            ));
        }

        Ok(parsed.data.map(|d| d.page).unwrap_or(Page {
            page_info: PageInfo {
                has_next_page: false,
            },
            media: Vec::new(),
        }))
    }

    async fn media_query(
        &self,
        cache_key: &str,
        resource: Resource,
        query: &str,
        variables: &str,
    ) -> Result<Option<Media>, AniListError> {
        if let Some(cache) = self.cache {
            if let Ok(Some(hit)) = cache.get(cache_key, resource, false, false).await {
                return parse_media(hit.status, &hit.body);
            }
        }

        let body = format!(
            r#"{{"query":{},"variables":{variables}}}"#,
            json_string(query)
        );

        let response = match self.execute(&body).await {
            Ok(response) => response,
            Err(error) => {
                // Serve a stale entry rather than failing. `offline: true` is the
                // right argument here even if the machine has a network — from this
                // caller's point of view the service is unreachable, which is the
                // condition the stale window exists for.
                if let Some(cache) = self.cache {
                    if let Ok(Some(stale)) = cache.get(cache_key, resource, true, false).await {
                        tracing::warn!("anilist unreachable ({error}); serving a stale entry");
                        return parse_media(stale.status, &stale.body);
                    }
                }
                return Err(error);
            }
        };

        if let Some(cache) = self.cache {
            let entry = Store {
                url: cache_key,
                source: "anilist",
                resource,
                status: response.status,
                body: &response.body,
                etag: response.etag(),
                last_modified: response.last_modified(),
            };
            // A cache write that fails must not fail the request that succeeded.
            if let Err(error) = cache.put(entry).await {
                tracing::warn!("anilist response not cached: {error}");
            }
        }

        parse_media(response.status, &response.body)
    }

    /// POST the body, rate-limited, with retries.
    async fn execute(&self, body: &str) -> Result<crate::transport::Response, AniListError> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            self.limiter.acquire(HOST).await;

            let request = Request::post_json(ENDPOINT, body.to_string());
            let outcome = self.transport.get().send(request).await;

            let response = match outcome {
                Ok(response) => response,
                Err(error) => {
                    if !self
                        .backoff
                        .should_retry(attempt, backoff::TRANSPORT_FAILURE)
                    {
                        return Err(error.into());
                    }
                    self.wait(attempt).await;
                    continue;
                }
            };

            if response.status == 429 {
                // The server's own number outranks our model of its limit. Falling
                // back to our backoff when it does not say is the safe direction.
                let wait = response
                    .retry_after()
                    .unwrap_or_else(|| self.backoff.delay_for(attempt + 1));
                self.limiter.penalise(HOST, wait).await;
            }

            if (200..300).contains(&response.status) || response.status == 404 {
                return Ok(response);
            }

            if !self
                .backoff
                .should_retry(attempt, backoff::classify(response.status))
            {
                return Err(AniListError::Status {
                    status: response.status,
                    body: truncate(&response.body),
                });
            }
            self.wait(attempt).await;
        }
    }

    async fn wait(&self, attempt: u32) {
        // Full jitter, sampled from the attempt so the sequence is deterministic per
        // caller but different between concurrent callers. A real RNG here would
        // make the retry path untestable, which is where the storm would hide.
        let sample = jitter_sample(attempt);
        tokio::time::sleep(self.backoff.jittered(attempt + 1, sample)).await;
    }
}

/// Parse a response body, from the network or the cache, identically.
///
/// Shared on purpose: a cached body that parsed differently from a live one would be
/// a bug that only appeared on the second run.
fn parse_media(status: u16, body: &str) -> Result<Option<Media>, AniListError> {
    // AniList reports "not found" as a 404 rather than an empty data field. Treating
    // that as an error would make every miss look like a failure, and a catalogue
    // full of anime we do not have is normal.
    if status == 404 {
        return Ok(None);
    }

    let parsed: GraphQlResponse<MediaData> = serde_json::from_str(body)
        .map_err(|e| AniListError::Shape(format!("{e}: {}", truncate(body))))?;

    if let Some(errors) = parsed.errors {
        let message = errors
            .iter()
            .map(|e| e.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        // A GraphQL "not found" arrives here too, depending on the query shape. It
        // is a miss, not a fault.
        if message.to_ascii_lowercase().contains("not found") {
            return Ok(None);
        }
        return Err(AniListError::Api(message));
    }

    Ok(parsed.data.and_then(|d| d.media))
}

/// The cache key for one operation.
///
/// Every AniList request is a POST to the same URL, so the operation has to be part
/// of the key or each response overwrites the last.
fn key(operation: &str) -> String {
    format!("{ENDPOINT}#{operation}")
}

/// A deterministic pseudo-sample in `[0, 1)`.
///
/// Deterministic on purpose. The point of jitter is that two *different* callers do
/// not collide, and hashing the attempt with the task's address achieves that
/// without making the retry path impossible to test.
fn jitter_sample(attempt: u32) -> f64 {
    let mut hasher = DefaultHasher::new();
    attempt.hash(&mut hasher);
    std::thread::current().id().hash(&mut hasher);
    (hasher.finish() % 1_000) as f64 / 1_000.0
}

#[derive(Debug, Deserialize)]
struct GraphQlResponse<T> {
    data: Option<T>,
    errors: Option<Vec<GraphQlError>>,
}

#[derive(Debug, Deserialize)]
struct GraphQlError {
    message: String,
}

/// An AniList description as plain text: its tags (`<br>`, `<i>`) gone, the closing credit
/// line (`(Source: ...)`) dropped, spaces collapsed. `None` when nothing is left.
pub fn plain(description: &str) -> Option<String> {
    let mut text = String::with_capacity(description.len());
    let mut in_tag = false;
    for c in description.chars() {
        match c {
            '<' => {
                in_tag = true;
                text.push(' ');
            }
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    if let Some(at) = text.rfind("(Source:") {
        text.truncate(at);
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

/// One page of results.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Page {
    #[serde(rename = "pageInfo")]
    pub page_info: PageInfo,
    pub media: Vec<Media>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PageInfo {
    #[serde(rename = "hasNextPage")]
    pub has_next_page: bool,
}

#[derive(Debug, Deserialize)]
struct PageData {
    #[serde(rename = "Page")]
    page: Page,
}

#[derive(Debug, Deserialize)]
struct MediaData {
    #[serde(rename = "Media")]
    media: Option<Media>,
}

/// A JSON string literal, so a query containing quotes or newlines survives.
fn json_string(raw: &str) -> String {
    serde_json::Value::String(raw.to_string()).to_string()
}

fn truncate(body: &str) -> String {
    body.chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_movie_becomes_anime_film_and_everything_else_a_series() {
        // ADR-0025's media_kind. AniList's format is a FACT here, where IMDb's
        // titleType could only ever be an inference about whether a film is anime.
        let media = |format: Option<&str>| Media {
            id: 1,
            id_mal: None,
            title: Titles {
                romaji: None,
                english: None,
                native: None,
            },
            format: format.map(str::to_string),
            status: None,
            episodes: None,
            season_year: None,
            next_airing: None,
            country_of_origin: None,
        };
        assert_eq!(media(Some("MOVIE")).media_kind(), "anime_film");
        assert_eq!(media(Some("TV")).media_kind(), "anime_series");
        assert_eq!(media(Some("ONA")).media_kind(), "anime_series");
        assert_eq!(media(None).media_kind(), "anime_series");
    }

    #[test]
    fn the_original_soundtrack_follows_the_country_of_origin() {
        let media: Media = serde_json::from_str(
            r#"{"id":1,"title":{"romaji":"x","english":null,"native":null},"countryOfOrigin":"JP"}"#,
        )
        .unwrap();
        assert_eq!(media.original_language(), Some("ja"));
        let elsewhere = Media {
            country_of_origin: Some("FR".into()),
            ..media.clone()
        };
        assert_eq!(elsewhere.original_language(), None, "not a guess");
        // Older cached answers have no country at all, and still parse.
        let old: Media =
            serde_json::from_str(r#"{"id":1,"title":{"romaji":"x","english":null,"native":null}}"#)
                .unwrap();
        assert_eq!(old.original_language(), None);
    }

    #[test]
    fn the_documented_limit_is_ninety_a_minute() {
        let limit = default_limit();
        assert_eq!(limit.per_second, 1.5);
        assert_eq!(limit.burst, 90.0);
    }

    #[test]
    fn a_query_containing_quotes_survives_being_embedded() {
        let escaped = json_string("query { Media(search: \"a\\b\") }");
        assert!(escaped.starts_with('"') && escaped.ends_with('"'));
        assert!(serde_json::from_str::<String>(&escaped).is_ok());
    }

    #[test]
    fn a_long_error_body_is_truncated_rather_than_logged_whole() {
        let long = "x".repeat(5_000);
        assert_eq!(truncate(&long).len(), 200);
    }

    #[test]
    fn jitter_stays_in_the_unit_interval() {
        for attempt in 1..10 {
            let sample = jitter_sample(attempt);
            assert!((0.0..1.0).contains(&sample), "{sample} is out of range");
        }
    }
}
