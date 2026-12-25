//! Signing in to Trakt with the person's own app (ADR-0059): the device flow (a code shown here, approved on any
//! device), no client secret; and the tokens, kept per profile as one secret wrapped by Windows (DPAPI), so the access
//! token and the single-use refresh token are always replaced together.

use serde::{Deserialize, Serialize};
use sinephile_metadata_api::{Request, Transport};
use sinephile_persistence::repositories::CredentialRepository;
use sinephile_persistence::Db;

use crate::api::{check, TraktError, AUTH, TIMEOUT};

/// The profile setting holding the person's own Trakt client id (public; it names their app).
pub const CLIENT_ID: &str = "trakt.client_id";
/// The profile secret holding the tokens.
pub const TOKENS: &str = "trakt.tokens";
/// A token is refreshed when it has less than this left (Trakt's last 7 days).
pub const REFRESH_WITHIN: i64 = 86_400;

/// What the person types on Trakt's activation page, and how to wait for them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub expires_in: u64,
    pub interval: u64,
}

/// A signed-in profile's tokens; `expires_at` in seconds since 1970.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    refresh_token: String,
    expires_in: i64,
    created_at: i64,
}

impl From<TokenAnswer> for Tokens {
    fn from(t: TokenAnswer) -> Self {
        Tokens {
            access_token: t.access_token,
            refresh_token: t.refresh_token,
            expires_at: t.created_at + t.expires_in,
        }
    }
}

/// What a poll of the device code found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Poll {
    /// Not approved yet: ask again after the interval.
    Pending,
    /// Asked too often: wait longer.
    SlowDown,
    Denied,
    /// The code ran out (or was used, or is unknown): start again.
    Expired,
    Token(Tokens),
}

fn post(url: String, body: serde_json::Value) -> Request {
    Request::post_json(url, body.to_string()).wait(TIMEOUT)
}

/// Ask Trakt for a code to show, with the person's own client id.
pub async fn device_code(http: &dyn Transport, client_id: &str) -> Result<DeviceCode, TraktError> {
    let r = http
        .send(post(
            format!("{AUTH}/oauth/device/code"),
            serde_json::json!({ "client_id": client_id }),
        ))
        .await
        .map_err(|e| TraktError::Network(e.to_string()))?;
    let r = check(r)?;
    serde_json::from_str(&r.body).map_err(|e| TraktError::Unreadable(e.to_string()))
}

/// Whether the person has approved the code yet.
pub async fn poll(
    http: &dyn Transport,
    client_id: &str,
    device_code: &str,
) -> Result<Poll, TraktError> {
    let r = http
        .send(post(
            format!("{AUTH}/oauth/device/token"),
            serde_json::json!({ "code": device_code, "client_id": client_id }),
        ))
        .await
        .map_err(|e| TraktError::Network(e.to_string()))?;
    Ok(match r.status {
        200 => Poll::Token(
            serde_json::from_str::<TokenAnswer>(&r.body)
                .map_err(|e| TraktError::Unreadable(e.to_string()))?
                .into(),
        ),
        400 => Poll::Pending,
        429 => Poll::SlowDown,
        418 => Poll::Denied,
        404 | 409 | 410 => Poll::Expired,
        _ => {
            check(r)?;
            Poll::Pending
        }
    })
}

/// New tokens for the refresh token; the old refresh token is spent the moment Trakt answers.
pub async fn refresh(
    http: &dyn Transport,
    client_id: &str,
    refresh_token: &str,
) -> Result<Tokens, TraktError> {
    let r = http
        .send(post(
            format!("{AUTH}/oauth/token"),
            serde_json::json!({ "refresh_token": refresh_token, "client_id": client_id, "grant_type": "refresh_token" }),
        ))
        .await
        .map_err(|e| TraktError::Network(e.to_string()))?;
    if matches!(r.status, 400 | 401) {
        return Err(TraktError::SignedOut);
    }
    let r = check(r)?;
    Ok(serde_json::from_str::<TokenAnswer>(&r.body)
        .map_err(|e| TraktError::Unreadable(e.to_string()))?
        .into())
}

/// Tell Trakt the token is finished with (signing out). Failing to reach it does not stop signing out here.
pub async fn revoke(http: &dyn Transport, client_id: &str, access: &str) {
    let _ = http
        .send(post(
            format!("{AUTH}/oauth/revoke"),
            serde_json::json!({ "token": access, "client_id": client_id }),
        ))
        .await;
}

pub async fn client_id(db: &Db, profile: i64) -> Result<Option<String>, TraktError> {
    Ok(CredentialRepository::new(db)
        .get(profile, CLIENT_ID)
        .await?
        .filter(|c| !c.trim().is_empty()))
}

pub async fn load(db: &Db, profile: i64) -> Result<Option<Tokens>, TraktError> {
    Ok(CredentialRepository::new(db)
        .secret(profile, TOKENS)
        .await?
        .and_then(|t| serde_json::from_str(&t).ok()))
}

/// Keep both tokens in one write.
pub async fn save(db: &Db, profile: i64, tokens: &Tokens) -> Result<(), TraktError> {
    let text = serde_json::to_string(tokens).map_err(|e| TraktError::Unreadable(e.to_string()))?;
    CredentialRepository::new(db)
        .set_secret(profile, TOKENS, &text)
        .await?;
    Ok(())
}

pub async fn forget(db: &Db, profile: i64) -> Result<(), TraktError> {
    CredentialRepository::new(db)
        .clear_secret(profile, TOKENS)
        .await?;
    Ok(())
}

/// The profile's client id and a current access token: refreshed when under a day is left, and the new pair kept
/// before it is used. A refused refresh signs the profile out here too, and says so.
pub async fn current(
    db: &Db,
    http: &dyn Transport,
    profile: i64,
    now: i64,
) -> Result<(String, String), TraktError> {
    let client_id = client_id(db, profile).await?.ok_or(TraktError::SignedOut)?;
    let tokens = load(db, profile).await?.ok_or(TraktError::SignedOut)?;
    if tokens.expires_at - now > REFRESH_WITHIN {
        return Ok((client_id, tokens.access_token));
    }
    match refresh(http, &client_id, &tokens.refresh_token).await {
        Ok(fresh) => {
            save(db, profile, &fresh).await?;
            Ok((client_id, fresh.access_token))
        }
        Err(TraktError::SignedOut) => {
            forget(db, profile).await?;
            Err(TraktError::SignedOut)
        }
        Err(e) => Err(e),
    }
}
