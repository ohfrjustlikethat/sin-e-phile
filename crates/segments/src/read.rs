//! An episode's sound and pictures, read by FFmpeg.
//!
//! **Without disturbing what is playing** (Phase 24 E3): one thread, at Windows' below-normal priority, so the player's
//! own work always goes first.

use std::process::{Command, Stdio};

use crate::{look, sound, Prints};

/// Which part of a film to read, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    /// From its start.
    Head(u32),
    /// The last of it: `secs` seconds of a film `of` seconds long.
    Tail {
        secs: u32,
        of: f64,
    },
    All,
}

impl Part {
    /// Where the part starts in the film.
    pub fn starts(&self) -> f64 {
        match *self {
            Self::Tail { secs, of } => (of - f64::from(secs)).max(0.0),
            Self::Head(_) | Self::All => 0.0,
        }
    }

    fn seconds(&self) -> Option<u32> {
        match *self {
            Self::Head(secs) | Self::Tail { secs, .. } => Some(secs),
            Self::All => None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("FFmpeg could not be started: {0}")]
    Start(#[from] std::io::Error),
    #[error("FFmpeg could not read it: {0}")]
    Read(String),
}

/// FFmpeg, set to read `part` of `target` quietly and in the background, up to its output options.
fn ffmpeg(target: &str, part: Part) -> Command {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-v", "error", "-threads", "1"]);
    if part.starts() > 0.0 {
        cmd.args(["-ss", &format!("{:.3}", part.starts())]);
    }
    if let Some(secs) = part.seconds() {
        cmd.args(["-t", &secs.to_string()]);
    }
    cmd.args(["-i", target]).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
    }
    cmd
}

fn run(mut cmd: Command) -> Result<Vec<u8>, ReadError> {
    let out = cmd.output()?;
    // A damaged file is read as far as it goes; nothing at all is a failure.
    if out.stdout.is_empty() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(ReadError::Read(
            said.lines().last().unwrap_or("it gave nothing").to_string(),
        ));
    }
    Ok(out.stdout)
}

/// The sound of a part, printed.
pub fn sound(
    printer: &sound::Printer,
    target: &str,
    part: Part,
) -> Result<Vec<sound::Moment>, ReadError> {
    let mut cmd = ffmpeg(target, part);
    cmd.args([
        "-vn",
        "-sn",
        "-dn",
        "-ac",
        "1",
        "-ar",
        &sound::RATE.to_string(),
        "-f",
        "s16le",
        "-",
    ]);
    let samples: Vec<i16> = run(cmd)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect();
    Ok(printer.print(&samples))
}

/// The pictures of a part, printed.
pub fn looks(target: &str, part: Part) -> Result<Vec<look::Look>, ReadError> {
    let mut cmd = ffmpeg(target, part);
    let scale = format!(
        "fps={},scale={}:{}:flags=area,format=gray",
        look::PER_SECOND,
        look::WIDTH,
        look::HEIGHT
    );
    cmd.args(["-an", "-sn", "-dn", "-vf", &scale, "-f", "rawvideo", "-"]);
    Ok(look::looks(&run(cmd)?))
}

/// Both. An episode with no sound, or whose pictures cannot be read, still has the other; with neither it is an error.
pub fn prints(
    printer: &sound::Printer,
    target: &str,
    part: Part,
    pictures: bool,
) -> Result<Prints, ReadError> {
    let sound = sound(printer, target, part);
    let looks = if pictures {
        looks(target, part)
    } else {
        Ok(Vec::new())
    };
    match (sound, looks) {
        (Err(e), Ok(l)) if l.is_empty() => Err(e),
        (Err(e), Err(_)) => Err(e),
        (sound, looks) => Ok(Prints {
            sound: sound.unwrap_or_default(),
            looks: looks.unwrap_or_default(),
        }),
    }
}
