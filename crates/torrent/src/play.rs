//! From "play this torrent" to an address the player can open.
//!
//! The resolver hands playback a `PlayableStream::Torrent` (SPEC.md §6.1). This is the
//! step after: make sure the engine has the torrent, pick the file, and publish it on the
//! local streaming server. The player then treats a swarm exactly like a file on disk.

use std::sync::Arc;

use crate::engine::{AddOptions, Engine, Source, TorrentError};
use crate::select::{TorrentFile, Wanted};
use crate::server::StreamServer;

/// What the player needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub id: String,
    pub url: String,
    pub file: TorrentFile,
}

/// Add (or find) the torrent, choose the file, and publish it.
///
/// `file_index`, when the source named one, wins over the selection rules: the source
/// knows which file it meant. Otherwise `select::choose` picks the feature or episode.
pub async fn prepare(
    engine: &Arc<Engine>,
    server: &StreamServer,
    source: Source,
    file_index: Option<usize>,
    wanted: Wanted,
    opts: AddOptions,
) -> Result<Prepared, TorrentError> {
    let added = engine.add_new(source, opts).await?;
    let id = added.id;
    let file = match file_index {
        Some(i) => engine
            .files(&id)?
            .into_iter()
            .find(|f| f.index == i)
            .ok_or_else(|| TorrentError::BadInput(format!("the torrent has no file {i}")))?,
        None => engine.main_file(&id, wanted)?,
    };
    // A stream fetches what is watched and nothing else (ADR-0057); a download the engine
    // already held keeps the files it was asked for.
    if !added.already || engine.is_stream(&id) {
        engine.select_files(&id, &[file.index]).await?;
        engine.touch_stream(&id);
    }
    let route = format!("{}-{}", &id[..16], file.index);
    let url = server.publish(&route, engine.stream_source(&id, &file)?);
    Ok(Prepared { id, url, file })
}

/// Appendix F, I52 (D69): a copy the fallback gave up on, when it was a torrent this server streams: its address is
/// taken down and its swarm paused, so no peers or bandwidth go to a copy nobody watches. Its pieces stay in the stream
/// cache, which keeps to its own cap. A download the engine holds is never touched. Says whether it paused one.
pub async fn abandon(engine: &Engine, server: &StreamServer, url: &str) -> bool {
    let Some(route) = server.route_of(url) else {
        return false;
    };
    server.unpublish(&route);
    // A route is the first 16 characters of the info hash, a dash, and the file's index (`prepare`).
    let Some(prefix) = route.split('-').next().filter(|p| p.len() == 16) else {
        return false;
    };
    let Some(id) = engine
        .list()
        .into_iter()
        .find(|s| {
            s.id.starts_with(prefix)
                && s.state != crate::engine::State::Paused
                && engine.is_stream(&s.id)
        })
        .map(|s| s.id)
    else {
        return false;
    };
    match engine.pause(&id).await {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(%error, "an abandoned swarm could not be paused");
            false
        }
    }
}

/// The torrent, by its id, and the file in it that `route` streams (`prepare` made the route).
pub fn streamed(engine: &Engine, route: &str) -> Option<(String, usize)> {
    let (prefix, file) = route.split_once('-').filter(|(p, _)| p.len() == 16)?;
    let held = engine
        .list()
        .into_iter()
        .find(|s| s.id.starts_with(prefix))?;
    Some((held.id, file.parse().ok()?))
}

/// A subtitle file is text; anything longer than this in a torrent is not one.
const SUBTITLE_BYTES: u64 = 8 * 1024 * 1024;

/// Appendix F, I53 (D70): a subtitle file of the torrent whose file `film` is being watched, brought to this PC. The
/// one other file of a stream that is ever fetched (ADR-0057: a few KB, and only when it is the subtitle shown).
pub async fn beside(
    engine: &Engine,
    id: &str,
    film: usize,
    index: usize,
    wait: std::time::Duration,
) -> Result<std::path::PathBuf, TorrentError> {
    use tokio::io::AsyncReadExt as _;
    let missing = || TorrentError::BadInput(format!("the torrent has no subtitle file {index}"));
    let file = engine
        .files(id)?
        .into_iter()
        .find(|f| f.index == index && f.len <= SUBTITLE_BYTES)
        .ok_or_else(missing)?;
    if let Some(mut wanted) = engine.selected_files(id)? {
        if !wanted.contains(&index) {
            wanted.push(index);
            wanted.push(film);
            engine.select_files(id, &wanted).await?;
        }
    }
    // Read through to its end: every piece of it has then come, been checked and been written.
    let mut reader = engine.stream(id, index).await?;
    let mut bytes = Vec::new();
    let all = tokio::time::timeout(wait, reader.read_to_end(&mut bytes)).await;
    match all {
        Ok(Ok(n)) if n as u64 == file.len => engine.file_path(id, &file),
        Ok(Ok(_)) | Err(_) => Err(TorrentError::BadInput(
            "the subtitle file did not come in time".into(),
        )),
        Ok(Err(e)) => Err(TorrentError::BadInput(e.to_string())),
    }
}

/// What the player opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Url(String),
    File(std::path::PathBuf),
}

/// Turn whatever the resolver produced into something the player can open: an HTTP
/// stream passes through, a file is a path, and a torrent goes through the engine and
/// the local server. A torrent the engine already holds is not added again — so a film
/// already downloaded plays from disk without a single network request.
pub async fn target(
    engine: &Arc<Engine>,
    server: &StreamServer,
    stream: &source_protocol::PlayableStream,
    wanted: Wanted,
) -> Result<Target, TorrentError> {
    use source_protocol::PlayableStream as P;
    match stream {
        P::Http { url, .. } => Ok(Target::Url(url.clone())),
        P::File { path } => Ok(Target::File(path.into())),
        // Something to read.
        P::Pages { .. } => Err(TorrentError::NoVideo),
        P::Torrent {
            info_hash,
            file_index,
            trackers,
        } => {
            let id = info_hash.to_ascii_lowercase();
            let index = file_index.map(|i| i as usize);
            // A held torrent plays from what it has, unless its files were deleted: then it
            // is fetched again rather than served from files that are not there.
            if engine.has(&id) && !engine.drop_if_files_gone(&id).await? {
                let file = match index {
                    Some(i) => engine.files(&id)?.into_iter().find(|f| f.index == i),
                    None => Some(engine.main_file(&id, wanted)?),
                }
                .ok_or(TorrentError::NoVideo)?;
                if engine.is_stream(&id) {
                    engine.select_files(&id, &[file.index]).await?;
                    engine.touch_stream(&id);
                }
                let route = format!("{}-{}", &id[..16], file.index);
                return Ok(Target::Url(
                    server.publish(&route, engine.stream_source(&id, &file)?),
                ));
            }
            let source = Source::InfoHash {
                hash: id.clone(),
                trackers: trackers.clone(),
            };
            let p = prepare(engine, server, source, index, wanted, AddOptions::default()).await?;
            Ok(Target::Url(p.url))
        }
    }
}
