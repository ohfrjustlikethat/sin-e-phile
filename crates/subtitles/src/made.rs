//! Subtitles made on this PC (SPEC.md section 14's last step, D100): where they are kept, and which one is a film's.
//!
//! `crates/whisper` hears the film and writes the cues; this only keeps them. They are used when nothing better is
//! found: a person's subtitles, of any source, come first.

use std::path::{Path, PathBuf};

use crate::{Found, Origin};

/// The file for `file_key`'s film in `language`, from the data folder: `cache/subtitles/made/<key>.<language>.srt`.
fn relative(file_key: &str, language: &str) -> String {
    let safe = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .take(120)
            .collect()
    };
    format!(
        "cache/subtitles/made/{}.{}.srt",
        safe(file_key),
        safe(language)
    )
}

/// The finished subtitles made for this film, in the first of `languages` there is one for.
pub fn of(data: &Path, file_key: &str, languages: &[String]) -> Option<Found> {
    languages.iter().find_map(|language| {
        let relative_path = relative(file_key, language);
        data.join(&relative_path).is_file().then(|| Found {
            origin: Origin::Made { relative_path },
            language: Some(language.clone()),
            forced: false,
            sdh: false,
        })
    })
}

/// Where the cues go while they are being made: beside the finished file, under a name [`of`] does not know.
pub fn draft(data: &Path, file_key: &str, language: &str) -> PathBuf {
    data.join(relative(file_key, language))
        .with_extension("part.srt")
}

/// Write the draft, whole each time: the player may read it at any moment, so it is replaced, never half there.
pub fn write_draft(
    data: &Path,
    file_key: &str,
    language: &str,
    srt: &str,
) -> std::io::Result<PathBuf> {
    let path = draft(data, file_key, language);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let next = path.with_extension("next");
    std::fs::write(&next, srt)?;
    std::fs::rename(&next, &path)?;
    Ok(path)
}

/// The film is done: the draft becomes its subtitles.
pub fn finish(data: &Path, file_key: &str, language: &str) -> std::io::Result<PathBuf> {
    let path = data.join(relative(file_key, language));
    std::fs::rename(draft(data, file_key, language), &path)?;
    Ok(path)
}

/// Stopped before the end: nothing is kept, so nothing that ends half way is ever shown as the film's subtitles.
pub fn forget_draft(data: &Path, file_key: &str, language: &str) {
    let _ = std::fs::remove_file(draft(data, file_key, language));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_finished_film_has_made_subtitles() {
        let tmp = tempfile::tempdir().unwrap();
        let (data, en) = (tmp.path(), ["fr".to_string(), "en".to_string()]);
        let key = r"D:\Films\Detour (1945).mkv";
        write_draft(data, key, "en", "1\n").unwrap();
        let draft_path = write_draft(data, key, "en", "1\n2\n").unwrap();
        assert_eq!(std::fs::read_to_string(&draft_path).unwrap(), "1\n2\n");
        assert_eq!(of(data, key, &en), None, "a draft is not one");
        let path = finish(data, key, "en").unwrap();
        let found = of(data, key, &en).unwrap();
        assert_eq!(found.language.as_deref(), Some("en"));
        assert!(
            matches!(&found.origin, Origin::Made { relative_path } if data.join(relative_path) == path)
        );
        assert_eq!(of(data, "another film", &en), None);
        assert!(!draft_path.exists());
    }

    #[test]
    fn a_stopped_one_leaves_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = write_draft(tmp.path(), "k", "en", "1\n").unwrap();
        forget_draft(tmp.path(), "k", "en");
        assert!(!path.exists());
    }
}
