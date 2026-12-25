//! The thumbnail index (docs/specs/shell-extension.md): what the Explorer extension knows about library files, kept
//! by the app in a small file so that nothing inside Explorer opens the app's database. One line per file:
//! `name<TAB>size<TAB>poster path or empty<TAB>watched 0|1`.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// One library file, as a thumbnail needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The file's name, without its folder.
    pub name: String,
    pub size: u64,
    pub poster: Option<PathBuf>,
    pub watched: bool,
}

/// Writes `entries` to `path` atomically (a temporary file renamed over it), so the extension never reads half.
pub fn write(path: &Path, entries: &[Entry]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tsv.tmp");
    {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        for e in entries {
            if e.name.contains(['\t', '\n']) {
                continue;
            }
            let poster = e
                .poster
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .filter(|p| !p.contains(['\t', '\n']))
                .unwrap_or_default();
            writeln!(
                f,
                "{}\t{}\t{}\t{}",
                e.name,
                e.size,
                poster,
                u8::from(e.watched)
            )?;
        }
        f.flush()?;
    }
    std::fs::rename(&tmp, path)
}

/// The key a file is found by: its name without case, and its size.
pub fn key(name: &str, size: u64) -> (String, u64) {
    (name.to_lowercase(), size)
}

/// Reads the index at `path`; a missing or unreadable file is an empty index (nothing is a library file).
pub fn read(path: &Path) -> HashMap<(String, u64), Entry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    text.lines()
        .filter_map(|line| {
            let mut cols = line.split('\t');
            let (name, size, poster, watched) =
                (cols.next()?, cols.next()?, cols.next()?, cols.next()?);
            let size: u64 = size.parse().ok()?;
            let entry = Entry {
                name: name.to_string(),
                size,
                poster: (!poster.is_empty()).then(|| PathBuf::from(poster)),
                watched: watched == "1",
            };
            Some((key(name, size), entry))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_and_read_back() {
        let dir = std::env::temp_dir().join(format!("sinephile-index-{}", std::process::id()));
        let path = dir.join("shell").join("thumbnails.tsv");
        let entries = vec![
            Entry {
                name: "Ordet (1955).mkv".into(),
                size: 1_234_567,
                poster: Some(r"D:\Films\Ordet (1955)\poster.jpg".into()),
                watched: true,
            },
            Entry {
                name: "Tabu.mp4".into(),
                size: 99,
                poster: None,
                watched: false,
            },
            Entry {
                name: "bad\tname.mkv".into(),
                size: 1,
                poster: None,
                watched: false,
            },
        ];
        write(&path, &entries).unwrap();
        let read = read(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(read.len(), 2, "a name with a tab is left out");
        assert_eq!(
            read.get(&key("ORDET (1955).MKV", 1_234_567)),
            Some(&entries[0])
        );
        assert_eq!(read.get(&key("Tabu.mp4", 99)), Some(&entries[1]));
        assert_eq!(
            read.get(&key("Tabu.mp4", 100)),
            None,
            "the size is part of the key"
        );
        assert!(super::read(Path::new("Z:/nowhere/thumbnails.tsv")).is_empty());
    }
}
