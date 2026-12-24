//! Pictures without a key (Appendix F, I24): a library title's own pictures, which never leave the PC. In order: a
//! picture beside the file (`poster.jpg`, `folder.jpg`, `fanart.jpg`, as media centres name them), the cover art
//! inside the file, else a frame from the film. Reading them asks no one anything, so they show whatever the
//! profile chose about artwork.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::posters::Art;

const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];
/// A frame is made this wide: a poster card's width at 2x, and a backdrop's at the page's size.
const FRAME_WIDTH: u32 = 1280;

/// The names a media centre gives a film's pictures beside it, best first; `stem` is the film's file name without its
/// extension, lower case.
pub fn names(art: Art, stem: &str) -> Vec<String> {
    match art {
        Art::Poster => vec![
            format!("{stem}-poster"),
            "poster".into(),
            "folder".into(),
            "cover".into(),
            stem.to_string(),
        ],
        Art::Backdrop => vec![
            format!("{stem}-fanart"),
            "fanart".into(),
            "backdrop".into(),
            "background".into(),
        ],
    }
}

/// The picture beside `film` for `art`, if there is one: its folder's files, by the names above, any case.
pub fn beside(film: &Path, art: Art) -> Option<PathBuf> {
    let dir = film.parent()?;
    let stem = film.file_stem()?.to_string_lossy().to_lowercase();
    let pictures: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|e| {
                    IMAGE_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str())
                })
        })
        .collect();
    names(art, &stem).into_iter().find_map(|name| {
        pictures
            .iter()
            .find(|p| {
                p.file_stem()
                    .is_some_and(|s| s.to_string_lossy().to_lowercase() == name)
            })
            .cloned()
    })
}

/// FFmpeg's arguments for the cover art inside a file: its attached picture (MP4's cover, Matroska's attached
/// picture stream), as one JPEG on standard output. A file without one makes FFmpeg fail, which is `None`.
pub fn cover_args(film: &Path) -> Vec<String> {
    vec![
        "-nostdin".into(),
        "-v".into(),
        "error".into(),
        "-i".into(),
        film.to_string_lossy().into_owned(),
        "-map".into(),
        "0:v".into(),
        // Every video stream that is NOT an attached picture taken away: what is left is the cover.
        "-map".into(),
        "-0:V".into(),
        "-frames:v".into(),
        "1".into(),
        "-c:v".into(),
        "mjpeg".into(),
        "-f".into(),
        "image2pipe".into(),
        "pipe:1".into(),
    ]
}

/// FFmpeg's arguments for one frame at `at` seconds, `FRAME_WIDTH` wide, as a JPEG on standard output.
pub fn frame_args(film: &Path, at: u32) -> Vec<String> {
    vec![
        "-nostdin".into(),
        "-v".into(),
        "error".into(),
        // Before the input: a fast seek to the keyframe near it.
        "-ss".into(),
        at.to_string(),
        "-i".into(),
        film.to_string_lossy().into_owned(),
        "-frames:v".into(),
        "1".into(),
        "-vf".into(),
        format!("scale={FRAME_WIDTH}:-2"),
        "-c:v".into(),
        "mjpeg".into(),
        "-f".into(),
        "image2pipe".into(),
        "pipe:1".into(),
    ]
}

/// Where a frame is taken: a tenth of the way in (past the titles, before anything is given away), or five minutes
/// in when the length is unknown.
pub fn frame_at(duration_seconds: Option<i64>) -> u32 {
    duration_seconds
        .filter(|d| *d > 0)
        .map_or(300, |d| (d / 10) as u32)
}

/// Run FFmpeg with these arguments and keep what it wrote, if it succeeded and wrote something.
pub fn ffmpeg(args: &[String]) -> Option<Vec<u8>> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
}

/// A library title's own chosen picture for `art`: beside the file, else inside it (a poster only: a cover is
/// portrait). Blocks: FFmpeg runs; call it off the async runtime.
pub fn curated(film: &Path, art: Art) -> Option<Vec<u8>> {
    if let Some(p) = beside(film, art) {
        if let Ok(bytes) = std::fs::read(p) {
            return Some(bytes);
        }
    }
    if matches!(art, Art::Poster) {
        return ffmpeg(&cover_args(film));
    }
    None
}

/// A library title's own picture for `art`: its chosen one, else a frame from the film. A frame is the last resort:
/// the app asks a poster source (when the profile chose one) before it takes one.
pub fn picture(film: &Path, art: Art, duration_seconds: Option<i64>) -> Option<Vec<u8>> {
    curated(film, art).or_else(|| ffmpeg(&frame_args(film, frame_at(duration_seconds))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_beside_the_film_is_found_by_a_media_centres_names() {
        let dir = tempfile::tempdir().unwrap();
        let film = dir.path().join("Heat (1995).mkv");
        std::fs::write(&film, b"x").unwrap();
        assert_eq!(beside(&film, Art::Poster), None);
        std::fs::write(dir.path().join("Folder.JPG"), b"x").unwrap();
        std::fs::write(dir.path().join("notes.txt"), b"x").unwrap();
        assert_eq!(
            beside(&film, Art::Poster),
            Some(dir.path().join("Folder.JPG"))
        );
        // The film's own poster beats the folder's.
        std::fs::write(dir.path().join("heat (1995)-poster.png"), b"x").unwrap();
        assert_eq!(
            beside(&film, Art::Poster),
            Some(dir.path().join("heat (1995)-poster.png"))
        );
        assert_eq!(
            beside(&film, Art::Backdrop),
            None,
            "a poster is not a backdrop"
        );
        std::fs::write(dir.path().join("fanart.webp"), b"x").unwrap();
        assert_eq!(
            beside(&film, Art::Backdrop),
            Some(dir.path().join("fanart.webp"))
        );
    }

    #[test]
    fn a_frame_is_taken_a_tenth_of_the_way_in() {
        assert_eq!(frame_at(Some(6_000)), 600);
        assert_eq!(frame_at(None), 300);
        assert_eq!(frame_at(Some(0)), 300);
        let args = frame_args(Path::new("D:/Films/Heat.mkv"), 600);
        let at = args.iter().position(|a| a == "-ss").unwrap();
        assert_eq!(args[at + 1], "600");
        assert!(
            at < args.iter().position(|a| a == "-i").unwrap(),
            "a fast seek: before the input"
        );
        // The cover: every stream that is not an attached picture taken away.
        assert!(cover_args(Path::new("D:/Films/Heat.mkv"))
            .windows(2)
            .any(|w| w[0] == "-map" && w[1] == "-0:V"));
    }
}
