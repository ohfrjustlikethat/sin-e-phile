//! The torrent engine: librqbit in-process (ADR-0003), configured for this app.
//!
//! librqbit does the protocol and, since Spike B, most of the streaming scheduler: each
//! open `FileStream` keeps a 32 MiB lookahead window at top priority, and a seek moves the
//! window at once (docs/eval-results.md, Spike B). This module is the part librqbit does
//! not decide for us:
//!
//! - **Portable state.** Downloads, session persistence and the DHT's routing table all
//!   live under `data/` (SPEC.md §2.5); librqbit's defaults would put the last two in an
//!   OS folder.
//! - **Seeding stops at completion by default** (§15 Phase 7): seeding is uploading, and
//!   uploading is distribution. librqbit has no such policy, so the engine watches each
//!   torrent and pauses it when it finishes; a finished file is then served from disk.
//! - **A dead swarm fails fast and says so** rather than hanging: adding a magnet waits
//!   for metadata only so long, and a stream with no peers gives up after a deadline.
//! - **Interface binding** (§15 Phase 7) is passed through to librqbit, which needs the
//!   Windows implementation added in this phase (7.6) to honour it.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use std::str::FromStr;

use librqbit::dht::DhtPersistenceConfig;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ListenerOptions, Session, SessionOptions,
    SessionPersistenceConfig,
};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncSeekExt;

use crate::select::{self, TorrentFile, Wanted};
use crate::server::{self, OpenFuture, ReadSeek};

type Handle = Arc<librqbit::ManagedTorrent>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedingPolicy {
    /// The default: once a torrent is complete, it stops uploading.
    StopAtCompletion,
    /// Keep sharing after completion, as a swarm-friendly user may choose to.
    KeepSeeding,
    /// Keep sharing until it has given back `ratio_tenths / 10` times its size this session, or for `hours` after
    /// it finished, whichever comes first (Appendix F, I49). Neither set: keep sharing.
    Until {
        ratio_tenths: Option<u32>,
        hours: Option<u32>,
    },
}

/// Whether a finished torrent has shared enough under `policy`: `uploaded` bytes this session of `size`, and
/// `seeded_secs` since it finished.
pub fn seeding_done(policy: SeedingPolicy, uploaded: u64, size: u64, seeded_secs: u64) -> bool {
    match policy {
        SeedingPolicy::StopAtCompletion => true,
        SeedingPolicy::KeepSeeding => false,
        SeedingPolicy::Until {
            ratio_tenths,
            hours,
        } => {
            let by_ratio = ratio_tenths
                .is_some_and(|r| uploaded.saturating_mul(10) >= size.saturating_mul(u64::from(r)));
            let by_time = hours.is_some_and(|h| seeded_secs >= u64::from(h) * 3600);
            by_ratio || by_time
        }
    }
}

/// Everything the user can configure, with the defaults SPEC.md asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineConfig {
    /// Root for everything the engine writes: `<data>/torrents/` for files,
    /// `<data>/torrent-session/` for state.
    pub data_dir: PathBuf,
    /// `None` picks a free port.
    pub listen_port: Option<u16>,
    /// Accept peers only from this machine. Tests set it, so a test swarm never asks
    /// Windows Firewall for permission to listen on the network.
    pub loopback_only: bool,
    pub dht: bool,
    pub trackers: bool,
    /// Local service discovery (other peers on the same network).
    pub lsd: bool,
    /// Bytes per second; `None` is unlimited.
    pub download_limit: Option<u32>,
    pub upload_limit: Option<u32>,
    /// Peers per torrent.
    pub peer_limit: Option<usize>,
    pub seeding: SeedingPolicy,
    /// A network adapter's friendly name (e.g. a VPN's). If set and the adapter goes
    /// away, torrent traffic stops rather than falling back to another connection.
    pub bind_interface: Option<String>,
    /// How long to wait for a magnet's metadata, or a stream's first peer, before
    /// saying the swarm is dead.
    pub dead_swarm_after: Duration,
    /// The most streamed torrents may hold on disk (ADR-0057; `cache`).
    pub stream_cache_bytes: u64,
    /// How often the DHT's routing table is saved ([`DHT_SAVED_EVERY`]).
    pub dht_saved_every: Duration,
}

impl EngineConfig {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            listen_port: None,
            loopback_only: false,
            dht: true,
            trackers: true,
            lsd: true,
            download_limit: None,
            upload_limit: None,
            peer_limit: Some(128),
            seeding: SeedingPolicy::StopAtCompletion,
            bind_interface: None,
            dead_swarm_after: Duration::from_secs(30),
            stream_cache_bytes: crate::cache::DEFAULT_CAP_BYTES,
            dht_saved_every: DHT_SAVED_EVERY,
        }
    }

    pub fn downloads_dir(&self) -> PathBuf {
        self.data_dir.join("torrents")
    }

    pub fn session_dir(&self) -> PathBuf {
        self.data_dir.join("torrent-session")
    }
}

#[derive(Debug, thiserror::Error)]
pub enum TorrentError {
    #[error("the torrent engine could not start: {0}")]
    Start(String),
    #[error("that is not a magnet link or a torrent file: {0}")]
    BadInput(String),
    #[error("nobody is sharing this — no peers answered within {0} seconds")]
    DeadSwarm(u64),
    #[error("this torrent has no video file to play")]
    NoVideo,
    #[error("no torrent with id {0}")]
    Unknown(String),
    #[error("{0}")]
    Engine(String),
}

/// A limit in bytes per second; nothing (or zero) is unlimited.
fn limit(v: Option<u32>) -> Option<NonZeroU32> {
    v.and_then(NonZeroU32::new)
}

fn engine_err(e: anyhow::Error) -> TorrentError {
    TorrentError::Engine(format!("{e:#}"))
}

/// What to add.
#[derive(Clone)]
pub enum Source {
    /// A `magnet:` link.
    Magnet(String),
    /// The bytes of a `.torrent` file.
    File(Vec<u8>),
    /// A v1 info hash, 40 hexadecimal characters, with any trackers the source supplied
    /// (SPEC.md §2.1: the app ships none). DHT finds peers from the hash alone.
    InfoHash { hash: String, trackers: Vec<String> },
}

#[derive(Debug, Clone, Default)]
pub struct AddOptions {
    /// Peers to try first, before DHT and trackers find any. Tests use this to build a
    /// swarm on loopback; nothing in the app ships an address.
    pub initial_peers: Vec<SocketAddr>,
    /// Download only these files (by index). `None` is all.
    pub only_files: Option<Vec<usize>>,
    pub paused: bool,
    /// Where the files are, or go. `None` is `<data>/torrents/`. Set when seeding files
    /// that already exist (the test swarm does).
    pub output_folder: Option<PathBuf>,
    /// This torrent's own download limit, bytes per second (Phase 13). The global limit
    /// still applies on top.
    pub download_limit: Option<u32>,
}

/// A torrent as the UI sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub id: String,
    pub name: Option<String>,
    pub state: State,
    pub progress_bytes: u64,
    pub total_bytes: u64,
    pub uploaded_bytes: u64,
    pub download_bps: f64,
    pub upload_bps: f64,
    pub live_peers: u32,
    pub finished: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Initializing,
    Live,
    Paused,
    Error,
}

/// Appendix F, I52 (D61, D63): how often the DHT's routing table is saved. librqbit's own 60 s meant a session shorter
/// than a minute saved nothing, and the next start found peers from a cold table (2 to 55 s here).
pub const DHT_SAVED_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

pub struct Engine {
    session: Arc<Session>,
    config: EngineConfig,
    /// A download's own seeding rule, where it has one (Appendix F, I49); the rest follow the default.
    seeding: Arc<std::sync::Mutex<HashMap<String, SeedingPolicy>>>,
    watcher: tokio::task::JoinHandle<()>,
    /// The stream cache's cap, changeable while running (Settings).
    stream_cap: std::sync::atomic::AtomicU64,
    /// One writer of `stream-cache.json` at a time.
    cache_file: std::sync::Mutex<()>,
    /// The stream opened last: taken to be the one playing, so the cache never removes it.
    last_opened: std::sync::Mutex<Option<String>>,
}

/// What [`Engine::add_new`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub id: String,
    /// The engine held it already (a download, or a stream started earlier).
    pub already: bool,
}

impl Engine {
    pub async fn start(config: EngineConfig) -> Result<Self, TorrentError> {
        let downloads = config.downloads_dir();
        let state = config.session_dir();
        for dir in [&downloads, &state] {
            std::fs::create_dir_all(dir).map_err(|e| TorrentError::Start(e.to_string()))?;
        }
        let mut opts = SessionOptions {
            dht: if config.dht {
                Some(librqbit::DhtSessionConfig {
                    bootstrap_addrs: None,
                    port: None,
                    persistence: Some(DhtPersistenceConfig {
                        dump_interval: Some(config.dht_saved_every),
                        config_filename: Some(state.join("dht.json")),
                    }),
                })
            } else {
                None
            },
            disable_trackers: !config.trackers,
            disable_local_service_discovery: !config.lsd,
            fastresume: true,
            persistence: Some(SessionPersistenceConfig::Json {
                folder: Some(state.clone()),
            }),
            listen: Some(ListenerOptions {
                listen_addr: (
                    if config.loopback_only {
                        std::net::Ipv4Addr::LOCALHOST
                    } else {
                        std::net::Ipv4Addr::UNSPECIFIED
                    },
                    config.listen_port.unwrap_or(0),
                )
                    .into(),
                enable_upnp_port_forwarding: false,
                ..Default::default()
            }),
            peer_limit: config.peer_limit,
            bind_device_name: config.bind_interface.clone(),
            ipv4_only: false,
            client_name_and_version: Some(format!("sin-e-phile/{}", env!("CARGO_PKG_VERSION"))),
            ..Default::default()
        };
        opts.ratelimits.download_bps = limit(config.download_limit);
        opts.ratelimits.upload_bps = limit(config.upload_limit);

        let session = Session::new_with_opts(downloads, opts)
            .await
            .map_err(|e| TorrentError::Start(format!("{e:#}")))?;
        let seeding = Arc::new(std::sync::Mutex::new(HashMap::new()));
        let watcher = tokio::spawn(watch_completion(
            session.clone(),
            config.seeding,
            seeding.clone(),
        ));
        Ok(Self {
            seeding,
            session,
            stream_cap: std::sync::atomic::AtomicU64::new(config.stream_cache_bytes),
            config,
            watcher,
            cache_file: std::sync::Mutex::new(()),
            last_opened: std::sync::Mutex::new(None),
        })
    }

    /// What the streamed torrents hold on disk now.
    pub fn stream_bytes(&self) -> u64 {
        let folder = self.config.downloads_dir();
        self.session.with_torrents(|it| {
            it.filter(|(_, h)| h.output_folder().starts_with(&folder))
                .map(|(_, h)| h.stats().progress_bytes)
                .sum()
        })
    }

    /// Change the stream cache's cap while running (Settings).
    pub fn set_stream_cap(&self, bytes: u64) {
        self.stream_cap
            .store(bytes, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn stream_cap(&self) -> u64 {
        self.stream_cap.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Whether a torrent is a stream's: in the engine's own folder. A download is moved to
    /// the downloads folder when it is asked for (`sinephile_downloads::Rqbit::add`), so
    /// nothing here is ever a download.
    pub fn is_stream(&self, id: &str) -> bool {
        self.handle(id)
            .map(|h| h.output_folder().starts_with(self.config.downloads_dir()))
            .unwrap_or(false)
    }

    /// Fetch only these files of a torrent (ADR-0057: streaming one episode added the whole
    /// torrent, and a 95 GB collection was fetched in the background for one film).
    pub async fn select_files(&self, id: &str, files: &[usize]) -> Result<(), TorrentError> {
        let h = self.handle(id)?;
        let set: std::collections::HashSet<usize> = files.iter().copied().collect();
        self.session
            .update_only_files(&h, &set)
            .await
            .map_err(engine_err)
    }

    /// The files a torrent fetches, by index; `None` when it fetches them all (Appendix F, I84).
    pub fn selected_files(&self, id: &str) -> Result<Option<Vec<usize>>, TorrentError> {
        Ok(self.handle(id)?.only_files())
    }

    /// How many bytes of each file a torrent has, by index (Appendix F, I84: one episode of a pack is done when its own
    /// file is, not when the torrent is). Empty until the torrent has checked what it has.
    pub fn file_progress(&self, id: &str) -> Result<Vec<u64>, TorrentError> {
        Ok(self.handle(id)?.stats().file_progress)
    }

    /// Record that a stream was opened now, for the cache's "least recently watched".
    pub fn touch_stream(&self, id: &str) {
        if let Ok(mut last) = self.last_opened.lock() {
            *last = Some(id.to_ascii_lowercase());
        }
        let _one = self.cache_file.lock();
        let dir = self.config.session_dir();
        let mut seen = crate::cache::LastUsed::load(&dir);
        seen.0.insert(id.to_ascii_lowercase(), crate::cache::now());
        if let Err(error) = seen.save(&dir) {
            tracing::warn!(%error, "the stream cache's record could not be written");
        }
    }

    /// Bring the streamed torrents within the cap: the least recently watched are deleted,
    /// files and all, never one in `playing`. With `orphans`, also deletes whatever is in
    /// the engine's folder that no held torrent owns (streams kept before the cache existed,
    /// or left by a removal that could not finish); only at start, before any stream opens.
    /// Returns the ids removed.
    pub async fn trim_streams(
        &self,
        playing: &[String],
        orphans: bool,
    ) -> Result<Vec<String>, TorrentError> {
        let folder = self.config.downloads_dir();
        let streams: Vec<(String, u64, Vec<PathBuf>)> = self.session.with_torrents(|it| {
            it.filter(|(_, h)| h.output_folder().starts_with(&folder))
                .map(|(_, h)| {
                    let owned = h
                        .with_metadata(|m| {
                            m.file_infos
                                .iter()
                                .map(|f| h.output_folder().join(&f.relative_filename))
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    (
                        h.info_hash().as_string(),
                        h.stats().progress_bytes,
                        std::iter::once(h.output_folder().to_path_buf())
                            .chain(owned)
                            .collect(),
                    )
                })
                .collect()
        });
        let seen = {
            let _one = self.cache_file.lock();
            crate::cache::LastUsed::load(&self.config.session_dir())
        };
        let entries: Vec<crate::cache::Entry> = streams
            .iter()
            .map(|(id, bytes, _)| crate::cache::Entry {
                id: id.clone(),
                bytes: *bytes,
                last_used: seen.0.get(id).copied().unwrap_or(0),
            })
            .collect();
        let mut keep: Vec<String> = playing.to_vec();
        if let Some(last) = self.last_opened.lock().ok().and_then(|l| l.clone()) {
            keep.push(last);
        }
        let gone = crate::cache::evictions(&entries, self.stream_cap(), &keep);
        for id in &gone {
            tracing::info!(id, "the stream cache is over its cap; removed");
            self.remove(id, true).await?;
        }
        {
            let _one = self.cache_file.lock();
            let mut seen = crate::cache::LastUsed::load(&self.config.session_dir());
            seen.0
                .retain(|id, _| streams.iter().any(|(s, ..)| s == id) && !gone.contains(id));
            let _ = seen.save(&self.config.session_dir());
        }
        if orphans {
            let kept: Vec<&PathBuf> = streams
                .iter()
                .filter(|(id, ..)| !gone.contains(id))
                .flat_map(|(_, _, paths)| paths.iter())
                .collect();
            if let Ok(entries) = std::fs::read_dir(&folder) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let owned = kept.iter().any(|k| k.starts_with(&path) && **k != folder);
                    if !owned {
                        tracing::info!(path = %path.display(), "nothing streams from this; removed");
                        let _ = if path.is_dir() {
                            std::fs::remove_dir_all(&path)
                        } else {
                            std::fs::remove_file(&path)
                        };
                    }
                }
            }
        }
        Ok(gone)
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// The address this engine accepts peers on.
    /// Change the global limits while running, bytes per second; `None` is unlimited.
    pub fn set_limits(&self, download: Option<u32>, upload: Option<u32>) {
        self.session.ratelimits.set_download_bps(limit(download));
        self.session.ratelimits.set_upload_bps(limit(upload));
    }

    pub fn listen_addr(&self) -> Option<SocketAddr> {
        self.session.listen_addr()
    }

    /// Appendix F, I51: the connection's health now ([`crate::health`]). Peers that connected in are counted from each
    /// live torrent's peers (librqbit keeps no session-wide count of them).
    pub fn health(&self) -> crate::health::Health {
        let dht_nodes = self.session.get_dht().map(|d| {
            let s = d.stats();
            s.routing_table_size + s.routing_table_size_v6
        });
        // `with_torrents` takes a closure that may not change what it captures, so the counts come back as its value.
        let (peers, peers_in) = self.session.with_torrents(|all| {
            let (mut peers, mut peers_in) = (0u32, 0u32);
            for (_, h) in all {
                if let Some(live) = h.live() {
                    for p in live
                        .per_peer_stats_snapshot(Default::default())
                        .peers
                        .values()
                    {
                        peers += 1;
                        if p.counters.incoming_connections > 0 {
                            peers_in += 1;
                        }
                    }
                }
            }
            (peers, peers_in)
        });
        let adapter = self.config.bind_interface.clone();
        let adapter_up = adapter.as_ref().is_some_and(|name| {
            crate::settings::adapters()
                .iter()
                .any(|a| &a.name == name && a.connected)
        });
        crate::health::Health {
            port: self.listen_addr().map(|a| a.port()),
            dht_nodes,
            peers,
            peers_in,
            adapter,
            adapter_up,
        }
    }

    /// Add a torrent and wait until it is live. A magnet whose metadata does not arrive
    /// within `dead_swarm_after` is a dead swarm, said plainly.
    pub async fn add(&self, source: Source, opts: AddOptions) -> Result<String, TorrentError> {
        Ok(self.add_new(source, opts).await?.id)
    }

    /// [`Engine::add`], saying whether the engine held it already.
    pub async fn add_new(&self, source: Source, opts: AddOptions) -> Result<Added, TorrentError> {
        let (id, already) = self.add_once(source.clone(), opts.clone()).await?;
        // Held already, but its files deleted behind its back (a download cleared before
        // 2026-11-21 left its torrent in the session): it would count every piece as had and
        // serve files that are gone. Dropped, and added again from nothing.
        if already && self.drop_if_files_gone(&id).await? {
            let (id, _) = self.add_once(source, opts).await?;
            return Ok(Added { id, already: false });
        }
        Ok(Added { id, already })
    }

    /// Whether a torrent the engine holds has lost its files: something of it was fetched,
    /// and not one of its files is on disk any more. Such a torrent is taken out of the
    /// session (its record of pieces with it) and `true` is returned; a torrent with its
    /// files, or with nothing fetched yet, is left as it is.
    pub async fn drop_if_files_gone(&self, id: &str) -> Result<bool, TorrentError> {
        let h = self.handle(id)?;
        if h.stats().progress_bytes == 0 {
            return Ok(false);
        }
        let Ok(files) = self.files(id) else {
            return Ok(false);
        };
        let folder = h.output_folder();
        let on_disk = files
            .iter()
            .filter(|f| f.len > 0)
            .any(|f| folder.join(&f.path).exists());
        if on_disk {
            return Ok(false);
        }
        tracing::info!(
            id,
            "a held torrent's files are gone; dropped from the session"
        );
        self.session
            .delete(librqbit::api::TorrentIdOrHash::Id(h.id()), false)
            .await
            .map_err(engine_err)?;
        Ok(true)
    }

    /// One add: the torrent's id, and whether the session held it already.
    async fn add_once(
        &self,
        source: Source,
        opts: AddOptions,
    ) -> Result<(String, bool), TorrentError> {
        let trackers = match &source {
            Source::InfoHash { trackers, .. } if !trackers.is_empty() => Some(trackers.clone()),
            _ => None,
        };
        let add = match source {
            Source::Magnet(m) => {
                if !m.starts_with("magnet:?") {
                    return Err(TorrentError::BadInput("expected a magnet: link".into()));
                }
                AddTorrent::from_url(m)
            }
            Source::File(bytes) => AddTorrent::from_bytes(bytes),
            Source::InfoHash { ref hash, .. } => {
                if hash.len() != 40 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err(TorrentError::BadInput(
                        "an info hash is 40 hexadecimal characters".into(),
                    ));
                }
                AddTorrent::from_url(hash.to_ascii_lowercase())
            }
        };
        let options = AddTorrentOptions {
            paused: opts.paused,
            only_files: opts.only_files,
            overwrite: true,
            initial_peers: (!opts.initial_peers.is_empty()).then_some(opts.initial_peers),
            output_folder: opts.output_folder.map(|p| p.to_string_lossy().into_owned()),
            trackers,
            ratelimits: librqbit::limits::LimitsConfig {
                download_bps: limit(opts.download_limit),
                upload_bps: None,
            },
            ..Default::default()
        };
        let deadline = self.config.dead_swarm_after;
        let added = tokio::time::timeout(deadline, self.session.add_torrent(add, Some(options)))
            .await
            .map_err(|_| TorrentError::DeadSwarm(deadline.as_secs()))?
            .map_err(|e| TorrentError::BadInput(format!("{e:#}")))?;
        let (handle, already) = match added {
            AddTorrentResponse::Added(_, h) => (h, false),
            AddTorrentResponse::AlreadyManaged(_, h) => (h, true),
            AddTorrentResponse::ListOnly(_) => {
                return Err(TorrentError::Engine("list-only".into()))
            }
        };
        if !opts.paused {
            handle.wait_until_initialized().await.map_err(engine_err)?;
        }
        Ok((handle.info_hash().as_string(), already))
    }

    fn handle(&self, id: &str) -> Result<Handle, TorrentError> {
        let hash =
            librqbit::dht::Id20::from_str(id).map_err(|_| TorrentError::Unknown(id.into()))?;
        self.session
            .get(librqbit::api::TorrentIdOrHash::Hash(hash))
            .ok_or_else(|| TorrentError::Unknown(id.into()))
    }

    /// A download's own seeding rule (Appendix F, I49), or None to follow the default.
    pub fn set_seeding(&self, id: &str, policy: Option<SeedingPolicy>) {
        if let Ok(mut rules) = self.seeding.lock() {
            match policy {
                Some(p) => {
                    rules.insert(id.to_ascii_lowercase(), p);
                }
                None => {
                    rules.remove(&id.to_ascii_lowercase());
                }
            }
        }
    }

    pub fn files(&self, id: &str) -> Result<Vec<TorrentFile>, TorrentError> {
        self.handle(id)?
            .with_metadata(|m| {
                m.file_infos
                    .iter()
                    .enumerate()
                    .map(|(index, f)| TorrentFile {
                        index,
                        path: f.relative_filename.to_string_lossy().replace('\\', "/"),
                        len: f.len,
                    })
                    .collect()
            })
            .map_err(engine_err)
    }

    /// Whether the engine already has this torrent.
    pub fn has(&self, id: &str) -> bool {
        self.handle(id).is_ok()
    }

    /// The file to play (`select::choose`), or `NoVideo`.
    pub fn main_file(&self, id: &str, wanted: Wanted) -> Result<TorrentFile, TorrentError> {
        let files = self.files(id)?;
        let index = select::choose(&files, wanted).ok_or(TorrentError::NoVideo)?;
        Ok(files[index].clone())
    }

    /// Where a file of this torrent is, or will be, on disk. librqbit's output folder
    /// already holds the torrent's own subfolder, so this is a plain join (checked by
    /// `a_finished_file_on_disk_matches_the_source` in the swarm tests).
    pub fn file_path(&self, id: &str, file: &TorrentFile) -> Result<PathBuf, TorrentError> {
        Ok(self.handle(id)?.output_folder().join(&file.path))
    }

    /// A reader over one file that pulls the pieces it needs at top priority.
    pub async fn stream(&self, id: &str, file: usize) -> Result<Box<dyn ReadSeek>, TorrentError> {
        let h = self.handle(id)?;
        let s = h.stream(file).await.map_err(engine_err)?;
        Ok(Box::new(s))
    }

    /// What the streaming server serves for one file of a torrent: the file on disk
    /// once the torrent has finished, otherwise a live stream that pulls the pieces it
    /// needs. Each request gets its own reader, so concurrent seeks do not interfere.
    pub fn stream_source(
        self: &Arc<Self>,
        id: &str,
        file: &TorrentFile,
    ) -> Result<Arc<dyn server::Source>, TorrentError> {
        self.handle(id)?;
        Ok(Arc::new(TorrentStream {
            engine: self.clone(),
            id: id.to_string(),
            path: self.file_path(id, file)?,
            file: file.clone(),
        }))
    }

    /// Wait until the torrent has a live peer or is complete. A torrent nobody is
    /// sharing would otherwise make a stream wait forever, which the player would show
    /// as a spinner that never ends (E4).
    pub async fn wait_for_peers(&self, id: &str) -> Result<(), TorrentError> {
        let deadline = tokio::time::Instant::now() + self.config.dead_swarm_after;
        loop {
            let s = self.status(id)?;
            if s.finished || s.live_peers > 0 {
                return Ok(());
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(TorrentError::DeadSwarm(
                    self.config.dead_swarm_after.as_secs(),
                ));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Wait until a torrent has finished checking what is already on disk — after a
    /// restart, its progress is not known until then.
    pub async fn wait_ready(&self, id: &str) -> Result<(), TorrentError> {
        self.handle(id)?
            .wait_until_initialized()
            .await
            .map_err(engine_err)
    }

    pub fn status(&self, id: &str) -> Result<Status, TorrentError> {
        Ok(status_of(&self.handle(id)?))
    }

    pub fn list(&self) -> Vec<Status> {
        self.session
            .with_torrents(|it| it.map(|(_, h)| status_of(h)).collect())
    }

    pub async fn pause(&self, id: &str) -> Result<(), TorrentError> {
        let h = self.handle(id)?;
        self.session.pause(&h).await.map_err(engine_err)
    }

    pub async fn resume(&self, id: &str) -> Result<(), TorrentError> {
        let h = self.handle(id)?;
        self.session.unpause(&h).await.map_err(engine_err)
    }

    pub async fn remove(&self, id: &str, delete_files: bool) -> Result<(), TorrentError> {
        let h = self.handle(id)?;
        self.session
            .delete(librqbit::api::TorrentIdOrHash::Id(h.id()), delete_files)
            .await
            .map_err(engine_err)
    }

    /// Stop the session, saving its state for the next start, and return only once it has
    /// ended. librqbit's own `stop` pauses every torrent and waits a fixed second; the
    /// torrents' files and their record of finished pieces are released, and that record
    /// written, only when the last reference to the session goes, from background tasks.
    /// A start that follows too soon (an app restart, or a slow machine) could find the
    /// files still held and the record unwritten, and lose the download's progress (D83).
    pub async fn stop(self) {
        self.watcher.abort();
        let _ = self.watcher.await;
        self.session.stop().await;
        let gone = Arc::downgrade(&self.session);
        let bitv = bitv_files(&self.config.session_dir());
        drop(self.session);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        // The session's tasks end once cancelled; each torrent's record is written as it drops.
        while std::time::Instant::now() < deadline {
            let written = bitv.iter().all(|(path, before)| {
                std::fs::metadata(path)
                    .and_then(|m| m.modified())
                    .map_or(true, |now| Some(now) != *before)
            });
            if gone.upgrade().is_none() && written {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tracing::warn!("the torrent session took over 5 s to end; progress may be re-checked");
    }
}

/// Each torrent's record of finished pieces (`<info hash>.bitv`) with when it was last written.
fn bitv_files(dir: &std::path::Path) -> Vec<(PathBuf, Option<std::time::SystemTime>)> {
    std::fs::read_dir(dir)
        .map(|it| {
            it.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "bitv"))
                .map(|p| {
                    let m = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
                    (p, m)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// librqbit's speed unit, in bytes per second.
const MIB_PER_SECOND: f64 = 1024.0 * 1024.0;

fn status_of(h: &Handle) -> Status {
    let s = h.stats();
    let state = match s.state {
        librqbit::TorrentStatsState::Initializing { .. } => State::Initializing,
        librqbit::TorrentStatsState::Live => State::Live,
        librqbit::TorrentStatsState::Paused => State::Paused,
        librqbit::TorrentStatsState::Error => State::Error,
    };
    let (down, up, peers) = s
        .live
        .as_ref()
        .map(|l| {
            // librqbit's `mbps` is MEBIBYTES per second, despite the name: its estimator
            // divides bytes per second by 1024 twice, and its own `Speed::as_bytes`
            // multiplies back the same way. Read as megabits until Phase 13, which made
            // every reported speed 8.4 times too low (found by the advisor's trials).
            (
                l.download_speed.mbps * MIB_PER_SECOND,
                l.upload_speed.mbps * MIB_PER_SECOND,
                l.snapshot.peer_stats.live,
            )
        })
        .unwrap_or((0.0, 0.0, 0));
    Status {
        id: h.info_hash().as_string(),
        name: h.name(),
        state,
        progress_bytes: s.progress_bytes,
        total_bytes: s.total_bytes,
        uploaded_bytes: s.uploaded_bytes,
        download_bps: down,
        upload_bps: up,
        live_peers: peers,
        finished: s.finished,
        error: s.error,
    }
}

/// The seeding rules, enforced: a finished torrent that has shared enough under its rule (its own, or the
/// default) is paused, which stops it uploading. Polls rather than subscribes because librqbit exposes no
/// completion event; once a second is far finer than any rule needs.
async fn watch_completion(
    session: Arc<Session>,
    default: SeedingPolicy,
    rules: Arc<std::sync::Mutex<HashMap<String, SeedingPolicy>>>,
) {
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    // When each torrent was first seen finished, for a rule by time.
    let mut finished_at: HashMap<String, std::time::Instant> = HashMap::new();
    loop {
        tick.tick().await;
        let rules_now = rules.lock().map(|r| r.clone()).unwrap_or_default();
        let live: Vec<(String, u64, u64, Handle)> = session.with_torrents(|it| {
            it.filter_map(|(_, h)| {
                let s = h.stats();
                (s.finished && matches!(s.state, librqbit::TorrentStatsState::Live)).then(|| {
                    (
                        h.info_hash().as_string(),
                        s.uploaded_bytes,
                        s.total_bytes,
                        h.clone(),
                    )
                })
            })
            .collect()
        });
        let mut finished = Vec::new();
        for (id, uploaded, total, h) in live {
            let since = *finished_at
                .entry(id.clone())
                .or_insert_with(std::time::Instant::now);
            let policy = rules_now.get(&id).copied().unwrap_or(default);
            if seeding_done(policy, uploaded, total, since.elapsed().as_secs()) {
                finished.push(h);
            }
        }
        for h in finished {
            if let Err(e) = session.pause(&h).await {
                tracing::warn!(error = %e, "could not stop seeding a finished torrent");
            } else {
                tracing::info!(torrent = %h.info_hash().as_string(), "finished; seeding stopped");
            }
        }
    }
}

struct TorrentStream {
    engine: Arc<Engine>,
    id: String,
    path: PathBuf,
    file: TorrentFile,
}

impl server::Source for TorrentStream {
    fn len(&self) -> u64 {
        self.file.len
    }

    fn content_type(&self) -> &str {
        server::content_type_for(&self.file.path)
    }

    fn open(&self, from: u64) -> OpenFuture<'_> {
        Box::pin(async move {
            let io = |e: TorrentError| std::io::Error::other(e.to_string());
            let status = self.engine.status(&self.id).map_err(io)?;
            let mut reader = if status.finished {
                // Complete, and possibly paused by the seeding policy: read the disk.
                Box::new(tokio::fs::File::open(&self.path).await?) as Box<dyn ReadSeek>
            } else {
                self.engine.wait_for_peers(&self.id).await.map_err(io)?;
                self.engine
                    .stream(&self.id, self.file.index)
                    .await
                    .map_err(io)?
            };
            reader.seek(std::io::SeekFrom::Start(from)).await?;
            Ok(Box::new(reader) as _)
        })
    }
}
