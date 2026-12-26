//! Prints kept on disk, so that a new episode is compared with its season without reading the season again.
//!
//! An episode's first ten minutes and last eight come to about 160 KB. They are a cache: any of it can go, and the
//! least recently used does once the folder is over its budget.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sinephile_segments::look::Look;
use sinephile_segments::sound::Moment;
use sinephile_segments::Prints;

/// The most the prints may hold together: some six hundred episodes'.
pub const BUDGET_BYTES: u64 = 100 * 1024 * 1024;

/// The format, and its version: prints made another way are not comparable, so they are not read.
const MAGIC: &[u8; 8] = b"SPRINTS1";
const MOMENT: usize = 9;
const LOOK: usize = 17;

/// Which part of an episode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Head,
    Tail,
    /// All of its sound, for the recap in the next one.
    Whole,
}

pub struct Shelf {
    dir: PathBuf,
}

impl Shelf {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn path(&self, item: i64, source: &str, part: Kept) -> PathBuf {
        let mut hash = DefaultHasher::new();
        source.hash(&mut hash);
        self.dir
            .join(format!("{item}-{part:?}-{:016x}.prints", hash.finish()))
    }

    /// This copy's prints, if they are here.
    pub fn get(&self, item: i64, source: &str, part: Kept) -> Option<Prints> {
        read(&self.path(item, source, part))
    }

    /// The prints of any copy of an episode, the last one made: what a stream of the next episode is compared with.
    pub fn any(&self, item: i64, part: Kept) -> Option<Prints> {
        let begins = format!("{item}-{part:?}-");
        let newest = std::fs::read_dir(&self.dir)
            .ok()?
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().starts_with(&begins))
            .max_by_key(|f| modified(&f.path()))?;
        read(&newest.path())
    }

    /// Keep a copy's prints. Not being able to is no failure: they are made again.
    pub fn put(&self, item: i64, source: &str, part: Kept, prints: &Prints) {
        let path = self.path(item, source, part);
        let written = std::fs::create_dir_all(&self.dir).and_then(|()| {
            let whole = path.with_extension("part");
            std::fs::write(&whole, bytes(prints))?;
            std::fs::rename(&whole, &path)
        });
        if let Err(error) = written {
            tracing::debug!(%error, "prints not kept");
        }
    }

    /// Bring the folder within `budget` bytes, the least recently used going first. Says how much it freed.
    pub fn trim(&self, budget: u64) -> u64 {
        let Ok(files) = std::fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut all: Vec<(SystemTime, u64, PathBuf)> = files
            .flatten()
            .map(|f| {
                (
                    modified(&f.path()),
                    f.metadata().map_or(0, |m| m.len()),
                    f.path(),
                )
            })
            .collect();
        all.sort();
        let mut total: u64 = all.iter().map(|(_, size, _)| size).sum();
        let mut freed = 0;
        for (_, size, path) in all {
            if total <= budget {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total -= size;
                freed += size;
            }
        }
        freed
    }
}

fn modified(path: &Path) -> SystemTime {
    path.metadata()
        .and_then(|m| m.modified())
        .unwrap_or(UNIX_EPOCH)
}

fn bytes(p: &Prints) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + p.sound.len() * MOMENT + p.looks.len() * LOOK);
    out.extend_from_slice(MAGIC);
    out.extend((p.sound.len() as u32).to_le_bytes());
    out.extend((p.looks.len() as u32).to_le_bytes());
    for m in &p.sound {
        out.extend(m.bits.to_le_bytes());
        out.extend(m.sure.to_le_bytes());
        out.push(u8::from(m.heard));
    }
    for l in &p.looks {
        out.extend(l.bits.to_le_bytes());
        out.extend(l.told.to_le_bytes());
        out.push(l.plain);
    }
    out
}

/// Prints from disk, which now count as used. Anything that is not exactly what was written is nothing.
fn read(path: &Path) -> Option<Prints> {
    let all = std::fs::read(path).ok()?;
    let (head, rest) = all.split_at_checked(16)?;
    if &head[..8] != MAGIC {
        return None;
    }
    let count =
        |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().expect("four bytes")) as usize;
    let (sound, looks) = rest.split_at_checked(count(8).checked_mul(MOMENT)?)?;
    if looks.len() != count(12).checked_mul(LOOK)? {
        return None;
    }
    if let Ok(f) = std::fs::File::options().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
    let u32_at =
        |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().expect("four bytes"));
    let u64_at =
        |b: &[u8], at: usize| u64::from_le_bytes(b[at..at + 8].try_into().expect("eight bytes"));
    let moment = |b: &[u8; MOMENT]| Moment {
        bits: u32_at(b, 0),
        sure: u32_at(b, 4),
        heard: b[8] == 1,
    };
    let look = |b: &[u8; LOOK]| Look {
        bits: u64_at(b, 0),
        told: u64_at(b, 8),
        plain: b[16],
    };
    Some(Prints {
        sound: sound.as_chunks().0.iter().map(moment).collect(),
        looks: looks.as_chunks().0.iter().map(look).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prints(n: u32) -> Prints {
        Prints {
            sound: (0..n)
                .map(|i| Moment {
                    bits: i.wrapping_mul(0x9E37_79B9),
                    sure: !i,
                    heard: i % 3 != 0,
                })
                .collect(),
            looks: (0..u64::from(n / 2))
                .map(|i| Look {
                    bits: i << 40 | 7,
                    told: !i,
                    plain: i as u8,
                })
                .collect(),
        }
    }

    #[test]
    fn what_was_kept_comes_back_and_only_for_its_copy() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(dir.path().join("prints"));
        assert_eq!(shelf.get(7, "file:1", Kept::Head), None);
        shelf.put(7, "file:1", Kept::Head, &prints(50));
        assert_eq!(shelf.get(7, "file:1", Kept::Head), Some(prints(50)));
        assert_eq!(shelf.get(7, "file:1", Kept::Tail), None);
        assert_eq!(
            shelf.get(7, "file:2", Kept::Head),
            None,
            "another copy is timed apart"
        );
        assert_eq!(
            shelf.any(7, Kept::Head),
            Some(prints(50)),
            "but is as good to compare with"
        );
        assert_eq!(shelf.any(71, Kept::Head), None);
    }

    #[test]
    fn a_damaged_file_is_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(dir.path());
        shelf.put(7, "file:1", Kept::Head, &prints(50));
        let path = shelf.path(7, "file:1", Kept::Head);
        let whole = std::fs::read(&path).unwrap();
        for bad in [
            &whole[..whole.len() - 1],
            &whole[..12],
            b"",
            b"SPRINTS1\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF",
        ] {
            std::fs::write(&path, bad).unwrap();
            assert_eq!(shelf.get(7, "file:1", Kept::Head), None);
        }
        let mut other = whole.clone();
        other[7] = b'9';
        std::fs::write(&path, other).unwrap();
        assert_eq!(shelf.get(7, "file:1", Kept::Head), None, "made another way");
    }

    #[test]
    fn the_least_recently_used_go_first() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(dir.path());
        let day = std::time::Duration::from_secs(86_400);
        for (item, days) in [(1, 3), (2, 2), (3, 1)] {
            shelf.put(item, "s", Kept::Head, &prints(100));
            let f = std::fs::File::options()
                .write(true)
                .open(shelf.path(item, "s", Kept::Head))
                .unwrap();
            f.set_modified(SystemTime::now() - day * days).unwrap();
        }
        assert!(shelf.get(1, "s", Kept::Head).is_some(), "used just now");
        let one = std::fs::metadata(shelf.path(1, "s", Kept::Head))
            .unwrap()
            .len();
        assert_eq!(shelf.trim(one * 2), one);
        assert_eq!(shelf.get(2, "s", Kept::Head), None);
        assert!(shelf.get(1, "s", Kept::Head).is_some() && shelf.get(3, "s", Kept::Head).is_some());
    }
}
