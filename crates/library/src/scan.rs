//! Scanning a library folder: find the video files, reconcile them with what is stored,
//! and identify what is new.
//!
//! - **Walk** the folder (no probing, no hashing: a name, a size and a modification time
//!   each), so 10,000 files are listed in seconds.
//! - **Reconcile.** A file at a known path with the same size and time is unchanged. A file
//!   that vanished is marked missing; a new path with the size and time of a missing file
//!   is that file, moved or renamed, and keeps its row and its match (Phase 12 E4).
//!   Windows keeps a file's modification time across a rename or a move within a volume.
//! - **Identify** what is new or changed, several at once, sharing catalogue searches
//!   between a series' episodes. FFprobe runs only when the name alone was not enough.
//! - Whatever is still missing at the end is gone, and is removed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use futures::stream::{self, StreamExt};
use sinephile_persistence::repositories::{
    FileMatch, LibraryRepository, LocalFile, MatchMethod, NewLocalFile, Probe, Upserted,
};
use sinephile_persistence::{Db, DbError};

use crate::identify::{identify_with, Cache, Evidence, Identification, ACCEPT_AT};

/// Video containers a library holds.
pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "m4v", "mov", "wmv", "mpg", "mpeg", "ts", "m2ts", "webm", "flv", "ogv",
    "vob", "divx", "rmvb", "ogm",
];

/// What runs FFprobe: `probe::ffprobe` in the app, a stand-in in tests.
pub type Prober = fn(&Path) -> Option<Probe>;

/// How many files are identified at once. The pool has eight connections; one is left
/// for the app.
pub const PARALLEL: usize = 7;

/// A file as the walk finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnDisk {
    pub path: PathBuf,
    pub size: i64,
    /// Seconds and nanoseconds since 1970, as text: exact, and comparable as a string.
    pub modified: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Walking { found: usize },
    Identifying { done: usize, total: usize },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub files: usize,
    pub new: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub moved: usize,
    pub removed: u64,
    /// Identified and accepted without asking.
    pub accepted: usize,
    /// Identified, but below the threshold: in the review queue.
    pub asked: usize,
    pub probed: usize,
    /// Files already known to be a show's, given their episode now that the catalogue lists it (Phase 24).
    pub placed: usize,
    /// A release's extras given to their title (Appendix F, I15).
    pub extras: usize,
    pub elapsed_ms: u128,
    /// Books and comics among the files, and those of them put on a shelf now (Phase 26).
    pub books: usize,
    pub shelved: usize,
    /// The folder's root was not there (a drive not connected): nothing was scanned, and nothing marked missing
    /// (Appendix F, I28).
    pub unreachable: bool,
}

/// How long a file may be missing before the library forgets it (Appendix F, I28).
pub const QUIET_DAYS: i64 = 30;

pub fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// A release's sample clip, not the film: "sample" in the name and small.
fn is_sample(path: &Path, size: i64) -> bool {
    let name = path
        .file_stem()
        .and_then(|n| n.to_str())
        .map(filename_parser::comparable)
        .unwrap_or_default();
    size < 300 * 1024 * 1024 && name.split(' ').any(|w| w == "sample")
}

pub fn modified_text(time: SystemTime) -> Option<String> {
    let d = time.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("{}.{:09}", d.as_secs(), d.subsec_nanos()))
}

/// One file's size and time, if it is a video worth listing.
pub fn on_disk(path: &Path) -> Option<OnDisk> {
    if !is_video(path) {
        return None;
    }
    measured(path).filter(|f| !is_sample(path, f.size))
}

/// One file's size and time.
pub fn measured(path: &Path) -> Option<OnDisk> {
    let meta = std::fs::metadata(path).ok()?;
    meta.is_file().then(|| OnDisk {
        path: path.to_path_buf(),
        size: meta.len() as i64,
        modified: meta.modified().ok().and_then(modified_text),
    })
}

/// Folders Windows keeps for itself, or that the user has hidden. Decided by the
/// folder's attributes and two system names, never by its first character: "$9.99 (2008)"
/// and ".45 (2006)" are films (found by `eval scan`, which lost both).
fn skipped(entry: &walkdir::DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    if name.eq_ignore_ascii_case("$RECYCLE.BIN")
        || name.eq_ignore_ascii_case("System Volume Information")
    {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 0x2;
        const SYSTEM: u32 = 0x4;
        entry
            .metadata()
            .is_ok_and(|m| m.file_attributes() & (HIDDEN | SYSTEM) != 0)
    }
    #[cfg(not(windows))]
    {
        name.starts_with('.')
    }
}

/// What a folder holds.
#[derive(Debug, Default)]
pub struct Walked {
    pub videos: Vec<OnDisk>,
    /// The videos beside a film that are not films (Appendix F, I15), which `crate::extras` gives to their titles.
    pub extras: Vec<PathBuf>,
    /// Books and comics (Phase 26): files, and folders of pictures.
    pub books: Vec<OnDisk>,
}

/// Every video under `root`. System and hidden folders are skipped; links are not
/// followed (a loop would never end). A release's extras (featurettes, interviews, menus)
/// are not the library's: left out, so none is ever searched for as a film (Phase 16).
pub fn walk(root: &Path, progress: &(dyn Fn(Progress) + Sync)) -> Vec<OnDisk> {
    walk_all(root, false, progress).videos
}

/// Everything under `root` a library holds. In a folder of books (`reading`) there are no videos, and more is a book.
pub fn walk_all(root: &Path, reading: bool, progress: &(dyn Fn(Progress) + Sync)) -> Walked {
    let mut out = Walked::default();
    let mut pictures: HashMap<PathBuf, (usize, OnDisk)> = HashMap::new();
    let entries = walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !skipped(e));
    for entry in entries.flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if crate::books::is_book(path, reading) {
            out.books.extend(measured(path));
        } else if reading {
            if sinephile_reading::pages::is_page(&entry.file_name().to_string_lossy()) {
                gather(&mut pictures, path);
            }
        } else {
            let name = entry.file_name().to_string_lossy();
            if crate::folders::is_extra(&folders_between(root, path), &name) {
                if is_video(path) {
                    out.extras.push(path.to_path_buf());
                }
                continue;
            }
            out.videos.extend(on_disk(path));
        }
        let found = out.videos.len() + out.books.len();
        if found % 500 == 0 && found > 0 {
            progress(Progress::Walking { found });
        }
    }
    // A folder of pictures is a book, unless they lie beside books, as covers do.
    let beside: HashSet<PathBuf> = out
        .books
        .iter()
        .filter_map(|b| b.path.parent().map(Path::to_path_buf))
        .collect();
    out.books.extend(
        pictures
            .into_iter()
            .filter(|(dir, (pages, _))| {
                *pages >= crate::books::FEWEST_PAGES && !beside.contains(dir) && dir != root
            })
            .map(|(_, (_, book))| book),
    );
    out.books.sort_by(|a, b| a.path.cmp(&b.path));
    progress(Progress::Walking {
        found: out.videos.len() + out.books.len(),
    });
    out
}

/// One more page of the folder it lies in: as large as all of them, and as new as the newest.
fn gather(pictures: &mut HashMap<PathBuf, (usize, OnDisk)>, page: &Path) {
    let (Some(dir), Some(page)) = (page.parent(), measured(page)) else {
        return;
    };
    let (pages, book) = pictures.entry(dir.to_path_buf()).or_insert_with(|| {
        let book = OnDisk {
            path: dir.to_path_buf(),
            size: 0,
            modified: None,
        };
        (0, book)
    });
    *pages += 1;
    book.size += page.size;
    book.modified = std::mem::take(&mut book.modified).max(page.modified);
}

/// One folder of pictures as a book, if it is one.
pub fn picture_folder(dir: &Path) -> Option<OnDisk> {
    let mut pictures = HashMap::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if crate::books::is_book(&entry.path(), true) {
            return None;
        }
        if sinephile_reading::pages::is_page(&name) {
            gather(&mut pictures, &entry.path());
        }
    }
    let (pages, book) = pictures.remove(dir)?;
    (pages >= crate::books::FEWEST_PAGES).then_some(book)
}

/// The folders between `root` and the file, outermost first: what identification reads.
pub fn folders_between(root: &Path, file: &Path) -> Vec<String> {
    file.parent()
        .and_then(|p| p.strip_prefix(root).ok())
        .map(|rel| {
            rel.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn path_text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Record a file found on disk: unchanged, changed, a moved file found again, or new.
/// Returns the row and whether it needs identifying.
pub async fn record(
    db: &Db,
    folder_id: i64,
    f: &OnDisk,
) -> Result<(Upserted, Option<LocalFile>), DbError> {
    let repo = LibraryRepository::new(db);
    let path = path_text(&f.path);
    if repo.file_by_path(&path).await?.is_none() {
        // A moved or renamed file keeps its size and time: the same file, found again.
        let missing = repo.missing_with_size(f.size).await?;
        let same: Vec<&LocalFile> = missing
            .iter()
            .filter(|m| m.modified_at.is_some() && m.modified_at == f.modified)
            .collect();
        if let [one] = same.as_slice() {
            repo.move_file(one.id, &path, folder_id).await?;
            let moved = repo.file(one.id).await?;
            return Ok((Upserted::Unchanged(one.id), moved));
        }
    }
    let up = repo
        .upsert_file(&NewLocalFile {
            folder_id,
            path: &path,
            size_bytes: f.size,
            modified_at: f.modified.as_deref(),
        })
        .await?;
    Ok((up, None))
}

/// File one the app made itself, a download or a recording: its folder is a library folder, and the file is recorded
/// like any other. When it is known which title it is, that is its match, confirmed; otherwise it is identified by its
/// name, as a scan would.
pub async fn keep_file(
    db: &Db,
    dir: &Path,
    file: &Path,
    title: Option<i64>,
    probe: Prober,
) -> Result<(), DbError> {
    let library = LibraryRepository::new(db);
    let folder_id = library.add_folder(&path_text(dir)).await?;
    let Some(found) = on_disk(file) else {
        return Ok(());
    };
    let (up, _) = record(db, folder_id, &found).await?;
    if let Some(media_item_id) = title {
        let known = FileMatch {
            media_item_id,
            confidence: 1.0,
            method: MatchMethod::Metadata,
            covers: 1,
            confirmed: true,
        };
        library.set_match(up.id(), &known).await?;
    } else if let Some(f) = library.file(up.id()).await? {
        identify_file(db, dir, &f, probe, &Cache::default()).await?;
    }
    Ok(())
}

/// What to store for an identification: a match with its confidence (the best guess even
/// when unsure, so the queue can show it), and the candidates when it must be asked.
pub async fn store(
    db: &Db,
    file_id: i64,
    id: &Identification,
    probed: bool,
) -> Result<bool, DbError> {
    let repo = LibraryRepository::new(db);
    let Some(best) = id.best() else {
        repo.set_candidates(file_id, &[]).await?;
        return Ok(false);
    };
    let accepted = id.confidence >= ACCEPT_AT;
    let (item, covers) = match id.episode {
        Some(e) => (e.episode_id, e.covers),
        None => (best.media_item_id, 1),
    };
    repo.set_match(
        file_id,
        &FileMatch {
            media_item_id: item,
            confidence: id.confidence,
            method: if probed {
                MatchMethod::Metadata
            } else {
                MatchMethod::Filename
            },
            covers,
            confirmed: false,
        },
    )
    .await?;
    let offered: Vec<(i64, f64)> = if accepted {
        Vec::new()
    } else {
        id.candidates
            .iter()
            .take(5)
            .map(|c| (c.media_item_id, c.score))
            .collect()
    };
    repo.set_candidates(file_id, &offered).await?;
    Ok(accepted)
}

/// Identify one stored file: by name and folders first, and with FFprobe's duration only
/// if that was not enough. Returns (accepted, probed).
pub async fn identify_file(
    db: &Db,
    root: &Path,
    file: &LocalFile,
    probe: Prober,
    cache: &Cache,
) -> Result<(bool, bool), DbError> {
    let path = PathBuf::from(&file.path);
    let mut evidence = evidence_of(root, file);
    let mut id = identify_with(db, &evidence, Some(cache)).await?;
    let mut probed = false;
    if id.confidence < ACCEPT_AT && !file.probed && id.best().is_some() {
        // On the blocking pool: FFprobe is a process, and waiting on it here would hold up
        // every identification running alongside.
        let target = path.clone();
        let found = tokio::task::spawn_blocking(move || probe(&target))
            .await
            .ok()
            .flatten();
        if let Some(p) = found {
            LibraryRepository::new(db).set_probe(file.id, &p).await?;
            probed = true;
            if let Some(secs) = p.duration_seconds {
                evidence.duration_minutes = Some(secs as f64 / 60.0);
                id = identify_with(db, &evidence, Some(cache)).await?;
            }
        }
    }
    let accepted = store(db, file.id, &id, probed).await?;
    Ok((accepted, probed))
}

/// What a stored file says of itself, without opening it.
fn evidence_of(root: &Path, file: &LocalFile) -> Evidence {
    let path = PathBuf::from(&file.path);
    Evidence {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        folders: folders_between(root, &path),
        duration_minutes: file.duration_seconds.map(|s| s as f64 / 60.0),
        ids: crate::nfo::find(root, &path),
    }
}

/// Give a show's files their episodes, once the catalogue lists them (Phase 24): the show stays the one accepted or
/// chosen, and only its episode is added. Returns how many were given one.
async fn place_episodes(db: &Db, folder_id: i64, root: &Path) -> Result<usize, DbError> {
    let repo = LibraryRepository::new(db);
    let cache = Cache::default();
    let mut placed = 0;
    for (file, series) in repo.waiting_for_episodes(folder_id).await? {
        let id = identify_with(db, &evidence_of(root, &file), Some(&cache)).await?;
        let (Some(best), Some(episode)) = (id.best(), id.episode) else {
            continue;
        };
        if best.media_item_id != series {
            continue;
        }
        let Some(known) = repo.match_of(file.id).await? else {
            continue;
        };
        let known = FileMatch {
            media_item_id: episode.episode_id,
            covers: episode.covers,
            ..known
        };
        repo.set_match(file.id, &known).await?;
        placed += 1;
    }
    Ok(placed)
}

/// Scan one library folder. `probe` is FFprobe in the app and a stand-in in tests.
pub async fn scan(
    db: &Db,
    folder_id: i64,
    root: &Path,
    probe: Prober,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<ScanReport, DbError> {
    let started = Instant::now();
    let repo = LibraryRepository::new(db);
    // A drive not connected (or a folder gone): its films are not gone, only out of reach. Scanning it would find
    // nothing and mark every file missing (D74).
    if !root.is_dir() {
        return Ok(ScanReport {
            unreachable: true,
            ..Default::default()
        });
    }
    let reading = crate::books::reading_folders(db)
        .await?
        .contains(&folder_id);
    let Walked {
        videos,
        extras,
        books,
    } = walk_all(root, reading, progress);
    let mut report = ScanReport {
        files: videos.len() + books.len(),
        books: books.len(),
        ..Default::default()
    };

    // What vanished: missing until the end, in case it turns up elsewhere.
    let here: HashSet<String> = videos
        .iter()
        .chain(&books)
        .map(|f| path_text(&f.path))
        .collect();
    for known in repo.files_in_folder(folder_id).await? {
        if known.missing_since.is_none() && !here.contains(&known.path) {
            repo.mark_missing(known.id).await?;
        }
    }

    let mut to_identify: Vec<i64> = Vec::new();
    let mut to_shelve: Vec<i64> = Vec::new();
    for f in &books {
        let (up, moved) = record(db, folder_id, f).await?;
        match (up, moved) {
            (_, Some(_)) => report.moved += 1,
            (Upserted::New(id), _) => {
                report.new += 1;
                to_shelve.push(id);
            }
            (Upserted::Changed(id), _) => {
                report.changed += 1;
                to_shelve.push(id);
            }
            (Upserted::Unchanged(id), _) => {
                report.unchanged += 1;
                if repo.match_of(id).await?.is_none() {
                    to_shelve.push(id);
                }
            }
        }
    }
    for f in &videos {
        let (up, moved) = record(db, folder_id, f).await?;
        match (up, moved) {
            (_, Some(_)) => report.moved += 1,
            (Upserted::New(id), _) => {
                report.new += 1;
                to_identify.push(id);
            }
            (Upserted::Changed(id), _) => {
                report.changed += 1;
                to_identify.push(id);
            }
            (Upserted::Unchanged(id), _) => {
                report.unchanged += 1;
                // Never identified (or forgotten), or still waiting in the review queue: try
                // again, after a catalogue update or a better reading of names (Phase 16:
                // the author's "Ep. 01" episodes, guessed as films, stayed guessed).
                match repo.match_of(id).await? {
                    None => to_identify.push(id),
                    Some(m) if !m.confirmed && m.confidence < ACCEPT_AT => to_identify.push(id),
                    Some(_) => {}
                }
            }
        }
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let quiet = sinephile_persistence::time::iso_of(now - QUIET_DAYS * 86_400);
    report.removed = repo.purge_missing(folder_id, &quiet).await?;

    let cache = Cache::default();
    report.shelved = shelve_all(db, root, &to_shelve, &cache, progress).await?;

    let total = to_identify.len();
    let done = AtomicUsize::new(0);
    let results: Vec<Result<(bool, bool), DbError>> = stream::iter(to_identify)
        .map(|id| {
            let (done, cache) = (&done, &cache);
            async move {
                let file = LibraryRepository::new(db).file(id).await?;
                let r = match file {
                    Some(f) => identify_file(db, root, &f, probe, cache).await,
                    None => Ok((false, false)),
                };
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                if n % 50 == 0 || n == total {
                    progress(Progress::Identifying { done: n, total });
                }
                r
            }
        })
        .buffer_unordered(PARALLEL)
        .collect()
        .await;
    for r in results {
        let (accepted, probed) = r?;
        if accepted {
            report.accepted += 1;
        } else {
            report.asked += 1;
        }
        report.probed += usize::from(probed);
    }

    report.placed = place_episodes(db, folder_id, root).await?;
    report.extras = keep_extras(db, folder_id, root, &extras).await?;
    repo.mark_folder_scanned(folder_id).await?;
    report.elapsed_ms = started.elapsed().as_millis();
    Ok(report)
}

/// Put books on their shelves, several at once: each is opened for what it says of itself.
async fn shelve_all(
    db: &Db,
    root: &Path,
    books: &[i64],
    cache: &Cache,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<usize, DbError> {
    if books.is_empty() {
        return Ok(0);
    }
    let shelver = cache.shelver(db).await?;
    let done = AtomicUsize::new(0);
    let results: Vec<Result<bool, DbError>> = stream::iter(books.iter().copied())
        .map(|id| {
            let done = &done;
            async move {
                let shelved = match LibraryRepository::new(db).file(id).await? {
                    Some(f) => shelver.shelve(db, root, &f).await?.is_some(),
                    None => false,
                };
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_multiple_of(50) || n == books.len() {
                    progress(Progress::Identifying {
                        done: n,
                        total: books.len(),
                    });
                }
                Ok(shelved)
            }
        })
        .buffer_unordered(PARALLEL)
        .collect()
        .await;
    let mut shelved = 0;
    for r in results {
        shelved += usize::from(r?);
    }
    // One placed anew may have left a work with nothing in it.
    sinephile_persistence::repositories::WorkRepository::new(db)
        .tidy()
        .await?;
    Ok(shelved)
}

/// Give each extra to its title (Appendix F, I15) and keep them, replacing this folder's: the titles are the folder's
/// identified files (accepted or confirmed), an episode counting as its series. Returns how many were given.
async fn keep_extras(
    db: &Db,
    folder_id: i64,
    root: &Path,
    extras: &[std::path::PathBuf],
) -> Result<usize, DbError> {
    let repo = LibraryRepository::new(db);
    let mut files: Vec<(std::path::PathBuf, i64)> = Vec::new();
    if !extras.is_empty() {
        for f in repo.files_in_folder(folder_id).await? {
            if let Some(m) = repo.match_of(f.id).await? {
                if m.confirmed || m.confidence >= ACCEPT_AT {
                    files.push((std::path::PathBuf::from(&f.path), m.media_item_id));
                }
            }
        }
        let ids: Vec<i64> = files.iter().map(|(_, id)| *id).collect();
        let series: std::collections::HashMap<i64, i64> =
            sinephile_persistence::repositories::EpisodeRepository::new(db)
                .series_of_many(&ids)
                .await?
                .into_iter()
                .collect();
        for (_, id) in &mut files {
            if let Some(s) = series.get(id) {
                *id = *s;
            }
        }
    }
    let map = crate::extras::owners(root, &files);
    let kept: Vec<(String, i64, String)> = extras
        .iter()
        .filter_map(|e| {
            crate::extras::owner_of(root, e, &map)
                .map(|title| (path_text(e), title, crate::extras::label_of(e)))
        })
        .collect();
    repo.replace_extras(folder_id, &kept).await?;
    Ok(kept.len())
}
