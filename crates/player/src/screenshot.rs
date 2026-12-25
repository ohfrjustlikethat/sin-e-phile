//! Appendix F, I16: a screenshot of the frame on screen, saved to Pictures, with or without subtitles. Named for the
//! film and the moment: "Ordet 1h02m15s.png", made safe for a Windows file name and never overwriting another.

use std::path::{Path, PathBuf};

/// The file name for a screenshot of `title` at `at_seconds`.
pub fn file_name(title: &str, at_seconds: f64) -> String {
    let safe: String = title
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    safe = safe
        .trim_matches(|c| c == '.' || c == ' ')
        .chars()
        .take(80)
        .collect();
    if safe.is_empty() {
        safe = "sin-e-phile".into();
    }
    let t = at_seconds.max(0.0) as u64;
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    let at = if h > 0 {
        format!("{h}h{m:02}m{s:02}s")
    } else {
        format!("{m:02}m{s:02}s")
    };
    format!("{safe} {at}.png")
}

/// `dir/name`, or `dir/name (2)`, `(3)`... when that file exists: a screenshot never replaces another.
pub fn unique(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .expect("a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_for_the_film_and_the_moment() {
        assert_eq!(file_name("Ordet", 3735.4), "Ordet 1h02m15s.png");
        assert_eq!(file_name("Ordet", 75.0), "Ordet 01m15s.png");
        assert_eq!(
            file_name("Face/Off: \"the\" <cut>?", 5.0),
            "Face Off the cut 00m05s.png"
        );
        assert_eq!(file_name("...", 0.0), "sin-e-phile 00m00s.png");
        assert!(file_name(&"x".repeat(200), 0.0).len() < 100);
    }

    #[test]
    fn a_screenshot_never_replaces_another() {
        let dir = std::env::temp_dir().join(format!("sinephile-shots-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = unique(&dir, "Ordet 01m15s.png");
        assert_eq!(first, dir.join("Ordet 01m15s.png"));
        std::fs::write(&first, b"png").unwrap();
        assert_eq!(
            unique(&dir, "Ordet 01m15s.png"),
            dir.join("Ordet 01m15s (2).png")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
