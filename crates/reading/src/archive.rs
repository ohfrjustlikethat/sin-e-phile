//! What a book's files are kept in: a folder, or an archive of one of three kinds, known by its first bytes and not by
//! its name (a `.cbr` is often a zip).
//!
//! A zip is read where it stands, as any file in it can be read alone. RAR and 7z pack files together, so that the tenth
//! can need the nine before it. Those are unpacked once, in order, into a folder of their own, and the first pages are
//! read while the rest are still coming. The folder goes when the book is closed.

use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use zip::ZipArchive;

use crate::error::{PageError, Refusal};
use crate::pages;

/// A single file of a book is never larger; one that says it is, is a mistake or an attack.
pub const MOST_FILE: u64 = 256 << 20;
/// Nor is a whole book, unpacked.
pub const MOST_BOOK: u64 = 8 << 30;
/// Nor does it have more files.
pub const MOST_FILES: usize = 50_000;
/// How long a page still being unpacked is waited for.
const PATIENCE: Duration = Duration::from_secs(60);

/// A file inside, by the name the archive gives it, with `/` between folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Zip,
    Rar,
    SevenZip,
    Pdf,
    /// MOBI and AZW3: both are Palm databases.
    Mobi,
}

/// What a file is, by its first bytes.
pub fn kind(path: &Path) -> Result<Option<Kind>, Refusal> {
    let mut head = Vec::with_capacity(1100);
    File::open(path)?.take(1100).read_to_end(&mut head)?;
    let h = head.as_slice();
    Ok(
        if h.starts_with(b"PK\x03\x04") || h.starts_with(b"PK\x05\x06") {
            Some(Kind::Zip)
        } else if h.starts_with(b"Rar!\x1a\x07") {
            Some(Kind::Rar)
        } else if h.starts_with(b"7z\xbc\xaf\x27\x1c") {
            Some(Kind::SevenZip)
        } else if h.windows(5).any(|w| w == b"%PDF-") {
            // The standard lets a PDF begin within its first 1,024 bytes.
            Some(Kind::Pdf)
        } else if h.len() > 68 && (&h[60..68] == b"BOOKMOBI" || &h[60..68] == b"TEXtREAd") {
            Some(Kind::Mobi)
        } else {
            None
        },
    )
}

pub struct Files {
    entries: Vec<Entry>,
    from: From,
}

enum From {
    Folder(Vec<PathBuf>),
    Zip {
        archive: Mutex<ZipArchive<BufReader<File>>>,
        /// Where in the archive each entry is: the archive counts its folders too.
        at: Vec<usize>,
    },
    Unpacked(Unpacked),
}

impl Files {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Everything under a folder, a few folders deep.
    pub fn folder(root: &Path) -> Result<Self, Refusal> {
        let mut found: Vec<(Entry, PathBuf)> = Vec::new();
        let mut open = vec![(root.to_path_buf(), String::new(), 0)];
        while let Some((dir, prefix, deep)) = open.pop() {
            for entry in fs::read_dir(&dir)?.flatten() {
                let Ok(meta) = entry.metadata() else { continue };
                let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
                if meta.is_dir() && deep < 4 {
                    open.push((entry.path(), format!("{name}/"), deep + 1));
                } else if meta.is_file() {
                    found.push((
                        Entry {
                            name,
                            size: meta.len(),
                        },
                        entry.path(),
                    ));
                }
                if found.len() > MOST_FILES {
                    return Err(Refusal::TooLarge);
                }
            }
        }
        let (entries, paths) = found.into_iter().unzip();
        Ok(Self {
            entries,
            from: From::Folder(paths),
        })
    }

    /// An archive. `scratch` is where one that has to be unpacked is, in a folder of its own.
    pub fn archive(path: &Path, kind: Kind, scratch: &Path) -> Result<Self, Refusal> {
        match kind {
            Kind::Zip => zipped(path, scratch),
            Kind::Rar => rar(path, scratch),
            Kind::SevenZip => seven_zip(path, scratch),
            Kind::Pdf | Kind::Mobi => Err(Refusal::NotABook),
        }
    }

    /// One file, whole. One that is still being unpacked is waited for.
    pub fn read(&self, index: usize) -> Result<Vec<u8>, PageError> {
        self.read_up_to(index, MOST_FILE)
            .and_then(|bytes| match bytes.len() as u64 > MOST_FILE {
                true => Err(PageError::TooLarge),
                false => Ok(bytes),
            })
    }

    /// Its first bytes, which say what a picture is and how large. `None` while it is still being unpacked.
    pub fn head(&self, index: usize, most: u64) -> Option<Result<Vec<u8>, PageError>> {
        match &self.from {
            From::Unpacked(u) if !u.here(index) => None,
            _ => Some(self.read_up_to(index, most.saturating_sub(1))),
        }
    }

    /// Up to one byte more than `most`, so that whoever asked can tell a file that is too large from one that just fits.
    fn read_up_to(&self, index: usize, most: u64) -> Result<Vec<u8>, PageError> {
        let some = |r: &mut dyn Read| {
            let mut out = Vec::new();
            r.take(most + 1).read_to_end(&mut out).map(|_| out)
        };
        match &self.from {
            From::Folder(paths) => {
                let path = paths.get(index).ok_or(PageError::None)?;
                File::open(path)
                    .and_then(|mut f| some(&mut f))
                    .map_err(|_| PageError::Damaged)
            }
            From::Zip { archive, at } => {
                let at = *at.get(index).ok_or(PageError::None)?;
                let mut archive = archive.lock().unwrap_or_else(|e| e.into_inner());
                let mut file = archive.by_index(at).map_err(|e| match e {
                    zip::result::ZipError::UnsupportedArchive(_) => PageError::Unsupported,
                    _ => PageError::Damaged,
                })?;
                some(&mut file).map_err(|_| PageError::Damaged)
            }
            From::Unpacked(u) => {
                let path = u.wait(index)?;
                File::open(path)
                    .and_then(|mut f| some(&mut f))
                    .map_err(|_| PageError::Damaged)
            }
        }
    }

    /// How many of its files are here, of all: for an archive that is unpacked as it is read.
    pub fn here(&self) -> usize {
        match &self.from {
            From::Unpacked(u) => u
                .shared
                .done
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .flatten()
                .count(),
            _ => self.entries.len(),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------- zip

fn zipped(path: &Path, scratch: &Path) -> Result<Files, Refusal> {
    let archive = match ZipArchive::new(BufReader::new(File::open(path)?)) {
        Ok(archive) => archive,
        // The list of what is in a zip is at its end, so one that was cut short has none. What came is read in order.
        Err(_) => return salvaged(path, scratch),
    };
    let mut archive = archive;
    let (mut entries, mut at, mut locked) = (Vec::new(), Vec::new(), 0);
    for i in 0..archive.len().min(MOST_FILES) {
        let Ok(file) = archive.by_index_raw(i) else {
            continue;
        };
        if file.is_dir() {
            continue;
        }
        let name = match file.name() {
            Ok(name) => name.into_owned(),
            Err(_) => String::from_utf8_lossy(file.name_raw()).into_owned(),
        };
        locked += usize::from(file.encrypted() && pages::is_page(&name));
        entries.push(Entry {
            name: name.replace('\\', "/"),
            size: file.size(),
        });
        at.push(i);
    }
    if locked > 0 {
        return Err(Refusal::Locked);
    }
    Ok(Files {
        entries,
        from: From::Zip {
            archive: Mutex::new(archive),
            at,
        },
    })
}

fn salvaged(path: &Path, scratch: &Path) -> Result<Files, Refusal> {
    let mut file = BufReader::new(File::open(path)?);
    let unpacked = Unpacked::new(scratch, 0)?;
    let mut entries = Vec::new();
    let mut room = MOST_BOOK;
    while entries.len() < MOST_FILES {
        let Ok(Some(mut one)) = zip::read::read_zipfile_from_stream(&mut file) else {
            break;
        };
        let name = one.name().map(|n| n.replace('\\', "/")).unwrap_or_default();
        if one.is_dir() || !pages::worth_keeping(&name) {
            continue;
        }
        let mut bytes = Vec::new();
        // The last one is likely cut in the middle. Half a picture is better than none, and says that the file ends here.
        let whole = (&mut one).take(MOST_FILE).read_to_end(&mut bytes).is_ok();
        room = room
            .checked_sub(bytes.len() as u64)
            .ok_or(Refusal::TooLarge)?;
        if !bytes.is_empty() {
            fs::write(unpacked.path(entries.len()), &bytes)?;
            entries.push(Entry {
                name,
                size: bytes.len() as u64,
            });
        }
        if !whole {
            break;
        }
    }
    if entries.is_empty() {
        return Err(Refusal::Damaged);
    }
    *unpacked
        .shared
        .done
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = vec![Some(Ok(())); entries.len()];
    Ok(Files {
        entries,
        from: From::Unpacked(unpacked),
    })
}

// ------------------------------------------------------------------------------------------- unpacked as it is read

/// Files being unpacked by a thread of their own, each named by its place.
struct Unpacked {
    dir: PathBuf,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    done: Mutex<Vec<Option<Result<(), PageError>>>>,
    more: Condvar,
    closed: AtomicBool,
}

impl Shared {
    fn set(&self, index: usize, is: Result<(), PageError>) {
        if let Some(place) = self
            .done
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(index)
        {
            *place = Some(is);
        }
        self.more.notify_all();
    }

    /// Nothing more is coming: what has not come is damaged.
    fn end(&self) {
        for place in self
            .done
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter_mut()
        {
            place.get_or_insert(Err(PageError::Damaged));
        }
        self.more.notify_all();
    }

    fn closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }
}

impl Unpacked {
    fn new(scratch: &Path, count: usize) -> Result<Self, Refusal> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = scratch.join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir)?;
        let shared = Arc::new(Shared::default());
        *shared.done.lock().unwrap_or_else(|e| e.into_inner()) = vec![None; count];
        Ok(Self { dir, shared })
    }

    fn path(&self, index: usize) -> PathBuf {
        self.dir.join(index.to_string())
    }

    fn here(&self, index: usize) -> bool {
        self.shared
            .done
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(index)
            .is_none_or(Option::is_some)
    }

    fn wait(&self, index: usize) -> Result<PathBuf, PageError> {
        let until = Instant::now() + PATIENCE;
        let mut done = self.shared.done.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            match done.get(index) {
                None => return Err(PageError::None),
                Some(Some(is)) => return is.clone().map(|()| self.path(index)),
                Some(None) if self.shared.closed() => return Err(PageError::Closed),
                Some(None) => {}
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(PageError::Damaged);
            }
            done = self
                .shared
                .more
                .wait_timeout(done, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Unpack on a thread of its own. `work` is given what it says each file to; whatever it leaves is damaged, and so
    /// is everything after a panic: these files come from anywhere.
    fn begin(&self, work: impl FnOnce(&Taker) + Send + 'static) -> Result<(), Refusal> {
        let taker = Taker {
            dir: self.dir.clone(),
            shared: Arc::clone(&self.shared),
            left: AtomicU64::new(MOST_BOOK),
        };
        std::thread::Builder::new()
            .name("unpack a book".into())
            .spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&taker)));
                taker.shared.end();
                if taker.shared.closed() {
                    let _ = fs::remove_dir_all(&taker.dir);
                }
            })
            .map(drop)
            .map_err(|_| Refusal::Unreadable)
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Relaxed);
        self.shared.more.notify_all();
        // The thread takes it away itself if it is still writing here.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// What the unpacking thread hands each file to.
struct Taker {
    dir: PathBuf,
    shared: Arc<Shared>,
    left: AtomicU64,
}

impl Taker {
    /// False when there is no reason to go on: the book was closed, or is larger than it may be.
    fn take(&self, index: usize, bytes: Result<&[u8], PageError>) -> bool {
        let is = bytes.and_then(|bytes| {
            let size = bytes.len() as u64;
            let room = self.left.load(Ordering::Relaxed);
            if size > room {
                return Err(PageError::TooLarge);
            }
            self.left.store(room - size, Ordering::Relaxed);
            fs::write(self.dir.join(index.to_string()), bytes).map_err(|_| PageError::Damaged)
        });
        let go_on = is != Err(PageError::TooLarge);
        self.shared.set(index, is);
        go_on && !self.shared.closed()
    }
}

/// Folders left by a run that ended without closing its books.
pub fn sweep(scratch: &Path) {
    let own = format!("{}-", std::process::id());
    for old in fs::read_dir(scratch).into_iter().flatten().flatten() {
        if !old.file_name().to_string_lossy().starts_with(&own) {
            let _ = fs::remove_dir_all(old.path());
        }
    }
}

// ---------------------------------------------------------------------------------------------------------- RAR

fn rar(path: &Path, scratch: &Path) -> Result<Files, Refusal> {
    let options = rars::ArchiveReadOptions::new()
        .with_max_member_output_bytes(MOST_FILE)
        .with_max_total_output_bytes(MOST_BOOK)
        .with_max_rar50_dictionary_bytes(1 << 30)
        .with_max_header_count(2 * MOST_FILES as u64);
    let archive = guarded(|| {
        rars::ArchiveReader::read_path_with_options(path, options).map_err(|e| refused(e.kind()))
    })?;
    if archive.is_volume()
        && (archive.is_first_volume() == Some(false) || archive.has_next_volume() == Some(true))
    {
        return Err(Refusal::InParts);
    }
    let encoding = archive.detect_legacy_name_encoding();
    let (mut entries, mut at, mut locked) = (Vec::new(), Vec::new(), 0);
    for (i, member) in archive.members().enumerate().take(MOST_FILES) {
        if !member.meta.has_payload() {
            continue;
        }
        let name = member
            .decoded_name(encoding)
            .map(|n| String::from_utf8_lossy(&n).replace('\\', "/"))
            .unwrap_or_default();
        if !pages::worth_keeping(&name) {
            continue;
        }
        locked += usize::from(member.meta.is_encrypted && pages::is_page(&name));
        entries.push(Entry {
            name,
            size: member.meta.unpacked_size,
        });
        at.push(i);
    }
    if locked > 0 {
        return Err(Refusal::Locked);
    }
    let unpacked = Unpacked::new(scratch, entries.len())?;
    unpacked.begin(move |taker| {
        // In one go, so that what was packed together is unpacked together; then what failed, one at a time.
        let options = || {
            rars::ArchiveReadOptions::new()
                .with_max_member_output_bytes(MOST_FILE)
                .with_max_total_output_bytes(MOST_BOOK)
                .with_max_rar50_dictionary_bytes(1 << 30)
                .with_threads(2)
        };
        let place = |i: usize| at.iter().position(|a| *a == i);
        let Ok(all) = archive.read_members_iter(&at, options()) else {
            return;
        };
        for one in all {
            let Ok((i, bytes)) = one else { continue };
            if place(i).is_some_and(|index| !taker.take(index, Ok(&bytes))) {
                return;
            }
        }
    })?;
    Ok(Files {
        entries,
        from: From::Unpacked(unpacked),
    })
}

fn refused(kind: rars::ErrorKind) -> Refusal {
    use rars::ErrorKind as K;
    match kind {
        K::PasswordRequired | K::BadPassword => Refusal::Locked,
        K::ResourceLimit => Refusal::TooLarge,
        K::Io => Refusal::Unreadable,
        _ => Refusal::Damaged,
    }
}

// ----------------------------------------------------------------------------------------------------------- 7z

fn seven_zip(path: &Path, scratch: &Path) -> Result<Files, Refusal> {
    use sevenz_rust2::{ArchiveReader, Error, Password};
    /// Memory a 7z may ask for, in kilobytes: its dictionary can be made as large as anyone likes.
    const MOST_MEMORY: usize = 1 << 20;
    let refused = |e: Error| match e {
        Error::PasswordRequired | Error::MaybeBadPassword(_) => Refusal::Locked,
        Error::MaxMemLimited { .. }
        | Error::EntryLimitExceeded { .. }
        | Error::TotalSizeLimitExceeded { .. } => Refusal::TooLarge,
        Error::FileOpen(e, _) => e.into(),
        // Without its keys built in, a locked one is only a method it does not know.
        Error::UnsupportedCompressionMethod(m) if m.contains("AES") => Refusal::Locked,
        _ => Refusal::Damaged,
    };
    let file = File::open(path)?;
    let mut reader = guarded(|| {
        ArchiveReader::new_with_memory_limit(file, Password::empty(), MOST_MEMORY).map_err(refused)
    })?;
    reader.set_thread_count(2);
    let (mut entries, mut at) = (Vec::new(), Vec::new());
    for (i, f) in reader.archive().files.iter().enumerate().take(MOST_FILES) {
        let name = f.name().replace('\\', "/");
        if f.is_directory() || !f.has_stream() || !pages::worth_keeping(&name) {
            continue;
        }
        if reader.archive().is_file_encrypted(i) && pages::is_page(&name) {
            return Err(Refusal::Locked);
        }
        entries.push(Entry {
            name,
            size: f.size(),
        });
        at.push(f.name().to_owned());
    }
    let unpacked = Unpacked::new(scratch, entries.len())?;
    unpacked.begin(move |taker| {
        let _ = reader.for_each_entries(|entry, bytes| {
            let Some(index) = at.iter().position(|name| name == entry.name()) else {
                return Ok(true);
            };
            let mut out = Vec::new();
            let is = match bytes.take(MOST_FILE).read_to_end(&mut out) {
                Ok(_) => taker.take(index, Ok(&out)),
                Err(_) => taker.take(index, Err(PageError::Damaged)),
            };
            Ok(is)
        });
    })?;
    Ok(Files {
        entries,
        from: From::Unpacked(unpacked),
    })
}

/// Run a reader of somebody else's file. One that panics has met a damaged file, not a reason to stop.
fn guarded<T>(f: impl FnOnce() -> Result<T, Refusal>) -> Result<T, Refusal> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(Err(Refusal::Damaged))
}

/// A file's size, for deciding whether to read it whole.
pub(crate) fn whole(path: &Path, most: u64) -> Result<Vec<u8>, Refusal> {
    let mut file = File::open(path)?;
    if file.seek(SeekFrom::End(0))? > most {
        return Err(Refusal::TooLarge);
    }
    file.rewind()?;
    let mut out = Vec::new();
    file.read_to_end(&mut out)?;
    Ok(out)
}
