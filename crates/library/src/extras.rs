//! A release's extras (Appendix F, I15): featurettes, interviews, deleted scenes. The scan leaves them out of the
//! library so none is searched for as a film (Phase 16); here each is given to the title it came with instead: the
//! nearest folder above it that holds one identified title (a film's folder, or a show's, its episodes counting as
//! the show). A folder holding two different titles is no one's, and an extra there is left unclaimed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Each folder from a file's own up to `root`, with the one title it holds; `None` where files of two titles meet.
pub fn owners(root: &Path, files: &[(PathBuf, i64)]) -> HashMap<PathBuf, Option<i64>> {
    let mut map: HashMap<PathBuf, Option<i64>> = HashMap::new();
    for (path, title) in files {
        let mut dir = path.parent();
        while let Some(d) = dir {
            if !d.starts_with(root) {
                break;
            }
            map.entry(d.to_path_buf())
                .and_modify(|held| {
                    if *held != Some(*title) {
                        *held = None;
                    }
                })
                .or_insert(Some(*title));
            if d == root {
                break;
            }
            dir = d.parent();
        }
    }
    map
}

/// The title an extra belongs to: the nearest folder above it holding one title. The library's root never owns an
/// extra by itself (a loose featurette beside a hundred films is no one's).
pub fn owner_of(root: &Path, extra: &Path, map: &HashMap<PathBuf, Option<i64>>) -> Option<i64> {
    let mut dir = extra.parent();
    while let Some(d) = dir {
        if d == root || !d.starts_with(root) {
            return None;
        }
        match map.get(d) {
            Some(Some(title)) => return Some(*title),
            Some(None) => return None,
            None => dir = d.parent(),
        }
    }
    None
}

/// What an extra is called on the title page: its file's name, without the extension, its dots and underscores as
/// spaces ("Making.of_Sunrise.mkv" is "Making of Sunrise").
pub fn label_of(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let spaced: String = stem
        .chars()
        .map(|c| if c == '.' || c == '_' { ' ' } else { c })
        .collect();
    let label = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    if label.is_empty() {
        "Extra".into()
    } else {
        label
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_extra_belongs_to_the_one_title_in_the_folder_above_it() {
        let root = PathBuf::from("/films");
        let files = vec![
            (root.join("Sunrise (1927)/Sunrise.mkv"), 7),
            // A show: its episodes count as the show (the scan passes the series' id).
            (root.join("Twin Peaks/Season 1/S01E01.mkv"), 20),
            (root.join("Twin Peaks/Season 2/S02E01.mkv"), 20),
            // Two films loose in one folder: that folder is no one's.
            (root.join("Loose/A.mkv"), 30),
            (root.join("Loose/B.mkv"), 31),
        ];
        let map = owners(&root, &files);
        let of = |rel: &str| owner_of(&root, &root.join(rel), &map);
        assert_eq!(of("Sunrise (1927)/Extras/Making of.mkv"), Some(7));
        assert_eq!(of("Sunrise (1927)/Sunrise - featurette.mkv"), Some(7));
        assert_eq!(of("Twin Peaks/Featurettes/Cherry Pie.mkv"), Some(20));
        assert_eq!(of("Loose/Extras/Interview.mkv"), None);
        assert_eq!(of("Interview.mkv"), None, "the root never owns an extra");
        assert_eq!(of("Elsewhere/Extras/x.mkv"), None);
    }

    #[test]
    fn an_extra_is_called_by_its_files_name() {
        assert_eq!(
            label_of(Path::new("/f/Making.of_Sunrise.mkv")),
            "Making of Sunrise"
        );
        assert_eq!(
            label_of(Path::new("/f/Deleted Scenes.mp4")),
            "Deleted Scenes"
        );
        assert_eq!(label_of(Path::new("/f/__.mkv")), "Extra");
    }
}
