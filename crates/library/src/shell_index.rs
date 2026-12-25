//! The Explorer extension's thumbnail index (docs/specs/shell-extension.md), built from the library: every file in a
//! library folder, its picture beside it (`poster.jpg`, `folder.jpg`, ...), and whether any profile has watched its
//! title to the end.

use std::collections::HashSet;
use std::path::Path;

use sinephile_artwork::local::beside;
use sinephile_artwork::Art;
use sinephile_persistence::repositories::library::LibraryRepository;
use sinephile_persistence::repositories::profiles::ProfileRepository;
use sinephile_persistence::{Db, DbError};
use sinephile_shell::index::Entry;

/// The index's entries, one per library file still on disk.
pub async fn entries(db: &Db) -> Result<Vec<Entry>, DbError> {
    let lib = LibraryRepository::new(db);
    let watched: HashSet<i64> = ProfileRepository::new(db)
        .completed_titles()
        .await?
        .into_iter()
        .collect();
    let mut out = Vec::new();
    for folder in lib.folders().await? {
        for file in lib.files_in_folder(folder.id).await? {
            let path = Path::new(&file.path);
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if !path.is_file() {
                continue;
            }
            let title = lib.match_of(file.id).await?.map(|m| m.media_item_id);
            out.push(Entry {
                name,
                size: file.size_bytes.max(0) as u64,
                poster: beside(path, Art::Poster),
                watched: title.is_some_and(|t| watched.contains(&t)),
            });
        }
    }
    Ok(out)
}
