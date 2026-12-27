//! A chapter from one of the person's own sources (Phase 26): asked for, fetched, made one file, and put on the shelf
//! where every other book is, so that all that is true of a book on this PC is true of it.
//!
//! What is fetched to be read is a cache, as what is streamed to be watched is (ADR-0057): the chapters least recently
//! read go first once there are more than [`CAP`] bytes of them, and where somebody was in one is kept.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use futures::StreamExt;
use sinephile_library::books;
use sinephile_persistence::repositories::{Work, WorkRepository, FETCHED};
use sinephile_persistence::{Db, DbError};
use sinephile_reading::pack::Pack;
use sinephile_reading::{archive, Refusal};
use sinephile_sources::parts::{offered, query, Offered};
use sinephile_sources::{registry, Resolver};
use source_protocol::PlayableStream;
use tokio::io::AsyncWriteExt;

use crate::backend::folder_name;

/// Chapters fetched to be read hold no more than this.
pub const CAP: u64 = 4 * 1024 * 1024 * 1024;
/// No page is larger, and no book.
const MOST_OF_A_PAGE: usize = 40 * 1024 * 1024;
const MOST_OF_A_BOOK: u64 = 2 * 1024 * 1024 * 1024;
/// Pages asked for at once: what a browser asks of one host.
const AT_ONCE: usize = 4;
/// A page is asked for this often before the chapter is given up.
const TRIES: u32 = 3;

/// Why a chapter did not come, in words for the reader's page.
#[derive(Debug, thiserror::Error)]
pub enum Trouble {
    #[error("The source did not give it: {0}")]
    Source(String),
    #[error("Page {page} of {of} did not come: {why}")]
    Page { page: usize, of: usize, why: String },
    #[error("It did not come: {0}")]
    File(String),
    #[error("The source answered with a torrent, and a chapter is only read from the web.")]
    Torrent,
    #[error("What came is not something to read. {0}")]
    Refused(#[from] Refusal),
    #[error("It could not be kept on this PC: {0}")]
    Disk(#[from] std::io::Error),
    #[error(transparent)]
    Db(#[from] DbError),
}

/// How far a chapter has come: pages, or bytes where it is one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coming {
    pub done: u64,
    pub of: Option<u64>,
    pub pages: bool,
}

/// What fetches: one client, for the connections it keeps.
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("sin-e-phile/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        // Between two pieces, not for the whole: a book may be large and a line slow.
        .read_timeout(Duration::from_secs(30))
        .build()
        .expect("an HTTP client with no special options always builds")
}

/// What the person's sources said of one work.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Told {
    /// How many of them have anything to read, and were asked.
    pub asked: usize,
    /// Those that did not answer.
    pub silent: Vec<String>,
    pub offered: Vec<Offered>,
}

/// Ask every source that has things to read for the parts of a work.
pub async fn ask(db: &Db, resolver: &Resolver, work: &Work) -> Result<Told, DbError> {
    let q = query(&work.title, work.year, work.anilist, work.form);
    let found = resolver.find_all(&q).await;
    registry::record(db, &found.outcomes).await?;
    let silent = found.outcomes.iter().filter(|o| o.result.is_err());
    Ok(Told {
        asked: found.outcomes.len(),
        silent: silent.map(|o| o.backend.clone()).collect(),
        offered: offered(&work.title, work.form, found.candidates, &resolver.ids()),
    })
}

/// Fetch what a source offered and put it on the shelf as `part`. `dir` is where these are kept, and `scratch` where
/// one that has to be unpacked is while it is looked at.
pub async fn bring(
    db: &Db,
    resolver: &Resolver,
    client: &reqwest::Client,
    (offer, part): (&Offered, i64),
    (dir, scratch): (&Path, &Path),
    coming: &(dyn Fn(Coming) + Send + Sync),
) -> Result<PathBuf, Trouble> {
    let stream = resolver
        .resolve(&offer.candidate)
        .await
        .map_err(|e| Trouble::Source(e.to_string()))?;
    tokio::fs::create_dir_all(dir).await?;
    // By its own number: names are long, and two works have one name.
    let half = dir.join(format!("{part}.part"));
    let came = match &stream {
        PlayableStream::Pages { urls } => pages(client, urls, &half, coming).await,
        PlayableStream::Http { url, .. } => file(client, url, &half, coming).await,
        PlayableStream::Torrent { .. } | PlayableStream::File { .. } => Err(Trouble::Torrent),
    };
    let named = match came {
        Ok(()) => {
            let (half, scratch) = (half.clone(), scratch.to_path_buf());
            tokio::task::spawn_blocking(move || extension(&half, &scratch))
                .await
                .map_err(|e| Trouble::File(e.to_string()))?
        }
        Err(e) => Err(e),
    };
    let extension = match named {
        Ok(extension) => extension,
        Err(e) => {
            let _ = tokio::fs::remove_file(&half).await;
            return Err(e);
        }
    };
    // Windows holds a whole path to 260 characters.
    let name: String = folder_name(&offer.name).chars().take(60).collect();
    let path = dir.join(format!("{} [{part}].{extension}", name.trim()));
    tokio::fs::rename(&half, &path).await?;
    books::keep(db, &path, part).await?;
    books::trim(db, CAP, Some(part)).await?;
    Ok(path)
}

/// Delete what is in `dir` and not on the shelf: what was half fetched when the app closed. One written to since
/// `quiet` ago is still coming. Returns how many went.
pub async fn sweep(db: &Db, dir: &Path, quiet: Duration) -> Result<usize, DbError> {
    let files = WorkRepository::new(db).by_last_read(FETCHED).await?;
    let kept: HashSet<PathBuf> = files.into_iter().map(|(_, f)| f.path.into()).collect();
    let Ok(all) = std::fs::read_dir(dir) else {
        return Ok(0);
    };
    let left = all.flatten().filter(|file| {
        let still = file.metadata().and_then(|m| m.modified()).ok();
        let still = still.and_then(|at| at.elapsed().ok());
        still.is_some_and(|still| still >= quiet) && !kept.contains(&file.path())
    });
    Ok(left
        .filter(|file| std::fs::remove_file(file.path()).is_ok())
        .count())
}

/// What a file that came is called by: what is in it, whatever its address said. One the reader refuses is refused here,
/// with the reader's words, before it is anywhere on the shelf.
fn extension(path: &Path, scratch: &Path) -> Result<&'static str, Trouble> {
    let book = sinephile_reading::open(path, scratch)?;
    let words = matches!(book, sinephile_reading::Book::Words(_));
    Ok(match archive::kind(path)? {
        Some(archive::Kind::Rar) => "cbr",
        Some(archive::Kind::SevenZip) => "cb7",
        Some(archive::Kind::Pdf) => "pdf",
        Some(archive::Kind::Mobi) => "mobi",
        _ if words => "epub",
        _ => "cbz",
    })
}

async fn page(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let mut why = String::new();
    for again in 0..TRIES {
        if again > 0 {
            tokio::time::sleep(Duration::from_millis(400 * u64::from(again))).await;
        }
        match once(client, url).await {
            Ok(page) => return Ok(page),
            // Not there, or not for us: asking again changes nothing.
            Err((said, false)) => return Err(said),
            Err((said, true)) => why = said,
        }
    }
    Err(why)
}

/// One try. With what went wrong, whether another may do better.
async fn once(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, (String, bool)> {
    let failed = |_| ("the connection failed".to_owned(), true);
    let mut response = client.get(url).send().await.map_err(failed)?;
    let status = response.status();
    if !status.is_success() {
        let passing = status.is_server_error() || status.as_u16() == 429;
        return Err((format!("the server answered {}", status.as_u16()), passing));
    }
    let mut out = Vec::new();
    while let Some(piece) = response.chunk().await.map_err(failed)? {
        if out.len() + piece.len() > MOST_OF_A_PAGE {
            return Err(("it is larger than any page".into(), false));
        }
        out.extend_from_slice(&piece);
    }
    Ok(out)
}

/// A chapter given as its pages, made one file.
async fn pages(
    client: &reqwest::Client,
    urls: &[String],
    to: &Path,
    coming: &(dyn Fn(Coming) + Send + Sync),
) -> Result<(), Trouble> {
    let of = urls.len();
    let done = AtomicUsize::new(0);
    let told = |done: usize| {
        coming(Coming {
            done: done as u64,
            of: Some(of as u64),
            pages: true,
        });
    };
    told(0);
    let mut pack = Pack::new(to)?;
    let (done, told) = (&done, &told);
    let mut all = futures::stream::iter(urls.to_vec())
        .map(|url| async move {
            let page = page(client, &url).await;
            told(done.fetch_add(1, Ordering::Relaxed) + 1);
            page
        })
        .buffered(AT_ONCE);
    let (mut at, mut size) = (0, 0u64);
    while let Some(page) = all.next().await {
        at += 1;
        let wrong = |why: String| Trouble::Page { page: at, of, why };
        let page = page.map_err(wrong)?;
        size += page.len() as u64;
        if size > MOST_OF_A_BOOK {
            return Err(Refusal::TooLarge.into());
        }
        if !pack.add(&page)? {
            return Err(wrong("what came is not a picture".into()));
        }
    }
    pack.finish()?;
    Ok(())
}

/// A chapter, a volume or a book given as one file.
async fn file(
    client: &reqwest::Client,
    url: &str,
    to: &Path,
    coming: &(dyn Fn(Coming) + Send + Sync),
) -> Result<(), Trouble> {
    let failed = |_| Trouble::File("the connection failed".into());
    let mut response = client.get(url).send().await.map_err(failed)?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        return Err(Trouble::File(format!("the server answered {status}")));
    }
    let of = response.content_length();
    let mut out = tokio::io::BufWriter::new(tokio::fs::File::create(to).await?);
    let (mut done, mut told) = (0u64, 0u64);
    while let Some(piece) = response.chunk().await.map_err(failed)? {
        done += piece.len() as u64;
        if done > MOST_OF_A_BOOK {
            return Err(Refusal::TooLarge.into());
        }
        out.write_all(&piece).await?;
        // Not for every piece: a few times a second is as often as anybody looks.
        if told == 0 || done - told > 256 * 1024 {
            told = done;
            coming(Coming {
                done,
                of,
                pages: false,
            });
        }
    }
    out.flush().await?;
    if of.is_some_and(|of| done < of) {
        return Err(Trouble::File("the connection closed before the end".into()));
    }
    Ok(())
}
