//! TMDB, with the viewer's own key (ADR-0013, ADR-0027: optional, per profile, none ships).
//!
//! Phase 16 uses it for one thing the offline catalogue cannot know: what is in cinemas and
//! on the air **now** (IMDb's datasets carry years, not release dates). Each title comes back
//! as TMDB's id, so its IMDb id is asked for separately, and the catalogue matches on that.
//! Everything that needs TMDB degrades to the offline catalogue without it.

use std::sync::Arc;

use serde::Deserialize;

use crate::transport::{Request, Transport};

const BASE: &str = "https://api.themoviedb.org/3";
/// A page of results is a few kilobytes; nothing here is large.
const MAX_BODY: usize = 1 << 20;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum TmdbError {
    #[error("TMDB did not accept that key")]
    BadKey,
    #[error("TMDB could not be reached: {0}")]
    Unavailable(String),
}

/// What is showing now, by kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Now {
    /// Films in cinemas.
    Films,
    /// Series airing this week.
    Series,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    results: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    id: i64,
}

#[derive(Deserialize)]
struct External {
    imdb_id: Option<String>,
}

#[derive(Deserialize)]
struct Found {
    #[serde(default)]
    movie_results: Vec<Posted>,
    #[serde(default)]
    tv_results: Vec<Posted>,
}

#[derive(Deserialize)]
struct Posted {
    #[serde(default)]
    id: Option<i64>,
    poster_path: Option<String>,
    #[serde(default)]
    backdrop_path: Option<String>,
    #[serde(default)]
    overview: Option<String>,
}

/// Only an IMDb id (`tt` and digits) goes into a request path.
fn is_imdb_id(id: &str) -> bool {
    id.len() > 2 && id.starts_with("tt") && id[2..].bytes().all(|b| b.is_ascii_digit())
}

/// TMDB's image server, at a width that suits a 176–236 px card at 125% (Phase 16).
pub const POSTER_BASE: &str = "https://image.tmdb.org/t/p/w342";

/// A cast member's photo beside their name on a title's page (Appendix F, I80).
pub const PROFILE_BASE: &str = "https://image.tmdb.org/t/p/w185";

/// One cast member as TMDB's credits list them.
#[derive(Debug, Deserialize)]
struct Cast {
    name: String,
    #[serde(default)]
    profile_path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Credits {
    #[serde(default)]
    cast: Vec<Cast>,
}

/// Who shows a title in one country, as TMDB passes on JustWatch's list (ADR-0069).
#[derive(Debug, Default, Deserialize)]
struct Offered {
    #[serde(default)]
    link: String,
    #[serde(default)]
    flatrate: Vec<Provider>,
    #[serde(default)]
    free: Vec<Provider>,
    #[serde(default)]
    ads: Vec<Provider>,
    #[serde(default)]
    rent: Vec<Provider>,
    #[serde(default)]
    buy: Vec<Provider>,
}

#[derive(Debug, Deserialize)]
struct Provider {
    provider_name: String,
}

#[derive(Debug, Deserialize)]
struct Offers {
    #[serde(default)]
    results: std::collections::HashMap<String, Offered>,
}

/// One service showing a title: its name, on what terms, and the page that leads to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Showing {
    pub name: String,
    pub terms: String,
    pub url: String,
}

/// A still across the top of a title's page (round 9, ADR-0052): wide enough for the page at 150%.
pub const BACKDROP_BASE: &str = "https://image.tmdb.org/t/p/w1280";

pub struct Tmdb {
    transport: Arc<dyn Transport>,
    key: String,
}

impl Tmdb {
    pub fn new(transport: Arc<dyn Transport>, key: impl Into<String>) -> Self {
        Self {
            transport,
            key: key.into(),
        }
    }

    async fn get(&self, path: &str) -> Result<String, TmdbError> {
        let sep = if path.contains('?') { '&' } else { '?' };
        let url = format!("{BASE}{path}{sep}api_key={}", self.key);
        let r = self
            .transport
            .send(Request::get(url).limit(MAX_BODY))
            .await
            .map_err(|e| TmdbError::Unavailable(e.to_string()))?;
        match r.status {
            200 => Ok(r.body),
            401 => Err(TmdbError::BadKey),
            s => Err(TmdbError::Unavailable(format!("TMDB answered {s}"))),
        }
    }

    /// Whether the key is accepted: one small request.
    pub async fn check(&self) -> Result<(), TmdbError> {
        self.get("/configuration").await.map(|_| ())
    }

    /// TMDB's ids of what is showing now: the first `pages` pages (twenty a page).
    pub async fn now(&self, what: Now, pages: u32) -> Result<Vec<i64>, TmdbError> {
        let path = match what {
            Now::Films => "/movie/now_playing",
            Now::Series => "/tv/on_the_air",
        };
        let mut ids = Vec::new();
        for page in 1..=pages.max(1) {
            let body = self.get(&format!("{path}?page={page}")).await?;
            let p: Page = serde_json::from_str(&body)
                .map_err(|e| TmdbError::Unavailable(format!("now: {e}")))?;
            ids.extend(p.results.into_iter().map(|i| i.id));
        }
        Ok(ids)
    }

    /// The IMDb id TMDB holds for one of its titles, if it holds one.
    pub async fn imdb_id(&self, what: Now, tmdb_id: i64) -> Result<Option<String>, TmdbError> {
        let kind = match what {
            Now::Films => "movie",
            Now::Series => "tv",
        };
        let body = self.get(&format!("/{kind}/{tmdb_id}/external_ids")).await?;
        let e: External = serde_json::from_str(&body)
            .map_err(|e| TmdbError::Unavailable(format!("external ids: {e}")))?;
        Ok(e.imdb_id.filter(|i| i.starts_with("tt")))
    }

    /// The poster of a title, by its IMDb id, as an address on TMDB's image server (Phase 16,
    /// artwork with the profile's own key). `None` when TMDB has the title but no poster.
    pub async fn poster_url(&self, imdb_id: &str) -> Result<Option<String>, TmdbError> {
        self.image_url(imdb_id, |p| p.poster_path, POSTER_BASE)
            .await
    }

    /// A title's backdrop, a wide still, by its IMDb id (round 9, ADR-0052). `None` when TMDB
    /// has the title but no still.
    pub async fn backdrop_url(&self, imdb_id: &str) -> Result<Option<String>, TmdbError> {
        self.image_url(imdb_id, |p| p.backdrop_path, BACKDROP_BASE)
            .await
    }

    /// One of a title's images, found by IMDb id: only an IMDb id goes into the request, and
    /// only a plain path on TMDB's image server comes out.
    async fn image_url(
        &self,
        imdb_id: &str,
        pick: fn(Posted) -> Option<String>,
        base: &str,
    ) -> Result<Option<String>, TmdbError> {
        if !is_imdb_id(imdb_id) {
            return Ok(None);
        }
        let body = self
            .get(&format!("/find/{imdb_id}?external_source=imdb_id"))
            .await?;
        let f: Found = serde_json::from_str(&body)
            .map_err(|e| TmdbError::Unavailable(format!("find: {e}")))?;
        Ok(f.movie_results
            .into_iter()
            .chain(f.tv_results)
            .find_map(pick)
            .filter(|p| p.starts_with('/') && !p.contains(".."))
            .map(|p| format!("{base}{p}")))
    }

    /// A title's overview, its story in a paragraph, by IMDb id (ADR-0054: what a title the
    /// catalogue just gained means). `None` when TMDB has no such title or no overview.
    pub async fn overview(&self, imdb_id: &str) -> Result<Option<String>, TmdbError> {
        if !is_imdb_id(imdb_id) {
            return Ok(None);
        }
        let body = self
            .get(&format!("/find/{imdb_id}?external_source=imdb_id"))
            .await?;
        let f: Found = serde_json::from_str(&body)
            .map_err(|e| TmdbError::Unavailable(format!("find: {e}")))?;
        Ok(f.movie_results
            .into_iter()
            .chain(f.tv_results)
            .find_map(|p| p.overview)
            .map(|o| o.trim().to_string())
            .filter(|o| !o.is_empty()))
    }

    /// One season of a TMDB series as TMDB numbers it (Appendix F, I30): each episode's number and the IMDb id TMDB
    /// holds for it. A show IMDb splits where TMDB does not (Twin Peaks' 2017 run, IMDb's own series, TMDB's season
    /// 3) is mapped through these ids. One request for the season, then one for each episode's ids.
    pub async fn season_imdb_ids(
        &self,
        tv_id: i64,
        season: i64,
    ) -> Result<Vec<(i64, Option<String>)>, TmdbError> {
        #[derive(serde::Deserialize)]
        struct Season {
            #[serde(default)]
            episodes: Vec<SeasonEpisode>,
        }
        #[derive(serde::Deserialize)]
        struct SeasonEpisode {
            episode_number: Option<i64>,
        }
        let body = self.get(&format!("/tv/{tv_id}/season/{season}")).await?;
        let s: Season = serde_json::from_str(&body)
            .map_err(|e| TmdbError::Unavailable(format!("season: {e}")))?;
        let mut out = Vec::new();
        for n in s.episodes.into_iter().filter_map(|e| e.episode_number) {
            let body = self
                .get(&format!(
                    "/tv/{tv_id}/season/{season}/episode/{n}/external_ids"
                ))
                .await?;
            let e: External = serde_json::from_str(&body)
                .map_err(|e| TmdbError::Unavailable(format!("episode ids: {e}")))?;
            out.push((n, e.imdb_id.filter(|i| is_imdb_id(i))));
        }
        Ok(out)
    }

    /// A title's own TMDB id by its IMDb id, and whether TMDB files it as a film or a series
    /// (their ids are separate spaces).
    pub async fn find(&self, imdb_id: &str) -> Result<Option<(Now, i64)>, TmdbError> {
        if !is_imdb_id(imdb_id) {
            return Ok(None);
        }
        let body = self
            .get(&format!("/find/{imdb_id}?external_source=imdb_id"))
            .await?;
        let f: Found = serde_json::from_str(&body)
            .map_err(|e| TmdbError::Unavailable(format!("find: {e}")))?;
        Ok(f.movie_results
            .into_iter()
            .find_map(|p| p.id)
            .map(|id| (Now::Films, id))
            .or_else(|| {
                f.tv_results
                    .into_iter()
                    .find_map(|p| p.id)
                    .map(|id| (Now::Series, id))
            }))
    }

    /// The cast's photos for a title, by its IMDb id (Appendix F, I80, the profile's own key): each name TMDB lists
    /// with a photo, and the photo's address on TMDB's image server, in billing order. Only an IMDb id goes in;
    /// only plain image paths come out.
    pub async fn cast_photos(&self, imdb_id: &str) -> Result<Vec<(String, String)>, TmdbError> {
        let Some((what, id)) = self.find(imdb_id).await? else {
            return Ok(Vec::new());
        };
        let kind = match what {
            Now::Films => "movie",
            Now::Series => "tv",
        };
        let body = self.get(&format!("/{kind}/{id}/credits")).await?;
        let c: Credits = serde_json::from_str(&body)
            .map_err(|e| TmdbError::Unavailable(format!("credits: {e}")))?;
        Ok(c.cast
            .into_iter()
            .filter_map(|m| {
                let p = m.profile_path?;
                (p.starts_with('/') && !p.contains(".."))
                    .then(|| (m.name, format!("{PROFILE_BASE}{p}")))
            })
            .collect())
    }

    /// The services showing a title in `country` (two letters, as Windows gives it), the ones already paid for first,
    /// each once with everything it offers (ADR-0069). TMDB gives one page for them all, which leads to each. The list
    /// is JustWatch's, and must be shown as theirs.
    pub async fn showing(&self, imdb_id: &str, country: &str) -> Result<Vec<Showing>, TmdbError> {
        let Some((what, id)) = self.find(imdb_id).await? else {
            return Ok(Vec::new());
        };
        let kind = match what {
            Now::Films => "movie",
            Now::Series => "tv",
        };
        let body = self.get(&format!("/{kind}/{id}/watch/providers")).await?;
        let mut all: Offers = serde_json::from_str(&body)
            .map_err(|e| TmdbError::Unavailable(format!("watch providers: {e}")))?;
        let here = all.results.remove(country).unwrap_or_default();
        if !here.link.starts_with("https://www.themoviedb.org/") {
            return Ok(Vec::new());
        }
        let mut out: Vec<Showing> = Vec::new();
        for (terms, providers) in [
            ("Subscription", here.flatrate),
            ("Free", here.free),
            ("Free with ads", here.ads),
            ("Rent", here.rent),
            ("Buy", here.buy),
        ] {
            for p in providers {
                match out.iter_mut().find(|s| s.name == p.provider_name) {
                    Some(s) => s.terms = format!("{}, {}", s.terms, terms.to_lowercase()),
                    None => out.push(Showing {
                        name: p.provider_name,
                        terms: terms.to_string(),
                        url: here.link.clone(),
                    }),
                }
            }
        }
        Ok(out)
    }

    /// What TMDB recommends beside a title (ADR-0054 step 3, the profile's own key): its
    /// first page, best first, as TMDB ids of the same kind.
    pub async fn recommendations(&self, what: Now, tmdb_id: i64) -> Result<Vec<i64>, TmdbError> {
        let kind = match what {
            Now::Films => "movie",
            Now::Series => "tv",
        };
        let body = self
            .get(&format!("/{kind}/{tmdb_id}/recommendations?page=1"))
            .await?;
        let page: Page = serde_json::from_str(&body)
            .map_err(|e| TmdbError::Unavailable(format!("recommendations: {e}")))?;
        Ok(page.results.into_iter().map(|r| r.id).collect())
    }

    /// What is showing now, as IMDb ids, in TMDB's order (most popular first).
    pub async fn now_imdb(&self, what: Now, pages: u32) -> Result<Vec<String>, TmdbError> {
        let mut out = Vec::new();
        for id in self.now(what, pages).await? {
            if let Some(imdb) = self.imdb_id(what, id).await? {
                out.push(imdb);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{FakeTransport, Response};

    // Obviously not a key: valid in shape, so scanners and readers are not misled.
    const KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn client(fake: &Arc<FakeTransport>) -> Tmdb {
        Tmdb::new(fake.clone() as Arc<dyn Transport>, KEY)
    }

    #[tokio::test]
    async fn a_season_comes_back_as_numbers_and_imdb_ids() {
        let fake = Arc::new(FakeTransport::new());
        // Last pushed, first answered: the season, then each episode's ids in turn.
        fake.push(Response::new(200, r#"{"imdb_id":"not an id"}"#));
        fake.push(Response::new(200, r#"{"imdb_id":null}"#));
        fake.push(Response::new(200, r#"{"imdb_id":"tt0000101"}"#));
        fake.push(Response::new(
            200,
            r#"{"episodes":[{"episode_number":1},{"episode_number":2},{"episode_number":3}]}"#,
        ));
        let got = client(&fake).season_imdb_ids(1920, 3).await.unwrap();
        assert_eq!(
            got,
            vec![(1, Some("tt0000101".into())), (2, None), (3, None)]
        );
        let asked: Vec<String> = fake
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.url.clone())
            .collect();
        assert!(asked[0].starts_with("https://api.themoviedb.org/3/tv/1920/season/3?"));
        assert!(asked[3].contains("/tv/1920/season/3/episode/3/external_ids"));
    }

    #[tokio::test]
    async fn a_key_is_checked_and_a_refused_one_says_so() {
        let fake = Arc::new(FakeTransport::new());
        fake.push(Response::new(200, "{}"));
        assert_eq!(client(&fake).check().await, Ok(()));
        fake.push(Response::new(401, "{}"));
        assert_eq!(client(&fake).check().await, Err(TmdbError::BadKey));
    }

    #[tokio::test]
    async fn what_is_showing_now_comes_back_as_imdb_ids_in_order() {
        let fake = Arc::new(FakeTransport::new());
        // The fake answers last pushed first: the external ids, then the page.
        fake.push(Response::new(200, r#"{"imdb_id":"tt0000002"}"#));
        fake.push(Response::new(200, r#"{"imdb_id":null}"#));
        fake.push(Response::new(200, r#"{"imdb_id":"tt0000001"}"#));
        fake.push(Response::new(
            200,
            r#"{"results":[{"id":11},{"id":12},{"id":13}]}"#,
        ));
        let got = client(&fake).now_imdb(Now::Films, 1).await.unwrap();
        assert_eq!(
            got,
            ["tt0000001", "tt0000002"],
            "a title without an IMDb id is left out"
        );
        let asked: Vec<String> = fake
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.url.clone())
            .collect();
        assert!(
            asked[0].starts_with("https://api.themoviedb.org/3/movie/now_playing?page=1&api_key=")
        );
        assert!(asked[1].contains("/movie/11/external_ids?api_key="));
    }

    #[tokio::test]
    async fn a_title_is_found_then_its_recommendations_are_asked() {
        let fake = Arc::new(FakeTransport::new());
        fake.push(Response::new(200, r#"{"results":[{"id":31},{"id":32}]}"#));
        fake.push(Response::new(
            200,
            r#"{"movie_results":[],"tv_results":[{"id":77,"poster_path":null}]}"#,
        ));
        let tmdb = client(&fake);
        let found = tmdb.find("tt0000001").await.unwrap();
        assert_eq!(found, Some((Now::Series, 77)));
        let (what, id) = found.unwrap();
        assert_eq!(tmdb.recommendations(what, id).await.unwrap(), vec![31, 32]);
        let asked: Vec<String> = fake
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.url.clone())
            .collect();
        assert!(asked[1]
            .starts_with("https://api.themoviedb.org/3/tv/77/recommendations?page=1&api_key="));
        assert_eq!(
            tmdb.find("nm0000001").await.unwrap(),
            None,
            "not an IMDb id"
        );
    }

    #[tokio::test]
    async fn a_titles_services_are_this_countrys_each_once_paid_for_first() {
        const OFFERS: &str = r#"{"id":77,"results":{
            "MY":{"link":"https://www.themoviedb.org/tv/77/watch?locale=MY",
                  "buy":[{"provider_name":"Shop","provider_id":1}],
                  "rent":[{"provider_name":"Shop"},{"provider_name":"Kiosk"}],
                  "flatrate":[{"provider_name":"Example Plus","logo_path":"/x.jpg"}]},
            "US":{"link":"https://www.themoviedb.org/tv/77/watch?locale=US","ads":[{"provider_name":"Elsewhere"}]},
            "XX":{"link":"https://evil.example/","flatrate":[{"provider_name":"Odd"}]}}}"#;
        const FOUND: &str = r#"{"movie_results":[],"tv_results":[{"id":77}]}"#;
        let ask = |country: &'static str| async move {
            let fake = Arc::new(FakeTransport::new());
            fake.push(Response::new(200, OFFERS));
            fake.push(Response::new(200, FOUND));
            let said = client(&fake).showing("tt0000001", country).await.unwrap();
            let url = fake.requests.lock().unwrap()[1].url.clone();
            assert!(url.starts_with("https://api.themoviedb.org/3/tv/77/watch/providers?api_key="));
            said.into_iter()
                .map(|s| (s.name, s.terms))
                .collect::<Vec<_>>()
        };
        let two = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            ask("MY").await,
            [
                two("Example Plus", "Subscription"),
                two("Shop", "Rent, buy"),
                two("Kiosk", "Rent"),
            ]
        );
        assert_eq!(ask("US").await, [two("Elsewhere", "Free with ads")]);
        assert!(ask("FR").await.is_empty(), "nowhere in France");
        assert!(ask("XX").await.is_empty(), "a page that is not TMDB's");
    }

    #[tokio::test]
    async fn a_titles_cast_photos_come_from_its_credits_by_name() {
        // Appendix F, I80: found by IMDb id, then the film's credits; no photo, no entry; an odd path, none.
        let fake = Arc::new(FakeTransport::new());
        fake.push(Response::new(
            200,
            r#"{"cast":[{"name":"Janet Gaynor","profile_path":"/jg.jpg"},{"name":"George O'Brien","profile_path":null},
               {"name":"Margaret Livingston","profile_path":"/../x.jpg"},{"name":"Bodil Rosing","profile_path":"/br.jpg"}]}"#,
        ));
        fake.push(Response::new(
            200,
            r#"{"movie_results":[{"id":631}],"tv_results":[]}"#,
        ));
        let photos = client(&fake).cast_photos("tt0018455").await.unwrap();
        assert_eq!(
            photos,
            vec![
                ("Janet Gaynor".to_string(), format!("{PROFILE_BASE}/jg.jpg")),
                ("Bodil Rosing".to_string(), format!("{PROFILE_BASE}/br.jpg")),
            ]
        );
        let asked: Vec<String> = fake
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.url.clone())
            .collect();
        assert!(asked[1].contains("/movie/631/credits"), "{asked:?}");
        assert!(client(&fake)
            .cast_photos("not an id")
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn an_overview_is_found_by_imdb_id() {
        let fake = Arc::new(FakeTransport::new());
        fake.push(Response::new(
            200,
            r#"{"movie_results":[{"poster_path":null,"overview":"  A ferryman keeps a promise.  "}],"tv_results":[]}"#,
        ));
        assert_eq!(
            client(&fake)
                .overview("tt0000001")
                .await
                .unwrap()
                .as_deref(),
            Some("A ferryman keeps a promise.")
        );
        fake.push(Response::new(
            200,
            r#"{"movie_results":[],"tv_results":[]}"#,
        ));
        assert_eq!(client(&fake).overview("tt0000002").await.unwrap(), None);
        // Not an IMDb id: nothing is asked.
        assert_eq!(client(&fake).overview("../x").await.unwrap(), None);
        let asked = fake.requests.lock().unwrap().len();
        assert_eq!(asked, 2);
        assert!(fake.requests.lock().unwrap()[0]
            .url
            .contains("/find/tt0000001?external_source=imdb_id&api_key="));
    }

    #[tokio::test]
    async fn a_poster_is_found_by_imdb_id_and_nothing_else_is_asked() {
        let fake = Arc::new(FakeTransport::new());
        fake.push(Response::new(
            200,
            r#"{"movie_results":[],"tv_results":[{"poster_path":"/abc.jpg"}]}"#,
        ));
        let got = client(&fake).poster_url("tt0098936").await.unwrap();
        assert_eq!(
            got.as_deref(),
            Some("https://image.tmdb.org/t/p/w342/abc.jpg")
        );
        let asked = fake.requests.lock().unwrap()[0].url.clone();
        assert!(asked.starts_with(
            "https://api.themoviedb.org/3/find/tt0098936?external_source=imdb_id&api_key="
        ));
        // Not an IMDb id: nothing is asked at all.
        assert_eq!(client(&fake).poster_url("../config").await.unwrap(), None);
        assert_eq!(fake.requests.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_backdrop_is_found_by_imdb_id_at_the_wide_size() {
        let fake = Arc::new(FakeTransport::new());
        // The fake answers last-pushed first.
        fake.push(Response::new(
            200,
            r#"{"movie_results":[{"poster_path":"/p.jpg","backdrop_path":"/../x"}],"tv_results":[]}"#,
        ));
        fake.push(Response::new(
            200,
            r#"{"movie_results":[{"poster_path":"/p.jpg","backdrop_path":"/wide.jpg"}],"tv_results":[]}"#,
        ));
        let got = client(&fake).backdrop_url("tt0105665").await.unwrap();
        assert_eq!(
            got.as_deref(),
            Some("https://image.tmdb.org/t/p/w1280/wide.jpg")
        );
        // A path that leaves the image server's folder is not followed.
        assert_eq!(client(&fake).backdrop_url("tt0105665").await.unwrap(), None);
    }
}
