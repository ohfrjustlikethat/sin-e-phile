//! One copy of a film or an episode, put in the queue. Everything that downloads by title comes through here, so a
//! title is never queued twice.

use sinephile_persistence::repositories::{
    Download, DownloadRepository, DownloadState, NewDownload,
};
use sinephile_persistence::{Db, DbError};
use source_protocol::PlayableStream;

use crate::backend::source_for;

#[derive(Debug, thiserror::Error)]
pub enum AddError {
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("this copy cannot be downloaded")]
    NotFetched,
}

/// What a copy is and why it is wanted.
#[derive(Debug, Clone, Copy)]
pub struct Copy<'a> {
    pub media_item_id: i64,
    pub title: &'a str,
    pub stream: &'a PlayableStream,
    /// Its size when its source says, so the queue shows it and room is kept for it before it starts.
    pub size_bytes: Option<u64>,
    pub not_before: Option<&'a str>,
    pub reason: Option<&'a str>,
}

/// This title's download, if one is queued, running, paused or done.
pub async fn existing(db: &Db, media_item_id: i64) -> Result<Option<Download>, DbError> {
    Ok(DownloadRepository::new(db)
        .all()
        .await?
        .into_iter()
        .find(|d| {
            d.media_item_id == Some(media_item_id)
                && !matches!(d.state, DownloadState::Cancelled | DownloadState::Failed)
        }))
}

/// Queue it. A torrent goes to the torrent engine (only the source's chosen file); a web address is fetched directly
/// (Phase 16: the Internet Archive, add-ons that answer with links).
pub async fn add(db: &Db, copy: Copy<'_>) -> Result<Download, AddError> {
    let (source, backend, file_index) = match copy.stream {
        PlayableStream::Torrent {
            info_hash,
            trackers,
            file_index,
        } => (
            source_for(info_hash, trackers),
            "librqbit",
            file_index.map(i64::from),
        ),
        PlayableStream::Http { url, .. } => (url.clone(), crate::direct::NAME, None),
        PlayableStream::File { .. } | PlayableStream::Pages { .. } => {
            return Err(AddError::NotFetched)
        }
    };
    let repo = DownloadRepository::new(db);
    let id = repo
        .add(&NewDownload {
            media_item_id: Some(copy.media_item_id),
            title: copy.title,
            source: &source,
            torrent: None,
            backend,
            priority: 0,
            limit_kib: None,
            not_before: copy.not_before,
            reason: copy.reason,
            // The source's one file (a season pack's episode): only that is fetched.
            file_index,
        })
        .await?;
    if let Some(size) = copy.size_bytes.and_then(|s| i64::try_from(s).ok()) {
        repo.set_progress(id, 0, Some(size)).await?;
    }
    repo.get(id).await?.ok_or(AddError::NotFetched)
}

/// What the queue has still to fetch, bytes, of what it knows the size of.
pub async fn still_to_come(db: &Db) -> Result<u64, DbError> {
    Ok(DownloadRepository::new(db)
        .open()
        .await?
        .iter()
        .filter_map(|d| Some(d.total_bytes?.saturating_sub(d.done_bytes).max(0) as u64))
        .sum())
}
