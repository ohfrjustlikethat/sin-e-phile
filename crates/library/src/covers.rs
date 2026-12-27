//! Covers of the books on this PC (Phase 26): each its first page, made small once and kept.

use std::path::{Path, PathBuf};

use sinephile_persistence::repositories::PartFile;

pub struct Covers {
    dir: PathBuf,
    scratch: PathBuf,
}

impl Covers {
    /// In `dir`, a folder that holds nothing else.
    pub fn new(dir: PathBuf) -> Self {
        Self {
            scratch: dir.join("unpacking"),
            dir,
        }
    }

    /// Named by the file and its size: one put in the place of another has another cover.
    fn at(&self, file: &PartFile) -> PathBuf {
        self.dir.join(format!("{}-{}.jpg", file.id, file.size))
    }

    /// The cover as it is kept, if it was made. `Some(None)` for a book found to have none.
    pub fn kept(&self, file: &PartFile) -> Option<Option<Vec<u8>>> {
        let bytes = std::fs::read(self.at(file)).ok()?;
        Some(Some(bytes).filter(|b| !b.is_empty()))
    }

    /// A book's cover, made if it was not. Opening one can take a while: not for a thread that must answer.
    pub fn of(&self, file: &PartFile) -> Option<Vec<u8>> {
        if let Some(kept) = self.kept(file) {
            return kept;
        }
        let opened = sinephile_reading::open(Path::new(&file.path), &self.scratch);
        // One that is not there now may be there later: nothing is kept of it.
        if matches!(
            opened,
            Err(sinephile_reading::Refusal::Gone | sinephile_reading::Refusal::Unreadable)
        ) {
            return None;
        }
        let made = opened
            .ok()
            .and_then(|book| sinephile_reading::cover::cover(&book));
        // Kept empty when there is none, so that a locked book is not opened every time its shelf is shown.
        let part = self.at(file).with_extension("part");
        let _ = std::fs::create_dir_all(&self.dir)
            .and_then(|()| std::fs::write(&part, made.as_deref().unwrap_or_default()))
            .and_then(|()| std::fs::rename(&part, self.at(file)));
        made
    }

    /// Forget the covers of files that are not in the library any more. Returns how many.
    pub fn sweep(&self, files: &[PartFile]) -> usize {
        let wanted: std::collections::HashSet<PathBuf> = files.iter().map(|f| self.at(f)).collect();
        let mut gone = 0;
        for old in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let path = old.path();
            if path.is_file() && !wanted.contains(&path) && std::fs::remove_file(path).is_ok() {
                gone += 1;
            }
        }
        gone
    }
}
