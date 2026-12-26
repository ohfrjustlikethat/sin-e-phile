//! Hover previews for films on this PC (Phase 19's goal, built in Phase 22: D96). After a short dwell on a library
//! title's card, a still from the film shows in place of its poster, then a few more, one after another: a glance at
//! the film without opening it.
//!
//! **Only for files on this PC**: a stream has nothing to show without fetching the film. Each frame is one keyframe,
//! cut by FFmpeg with a fast seek, one thread, below-normal priority: 170 to 210 ms for a still inside the constrained
//! test configuration, under a second for all six, about 75 KB a film (docs/eval-results.md, Phase 22, D96). Kept in
//! `cache/previews/<film>/` under [`BUDGET_BYTES`], the least recently previewed out first ([`crate::thumbs::trim`]).

use std::path::{Path, PathBuf};
use std::process::Command;

/// Frames a preview shows, one after another.
pub const FRAMES: u32 = 6;
/// Each frame's width, in pixels (a card is at most about 240 wide, at twice the pixels for a sharp picture).
pub const WIDTH: u32 = 480;
/// Every film's preview frames together (about 75 KB a film: some 1,400 films).
pub const BUDGET_BYTES: u64 = 100 * 1024 * 1024;

/// Seconds into a film `duration` long where frame `index` is taken: spread from a tenth of the way in to 85%, clear of
/// opening logos and the credits.
pub fn at(duration: f64, index: u32) -> f64 {
    let index = index.min(FRAMES - 1);
    let share = 0.10 + 0.75 * f64::from(index) / f64::from(FRAMES - 1);
    (duration.max(0.0) * share).floor()
}

/// Where frame `index` of a preview is kept.
pub fn frame_path(dir: &Path, index: u32) -> PathBuf {
    dir.join(format!("frame-{index}.jpg"))
}

/// Frame `index` of `film`'s preview, cut into `dir` unless it is there already; its path.
pub fn frame(film: &Path, dir: &Path, duration: f64, index: u32) -> std::io::Result<PathBuf> {
    let path = frame_path(dir, index);
    if path.is_file() {
        // Previewed again: not among the least recently previewed the budget lets go.
        crate::thumbs::touch_file(&path);
        return Ok(path);
    }
    std::fs::create_dir_all(dir)?;
    // Written beside it first, so a frame half made (the app closed mid-cut) is never shown.
    let part = dir.join(format!("frame-{index}.part.jpg"));
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-v", "error", "-y", "-threads", "1", "-ss"])
        .arg(format!("{}", at(duration, index)))
        .args(["-skip_frame", "nokey", "-i"])
        .arg(film)
        .args(["-an", "-sn", "-frames:v", "1", "-vf"])
        .arg(format!("scale={WIDTH}:-2"))
        .args(["-q:v", "4"])
        .arg(&part);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
    }
    let status = cmd.status()?;
    if !status.success() || !part.is_file() {
        let _ = std::fs::remove_file(&part);
        return Err(std::io::Error::other(format!(
            "ffmpeg exited with {status}"
        )));
    }
    std::fs::rename(&part, &path)?;
    crate::thumbs::touch_file(&path);
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_spread_from_a_tenth_in_to_most_of_the_way() {
        assert_eq!(at(1000.0, 0), 100.0);
        assert_eq!(at(1000.0, FRAMES - 1), 850.0);
        assert!(at(1000.0, 2) > at(1000.0, 1));
        assert_eq!(
            at(1000.0, 99),
            850.0,
            "past the last frame is the last frame"
        );
        assert_eq!(at(-5.0, 3), 0.0);
    }
}
