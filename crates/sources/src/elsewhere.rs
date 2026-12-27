//! Where else a title can be watched (ADR-0069): the pages of licensed services that the person's own Stremio add-ons
//! name (`externalUrl`). Shown on the title's page and opened in the browser; never a stream, never ranked, never
//! downloaded. The app names no service and no add-on: what is shown is what an installed add-on said.
//!
//! An add-on answers for streams and pages at once, so the answer a search for streams got is kept here for an hour,
//! and nobody is asked twice for one page of the app.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use sinephile_metadata_api::{Request, Transport};
use sinephile_persistence::repositories::SourceRepository;
use sinephile_persistence::{Db, DbError};
use source_protocol::stremio::{parse_elsewhere, MAX_STREAMS_RESPONSE_BYTES};
use source_protocol::{AddonManifest, Elsewhere, MediaQuery};
use url::Url;

use crate::backends::addon::backend_id;
use crate::resolver::DEFAULT_TIMEOUT;

/// Answers kept, and for how long.
const KEPT: usize = 64;
const KEPT_FOR: Duration = Duration::from_secs(60 * 60);

type Answer = (String, Instant, Vec<Elsewhere>);

fn kept() -> &'static Mutex<VecDeque<Answer>> {
    static KEPT_ANSWERS: OnceLock<Mutex<VecDeque<Answer>>> = OnceLock::new();
    KEPT_ANSWERS.get_or_init(Default::default)
}

/// Remember what the add-on at `asked` answered, "nowhere" included.
pub fn keep(asked: &str, pages: Vec<Elsewhere>) {
    let mut all = kept().lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|(url, _, _)| url != asked);
    all.push_back((asked.to_string(), Instant::now(), pages));
    while all.len() > KEPT {
        all.pop_front();
    }
}

fn recall(asked: &str) -> Option<Vec<Elsewhere>> {
    let all = kept().lock().unwrap_or_else(|e| e.into_inner());
    all.iter()
        .find(|(url, at, _)| url == asked && at.elapsed() < KEPT_FOR)
        .map(|(_, _, pages)| pages.clone())
}

/// Every page the enabled Stremio add-ons name for `query`, in the person's order of add-ons, each address once. An
/// add-on that fails or is slow says nothing here: its health is the resolver's to record.
///
/// `http` must be the UNTRUSTED transport.
pub async fn ask(
    db: &Db,
    http: Arc<dyn Transport>,
    addons: &[(Url, AddonManifest)],
    query: &MediaQuery,
) -> Result<Vec<Elsewhere>, DbError> {
    let rows = SourceRepository::new(db).all().await?;
    let mut asking = Vec::new();
    for row in rows.iter().filter(|r| r.enabled) {
        let url = addons
            .iter()
            .find(|(_, m)| backend_id(m) == row.id)
            .and_then(|(_, m)| match m {
                AddonManifest::Stremio(s) => s.stream_url(query),
                AddonManifest::Native(_) => None,
            });
        if let Some(url) = url {
            asking.push(tokio::spawn(one(http.clone(), url)));
        }
    }
    let mut out: Vec<Elsewhere> = Vec::new();
    for answer in asking {
        for page in answer.await.unwrap_or_default() {
            if out.iter().all(|p| p.url != page.url) {
                out.push(page);
            }
        }
    }
    Ok(out)
}

async fn one(http: Arc<dyn Transport>, url: Url) -> Vec<Elsewhere> {
    if let Some(pages) = recall(url.as_str()) {
        return pages;
    }
    let request = Request::get(url.as_str())
        .header("accept", "application/json")
        .limit(MAX_STREAMS_RESPONSE_BYTES);
    match tokio::time::timeout(DEFAULT_TIMEOUT, http.send(request)).await {
        Ok(Ok(r)) if r.status == 200 => {
            let pages = parse_elsewhere(r.body.as_bytes()).unwrap_or_default();
            keep(url.as_str(), pages.clone());
            pages
        }
        _ => Vec::new(),
    }
}
