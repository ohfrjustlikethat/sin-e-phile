//! Fetching the cast's portraits (Phase 23, ADR-0064): one at a time, politely, and never kept.
//!
//! Unlike a poster, a portrait is not shown: the recogniser reads it once and only its numbers are kept
//! (`sinephile_faces::gallery`), so nothing here writes to the disk. Wikimedia asks every client to say what it is,
//! and answers "too many requests" with how long to wait; both are honoured.

use std::time::Duration;

use reqwest::StatusCode;

use crate::posters::read_image;

/// The longest a "too many requests" is waited out before the picture is given up on for now.
const LONGEST_WAIT: Duration = Duration::from_secs(20);

/// Between one picture and the next. At 150 ms the harness was left unanswered after a dozen pictures (2026-12-26); a
/// cast is two dozen, gathered while its film plays, so there is no hurry.
const BETWEEN: Duration = Duration::from_millis(700);

/// Says what is asking, as Wikimedia's policy requires.
const USER_AGENT: &str = concat!(
    "sin-e-phile/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/ohfrjustlikethat/sin-e-phile)"
);

pub struct Fetcher {
    client: reqwest::Client,
    /// When the last question was answered.
    last: tokio::sync::Mutex<Option<tokio::time::Instant>>,
}

impl Default for Fetcher {
    fn default() -> Self {
        Self::new()
    }
}

/// How long a "too many requests" says to wait, held to [`LONGEST_WAIT`].
fn wait_for(retry_after: Option<&str>) -> Duration {
    retry_after
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map_or(Duration::from_secs(5), Duration::from_secs)
        .min(LONGEST_WAIT)
}

impl Fetcher {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(20))
                .build()
                .expect("an HTTP client with no special options always builds"),
            last: tokio::sync::Mutex::new(None),
        }
    }

    /// The first of `urls` that gives a picture. `Ok(None)`: none does (not there, not a picture, too large).
    /// `Err`: the server did not answer, or refused twice, which says nothing about the picture.
    pub async fn picture(&self, urls: &[String]) -> Result<Option<Vec<u8>>, Unanswered> {
        for url in urls.iter().filter(|u| u.starts_with("https://")) {
            if let Some(bytes) = self.one(url).await? {
                return Ok(Some(bytes));
            }
        }
        Ok(None)
    }

    async fn one(&self, url: &str) -> Result<Option<Vec<u8>>, Unanswered> {
        let mut response = self.asked(url).await?;
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            let wait = wait_for(
                response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok()),
            );
            tokio::time::sleep(wait).await;
            response = self.asked(url).await?;
        }
        if for_now(response.status()) {
            return Err(Unanswered);
        }
        read_image(response).await.map_err(|_| Unanswered)
    }

    /// One question, at least [`BETWEEN`] after the last was answered.
    async fn asked(&self, url: &str) -> Result<reqwest::Response, Unanswered> {
        let mut last = self.last.lock().await;
        if let Some(at) = *last {
            tokio::time::sleep_until(at + BETWEEN).await;
        }
        let response = self.client.get(url).send().await.map_err(|_| Unanswered);
        *last = Some(tokio::time::Instant::now());
        response
    }
}

/// A server that did not answer, or refused for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unanswered;

/// Whether a refusal is about the moment rather than the picture.
fn for_now(status: StatusCode) -> bool {
    status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_s_own_wait_is_honoured_within_reason() {
        assert_eq!(wait_for(Some("3")), Duration::from_secs(3));
        assert_eq!(wait_for(None), Duration::from_secs(5));
        assert_eq!(
            wait_for(Some("Wed, 21 Oct 2026 07:28:00 GMT")),
            Duration::from_secs(5)
        );
        assert_eq!(
            wait_for(Some("3600")),
            LONGEST_WAIT,
            "an hour is not waited out"
        );
    }

    #[test]
    fn a_busy_server_is_not_a_missing_picture() {
        assert!(for_now(StatusCode::TOO_MANY_REQUESTS) && for_now(StatusCode::SERVICE_UNAVAILABLE));
        assert!(
            !for_now(StatusCode::NOT_FOUND)
                && !for_now(StatusCode::OK)
                && !for_now(StatusCode::FORBIDDEN)
        );
    }

    #[tokio::test]
    async fn no_answer_is_told_apart_from_no_picture() {
        // RFC 2606: a name that never resolves.
        let gone = Fetcher::new()
            .picture(&["https://portraits.invalid/x.jpg".into()])
            .await;
        assert_eq!(gone, Err(Unanswered));
    }

    #[tokio::test]
    async fn only_a_secure_address_is_asked() {
        assert_eq!(
            Fetcher::new()
                .picture(&["http://127.0.0.1:9/x.jpg".into()])
                .await,
            Ok(None)
        );
        assert_eq!(
            Fetcher::new().picture(&["file:///C:/x.jpg".into()]).await,
            Ok(None)
        );
    }
}
