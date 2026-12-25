//! What moves the bytes (ADR-0029): librqbit in-process by default, the user's own
//! qBittorrent when configured. The queue does not care which.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use sinephile_persistence::repositories::Download;
use sinephile_torrent::{AddOptions, Engine, Source, Wanted};

#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    #[error("{0} is not running")]
    Unavailable(&'static str),
    #[error("{0}")]
    Refused(String),
    #[error("no download with id {0}")]
    Unknown(String),
}

/// A download's progress as its backend reports it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    /// Bytes per second.
    pub speed: f64,
    pub peers: u32,
    pub finished: bool,
    pub error: Option<String>,
}

#[async_trait]
pub trait Backend: Send + Sync {
    /// "librqbit" | "qbittorrent", as stored in `downloads.backend`.
    fn name(&self) -> &'static str;
    /// Whether it can take work now. librqbit always can; qBittorrent only if running.
    async fn available(&self) -> bool;
    /// Whether it can fetch this download at all (qBittorrent takes links and hashes,
    /// not a `.torrent` file's bytes).
    fn accepts(&self, _d: &Download) -> bool {
        true
    }
    /// Whether it already holds this download (after a restart, it may not).
    async fn holds(&self, id: &str) -> bool;
    /// Start fetching into `dir`; returns the backend's id for it.
    async fn add(&self, d: &Download, dir: &Path) -> Result<String, BackendError>;
    async fn progress(&self, id: &str) -> Result<Progress, BackendError>;
    async fn pause(&self, id: &str) -> Result<(), BackendError>;
    async fn resume(&self, id: &str) -> Result<(), BackendError>;
    async fn remove(&self, id: &str, delete_files: bool) -> Result<(), BackendError>;
    /// The finished download's video file: the one wanted (`file`, a season pack's
    /// episode) when the download names one, else the feature as the selection rules see it.
    async fn video_file(&self, id: &str, file: Option<usize>) -> Result<PathBuf, BackendError>;
    /// Fetch only `file` of this torrent (Phase 16: a source points at one episode in a
    /// season pack, and the whole pack was downloaded). Called each tick until it returns
    /// true: a backend that learns the file list late (qBittorrent, from a magnet link)
    /// applies it once it can. One that chose the file when it was added says so at once.
    async fn keep_only(&self, _id: &str, _file: usize) -> Result<bool, BackendError> {
        Ok(true)
    }

    // Appendix F, I84: one episode of a season pack, when two of them share one torrent. `file` is the download's own
    // file (None: the whole torrent); a backend that cannot tell the files apart does what the torrent-level call does.

    /// [`Backend::progress`] of the download's own file.
    async fn progress_of(&self, id: &str, _file: Option<usize>) -> Result<Progress, BackendError> {
        self.progress(id).await
    }
    /// [`Backend::pause`] for one file: the torrent pauses only with the last file it fetches.
    async fn pause_file(&self, id: &str, _file: Option<usize>) -> Result<(), BackendError> {
        self.pause(id).await
    }
    /// [`Backend::resume`] for one file.
    async fn resume_file(&self, id: &str, _file: Option<usize>) -> Result<(), BackendError> {
        self.resume(id).await
    }
    /// [`Backend::remove`] for one file: the torrent goes only with the last file it fetches.
    async fn remove_file(
        &self,
        id: &str,
        _file: Option<usize>,
        delete_files: bool,
    ) -> Result<(), BackendError> {
        self.remove(id, delete_files).await
    }
    /// Where a torrent keeps its files, if the backend says (recorded so a restart adds it back there).
    fn folder(&self, _id: &str) -> Option<PathBuf> {
        None
    }
}

/// What happens to one file of a torrent several downloads share (Appendix F, I84: two episodes of one season pack).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Another download of the torrent wants this file.
    Join,
    Pause,
    Resume,
    /// Its download is cancelled or cleared.
    Leave,
}

/// What the torrent does after a [`Change`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// Fetch these files, and run.
    Fetch(Vec<usize>),
    /// Paused, so this file alone, and run again: the episodes paused before stay paused.
    FetchAndResume(Vec<usize>),
    /// The last file it fetched paused: pause the torrent, keeping the choice for when it resumes.
    Pause,
    /// The last file it fetched left: remove the torrent.
    Remove,
}

/// A torrent fetching `fetching` (and `paused` or not) after `change` to `file`. The torrent fetches the files of the
/// downloads that run; it pauses, or goes, only with the last of them.
pub fn selection_after(fetching: &[usize], file: usize, change: Change, paused: bool) -> Selection {
    let mut rest: Vec<usize> = fetching.iter().copied().filter(|&f| f != file).collect();
    match change {
        Change::Join | Change::Resume if paused => Selection::FetchAndResume(vec![file]),
        Change::Join | Change::Resume => {
            rest.push(file);
            rest.sort_unstable();
            Selection::Fetch(rest)
        }
        Change::Pause if rest.is_empty() => Selection::Pause,
        Change::Leave if rest.is_empty() => Selection::Remove,
        Change::Pause | Change::Leave => Selection::Fetch(rest),
    }
}

/// What a download's `source` and `torrent` columns say to fetch. An info hash may carry
/// the trackers its source named: `infohash:<hex>|<tracker>|<tracker>`. (Supplied by the
/// source at run time, like everything about a torrent; the app ships none.)
pub fn source_of(d: &Download) -> Result<Source, BackendError> {
    if let Some(bytes) = &d.torrent {
        return Ok(Source::File(bytes.clone()));
    }
    if d.source.starts_with("magnet:") {
        return Ok(Source::Magnet(d.source.clone()));
    }
    if let Some(rest) = d.source.strip_prefix("infohash:") {
        let mut parts = rest.split('|');
        let hash = parts.next().unwrap_or_default().to_string();
        let trackers = parts
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect();
        return Ok(Source::InfoHash { hash, trackers });
    }
    Err(BackendError::Refused(format!("cannot fetch {}", d.title)))
}

/// The `source` column for an info hash and the trackers its source named, the form
/// [`source_of`] reads. A tracker holding `|` is dropped rather than split in two.
pub fn source_for(hash: &str, trackers: &[String]) -> String {
    let mut s = format!("infohash:{}", hash.to_ascii_lowercase());
    for t in trackers
        .iter()
        .filter(|t| !t.is_empty() && !t.contains('|'))
    {
        s.push('|');
        s.push_str(t);
    }
    s
}

/// A download's own folder name: its title, with what Windows forbids in a name removed.
pub fn folder_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim();
    if cleaned.is_empty() {
        "Download".into()
    } else {
        cleaned.to_string()
    }
}

/// librqbit, in-process: the engine streaming already uses.
pub struct Rqbit {
    engine: Arc<Engine>,
    /// Peers to try first. Empty in the app; the tests' loopback seeder.
    pub initial_peers: Vec<SocketAddr>,
}

impl Rqbit {
    pub fn new(engine: Arc<Engine>) -> Self {
        Self {
            engine,
            initial_peers: Vec::new(),
        }
    }

    /// The files a torrent fetches: every one when it chose none.
    fn fetching(&self, id: &str) -> Result<Vec<usize>, BackendError> {
        match self.engine.selected_files(id).map_err(refused)? {
            Some(files) => Ok(files),
            None => Ok(self
                .engine
                .files(id)
                .map_err(refused)?
                .iter()
                .map(|f| f.index)
                .collect()),
        }
    }

    /// Appendix F, I84: one file's [`Change`], applied to a torrent other downloads may share.
    async fn apply(
        &self,
        id: &str,
        file: usize,
        change: Change,
        delete_files: bool,
    ) -> Result<(), BackendError> {
        let paused = self
            .engine
            .status(id)
            .is_ok_and(|s| s.state == sinephile_torrent::engine::State::Paused);
        match selection_after(&self.fetching(id)?, file, change, paused) {
            Selection::Fetch(files) => self
                .engine
                .select_files(id, &files)
                .await
                .map_err(refused)?,
            Selection::FetchAndResume(files) => {
                self.engine
                    .select_files(id, &files)
                    .await
                    .map_err(refused)?;
                self.engine.resume(id).await.map_err(refused)?;
            }
            Selection::Pause => self.engine.pause(id).await.map_err(refused)?,
            Selection::Remove => {
                return self.engine.remove(id, delete_files).await.map_err(refused)
            }
        }
        // Its own file, when it left with its files deleted and others carry on: if Windows lets it go (librqbit may
        // still have it open, and then it goes with the torrent).
        if change == Change::Leave && delete_files {
            if let Some(f) = self
                .engine
                .files(id)
                .ok()
                .and_then(|fs| fs.into_iter().find(|f| f.index == file))
            {
                if let Ok(path) = self.engine.file_path(id, &f) {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        Ok(())
    }

    /// The folder a torrent's files are in: a file's path less the path inside the torrent.
    fn output_folder(&self, id: &str) -> Option<PathBuf> {
        let files = self.engine.files(id).ok()?;
        let first = files.first()?;
        let path = self.engine.file_path(id, first).ok()?;
        let depth = Path::new(&first.path).components().count();
        path.ancestors().nth(depth).map(Path::to_path_buf)
    }
}

fn refused(e: impl std::fmt::Display) -> BackendError {
    BackendError::Refused(e.to_string())
}

#[async_trait]
impl Backend for Rqbit {
    fn name(&self) -> &'static str {
        "librqbit"
    }

    /// Torrents only: a web address is `Direct`'s.
    fn accepts(&self, d: &Download) -> bool {
        !crate::direct::is_web(d)
    }

    async fn available(&self) -> bool {
        true
    }

    async fn holds(&self, id: &str) -> bool {
        self.engine.has(id)
    }

    async fn add(&self, d: &Download, dir: &Path) -> Result<String, BackendError> {
        let limit = d
            .limit_kib
            .and_then(|k| u32::try_from(k.saturating_mul(1024)).ok());
        // The folder chosen for it (I84: a pack's, shared by its episodes, and where a restart finds it again), else
        // one named after it.
        let target = d
            .folder
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join(folder_name(&d.title)));
        let wanted = d.file_index.and_then(|i| usize::try_from(i).ok());
        let options = || AddOptions {
            initial_peers: self.initial_peers.clone(),
            output_folder: Some(target.clone()),
            download_limit: limit,
            // A season pack's one episode, when the source chose it: only that file.
            only_files: wanted.map(|i| vec![i]),
            ..Default::default()
        };
        // Appendix F, I49: its own seeding rule, if it has one; the default otherwise.
        let rule = d.seeding.as_deref().and_then(seeding_rule);
        let added = self
            .engine
            .add_new(source_of(d)?, options())
            .await
            .map_err(refused)?;
        let id = added.id;
        // Appendix F, I84: held already as a download, for another episode of the same pack: this one joins what it
        // fetches, in the folder it has. Moving it, as below, took the torrent over from the first episode.
        if added.already && !self.engine.is_stream(&id) {
            match wanted {
                Some(file) => self.apply(&id, file, Change::Join, false).await?,
                None => {
                    let all = self.engine.files(&id).map_err(refused)?;
                    let all: Vec<usize> = all.iter().map(|f| f.index).collect();
                    self.engine.select_files(&id, &all).await.map_err(refused)?;
                }
            }
            self.engine.set_seeding(&id, rule);
            return Ok(id);
        }
        // The film page starts a torrent to stream before anyone asks to download it
        // (D61), into the engine's own folder. Moved into the downloads folder with the
        // pieces it already has, so the download carries on rather than starting again.
        if let Some(old) = self.output_folder(&id) {
            if old != target {
                self.engine.remove(&id, false).await.map_err(refused)?;
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).ok();
                }
                if !target.exists() {
                    // Same drive: a rename. Another drive: the pieces are fetched again.
                    std::fs::rename(&old, &target).ok();
                }
                let id = self
                    .engine
                    .add(source_of(d)?, options())
                    .await
                    .map_err(refused)?;
                self.engine.set_seeding(&id, rule);
                return Ok(id);
            }
        }
        self.engine.set_seeding(&id, rule);
        Ok(id)
    }

    async fn progress(&self, id: &str) -> Result<Progress, BackendError> {
        let s = self
            .engine
            .status(id)
            .map_err(|_| BackendError::Unknown(id.into()))?;
        Ok(Progress {
            done: s.progress_bytes,
            total: s.total_bytes,
            speed: s.download_bps,
            peers: s.live_peers,
            finished: s.finished,
            error: s.error,
        })
    }

    async fn pause(&self, id: &str) -> Result<(), BackendError> {
        self.engine.pause(id).await.map_err(refused)
    }

    async fn resume(&self, id: &str) -> Result<(), BackendError> {
        self.engine.resume(id).await.map_err(refused)
    }

    async fn remove(&self, id: &str, delete_files: bool) -> Result<(), BackendError> {
        self.engine.remove(id, delete_files).await.map_err(refused)
    }

    async fn video_file(&self, id: &str, file: Option<usize>) -> Result<PathBuf, BackendError> {
        let chosen = match file {
            Some(i) => self
                .engine
                .files(id)
                .map_err(refused)?
                .into_iter()
                .find(|f| f.index == i)
                .ok_or_else(|| BackendError::Refused(format!("the torrent has no file {i}")))?,
            None => self
                .engine
                .main_file(id, Wanted::default())
                .map_err(refused)?,
        };
        self.engine.file_path(id, &chosen).map_err(refused)
    }

    async fn progress_of(&self, id: &str, file: Option<usize>) -> Result<Progress, BackendError> {
        let Some(file) = file else {
            return self.progress(id).await;
        };
        let s = self
            .engine
            .status(id)
            .map_err(|_| BackendError::Unknown(id.into()))?;
        let Some(f) = self
            .engine
            .files(id)
            .map_err(refused)?
            .into_iter()
            .find(|f| f.index == file)
        else {
            return self.progress(id).await;
        };
        // Bytes of whole pieces checked, per file: nothing until the torrent has checked what it has.
        let have = self
            .engine
            .file_progress(id)
            .ok()
            .and_then(|p| p.get(file).copied())
            .unwrap_or(0);
        Ok(Progress {
            done: have.min(f.len),
            total: f.len,
            speed: s.download_bps,
            peers: s.live_peers,
            finished: f.len > 0 && have >= f.len,
            error: s.error,
        })
    }

    async fn pause_file(&self, id: &str, file: Option<usize>) -> Result<(), BackendError> {
        match file {
            Some(file) => self.apply(id, file, Change::Pause, false).await,
            None => self.pause(id).await,
        }
    }

    async fn resume_file(&self, id: &str, file: Option<usize>) -> Result<(), BackendError> {
        match file {
            Some(file) => self.apply(id, file, Change::Resume, false).await,
            None => self.resume(id).await,
        }
    }

    async fn remove_file(
        &self,
        id: &str,
        file: Option<usize>,
        delete_files: bool,
    ) -> Result<(), BackendError> {
        match file {
            Some(file) => self.apply(id, file, Change::Leave, delete_files).await,
            None => self.remove(id, delete_files).await,
        }
    }

    fn folder(&self, id: &str) -> Option<PathBuf> {
        self.output_folder(id)
    }
}

/// A download's seeding rule as stored (Appendix F, I49): "stop", "keep", "ratio:<tenths>" or "hours:<hours>"; anything
/// else is no rule of its own (the default applies).
pub fn seeding_rule(text: &str) -> Option<sinephile_torrent::SeedingPolicy> {
    use sinephile_torrent::SeedingPolicy as P;
    let number = |prefix: &str| {
        text.strip_prefix(prefix)
            .and_then(|n| n.trim().parse::<u32>().ok())
            .filter(|n| *n > 0)
    };
    match text.trim() {
        "stop" => Some(P::StopAtCompletion),
        "keep" => Some(P::KeepSeeding),
        _ => {
            if let Some(r) = number("ratio:") {
                Some(P::Until {
                    ratio_tenths: Some(r),
                    hours: None,
                })
            } else {
                number("hours:").map(|h| P::Until {
                    ratio_tenths: None,
                    hours: Some(h),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_packs_torrent_fetches_the_episodes_that_run_and_stops_with_the_last() {
        use super::{selection_after as after, Change, Selection::*};
        use Change::{Join, Leave, Resume};
        // Episode 3 joins episode 1, running: both fetched.
        assert_eq!(after(&[0], 2, Join, false), Fetch(vec![0, 2]));
        // Joined while the torrent was paused (episode 1 paused by hand): this one alone, and it runs.
        assert_eq!(after(&[0], 2, Join, true), FetchAndResume(vec![2]));
        // One paused of two: the other carries on; the last paused pauses the torrent.
        assert_eq!(after(&[0, 2], 0, Change::Pause, false), Fetch(vec![2]));
        assert_eq!(after(&[2], 2, Change::Pause, false), Pause);
        // Resumed: back with the others, or alone if everything was paused.
        assert_eq!(after(&[2], 0, Resume, false), Fetch(vec![0, 2]));
        assert_eq!(after(&[2], 0, Resume, true), FetchAndResume(vec![0]));
        // One cancelled of two: the other carries on; the last goes with the torrent.
        assert_eq!(after(&[0, 2], 2, Leave, false), Fetch(vec![0]));
        assert_eq!(after(&[0], 0, Leave, false), Remove);
        // Joining twice changes nothing.
        assert_eq!(after(&[0, 2], 2, Join, false), Fetch(vec![0, 2]));
    }

    #[test]
    fn a_downloads_own_seeding_rule_is_read() {
        use sinephile_torrent::SeedingPolicy as P;
        assert_eq!(seeding_rule("stop"), Some(P::StopAtCompletion));
        assert_eq!(seeding_rule("keep"), Some(P::KeepSeeding));
        assert_eq!(
            seeding_rule("ratio:15"),
            Some(P::Until {
                ratio_tenths: Some(15),
                hours: None
            })
        );
        assert_eq!(
            seeding_rule("hours:24"),
            Some(P::Until {
                ratio_tenths: None,
                hours: Some(24)
            })
        );
        assert_eq!(seeding_rule("ratio:0"), None);
        assert_eq!(seeding_rule("ratio:lots"), None);
        assert_eq!(seeding_rule(""), None);
    }

    use super::*;

    fn with_source(source: String) -> Download {
        Download {
            id: 1,
            media_item_id: None,
            title: "T".into(),
            source,
            torrent: None,
            backend: "librqbit".into(),
            backend_id: None,
            priority: 0,
            state: sinephile_persistence::repositories::DownloadState::Queued,
            total_bytes: None,
            done_bytes: 0,
            limit_kib: None,
            not_before: None,
            reason: None,
            error: None,
            file_path: None,
            added_at: String::new(),
            finished_at: None,
            file_index: None,
            seeding: None,
            folder: None,
        }
    }

    #[test]
    fn an_info_hash_and_its_trackers_survive_the_source_column() {
        let trackers = vec![
            "http://example.org/x".to_string(),
            String::new(),
            "http://example.org/bad|split".to_string(),
            "udp://example.net:6969".to_string(),
        ];
        let source = source_for("ABC123", &trackers);
        match source_of(&with_source(source)).unwrap() {
            Source::InfoHash { hash, trackers } => {
                assert_eq!(hash, "abc123");
                assert_eq!(trackers, ["http://example.org/x", "udp://example.net:6969"]);
            }
            _ => panic!("an info hash"),
        }
    }

    #[test]
    fn a_folder_name_is_one_windows_accepts() {
        assert_eq!(folder_name("Face/Off: Redux?"), "Face Off  Redux");
        assert_eq!(folder_name("..."), "Download");
    }
}
