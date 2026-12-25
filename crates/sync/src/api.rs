//! Trakt's API, as this app speaks it (developer.trakt.tv, re-verified 2026-12-25; docs/SETUP.md): JSON over HTTPS,
//! `trakt-api-version: 2`, the person's own client id as `trakt-api-key`, their token as a bearer. Statuses are turned
//! into what the sync does about them: wait (429, with `Retry-After`), stop that kind of write (420, an account
//! limit), sign out (401), try again later (5xx, the network).

use std::time::Duration;

use sinephile_metadata_api::{Request, Response, Transport};

/// Trakt's API and its sign-in service.
pub const API: &str = "https://api.trakt.tv";
pub const AUTH: &str = "https://auth.trakt.tv";
/// How long any one request may take; sync never holds anything up (rule 8).
pub const TIMEOUT: Duration = Duration::from_secs(20);
/// The longest `Retry-After` honoured inside one sync; longer, the write waits for the next sync.
pub const LONGEST_WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TraktError {
    #[error("Trakt could not be reached: {0}")]
    Network(String),
    #[error("Trakt no longer accepts this sign-in; sign in again")]
    SignedOut,
    #[error("Trakt asked to wait {0:?} before the next request")]
    RateLimited(Option<Duration>),
    #[error("Trakt's account limit (lists or items) is reached; it holds no more of these")]
    AccountLimit,
    #[error("this Trakt account is locked")]
    Locked,
    #[error("only a Trakt VIP account can do this")]
    VipOnly,
    #[error("Trakt answered {0}; it is tried again later")]
    Server(u16),
    #[error("Trakt answered {0}: {1}")]
    Refused(u16, String),
    #[error("Trakt's answer could not be read: {0}")]
    Unreadable(String),
    #[error("the database: {0}")]
    Db(String),
}

impl From<sinephile_persistence::DbError> for TraktError {
    fn from(e: sinephile_persistence::DbError) -> Self {
        TraktError::Db(e.to_string())
    }
}

/// What a status means for the sync, or the response when it is a success.
pub fn check(r: Response) -> Result<Response, TraktError> {
    match r.status {
        200..=299 => Ok(r),
        401 => Err(TraktError::SignedOut),
        420 => Err(TraktError::AccountLimit),
        423 => Err(TraktError::Locked),
        426 => Err(TraktError::VipOnly),
        429 => Err(TraktError::RateLimited(r.retry_after())),
        500..=599 => Err(TraktError::Server(r.status)),
        s => Err(TraktError::Refused(s, r.body.chars().take(200).collect())),
    }
}

/// The app's name to Trakt, as its guides ask.
fn agent() -> String {
    format!("sin-e-phile/{}", env!("CARGO_PKG_VERSION"))
}

/// A signed-in conversation with Trakt for one profile.
pub struct Client<'a> {
    http: &'a dyn Transport,
    client_id: String,
    access: String,
}

impl<'a> Client<'a> {
    pub fn new(http: &'a dyn Transport, client_id: &str, access: &str) -> Self {
        Self {
            http,
            client_id: client_id.to_string(),
            access: access.to_string(),
        }
    }

    fn sign(&self, r: Request) -> Request {
        r.header("trakt-api-version", "2")
            .header("trakt-api-key", self.client_id.clone())
            .header("authorization", format!("Bearer {}", self.access))
            .header("user-agent", agent())
            .wait(TIMEOUT)
    }

    async fn send(&self, r: Request) -> Result<Response, TraktError> {
        let r = self
            .http
            .send(self.sign(r))
            .await
            .map_err(|e| TraktError::Network(e.to_string()))?;
        check(r)
    }

    /// GET a path, as JSON.
    pub async fn get(&self, path: &str) -> Result<(serde_json::Value, Response), TraktError> {
        let r = self
            .send(Request::get(format!("{API}{path}")).header("content-type", "application/json"))
            .await?;
        let v = serde_json::from_str(&r.body).map_err(|e| TraktError::Unreadable(e.to_string()))?;
        Ok((v, r))
    }

    /// Every page of a list (Trakt's `X-Pagination-Page-Count`), a thousand at a time.
    pub async fn get_all(&self, path: &str) -> Result<Vec<serde_json::Value>, TraktError> {
        let mut out = Vec::new();
        let join = if path.contains('?') { '&' } else { '?' };
        for page in 1.. {
            let (v, r) = self
                .get(&format!("{path}{join}page={page}&limit=1000"))
                .await?;
            out.extend(v.as_array().cloned().unwrap_or_default());
            let pages: u32 = r
                .header("x-pagination-page-count")
                .and_then(|p| p.parse().ok())
                .unwrap_or(1);
            if page >= pages {
                break;
            }
        }
        Ok(out)
    }

    /// POST JSON to a path; the answer as JSON (empty when there is none).
    pub async fn post(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<serde_json::Value, TraktError> {
        let r = self
            .send(Request::post_json(format!("{API}{path}"), body.to_string()))
            .await?;
        if r.body.trim().is_empty() {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_str(&r.body).map_err(|e| TraktError::Unreadable(e.to_string()))
    }
}
