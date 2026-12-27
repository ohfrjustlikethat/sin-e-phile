//! A film made into something another screen plays (Phase 27, ADR-0070), by the player the app already carries: libmpv
//! has encoders in it, so nothing else is needed and nothing is downloaded.
//!
//! It is written into a pipe and read from the other end as the screen asks for it. A pipe that is full makes the
//! encoder wait, so a film is converted no faster than it is watched, and **none of it is kept on the disk**.

use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, ReadBuf};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

use crate::ffi::{self, Mpv};

/// What every television and Chromecast plays, in the wrapping each reads as it comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrapping {
    /// For a Chromecast: MP4 in pieces.
    Mp4,
    /// For a DLNA television.
    Ts,
}

impl Wrapping {
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Mp4 => "video/mp4",
            Self::Ts => "video/mp2t",
        }
    }
}

/// What to make, and from what.
#[derive(Debug, Clone)]
pub struct Recipe {
    /// A file, or an address on this PC.
    pub source: String,
    /// Seconds into it.
    pub from: f64,
    pub wrapping: Wrapping,
    /// The sound track, by the player's number.
    pub audio: Option<i64>,
    /// Subtitles drawn into the picture: a track of the file's, or a file of their own.
    pub subtitles: Option<Drawn>,
    /// Seconds they are moved by, as the person moved them: later when above zero.
    pub subtitle_delay: f64,
    /// The picture is no taller than this.
    pub height: u32,
    /// Its colours are for an HDR screen, and must be brought down to an ordinary one's.
    pub hdr: bool,
}

#[derive(Debug, Clone)]
pub enum Drawn {
    Track(i64),
    /// `after`: how many tracks of subtitles the film itself has. The player numbers a file's own after them.
    File {
        path: PathBuf,
        after: i64,
    },
}

/// A file of subtitles, added by a command: as an option it is a list, and a name with a semicolon in it two files.
const ADDED: &str = "sub-files-append";

/// The options one conversion is made with.
fn options(r: &Recipe, pipe: &str) -> Vec<(&'static str, String)> {
    let mut o: Vec<(&'static str, String)> = vec![
        ("o", pipe.to_string()),
        ("ovc", "libx264".into()),
        // Fast enough for a weak PC to keep up, and a key picture every two seconds, which is when a screen can begin.
        (
            "ovcopts",
            "preset=veryfast,crf=20,maxrate=12M,bufsize=24M,profile=high,level=4.1".into(),
        ),
        ("oac", "aac".into()),
        ("oacopts", "b=192k".into()),
        // Two channels: every screen has them, and more is a guess about its speakers.
        ("audio-channels", "stereo".into()),
        ("start", format!("{:.3}", r.from.max(0.0))),
        ("hwdec", "auto-copy-safe".into()),
        ("sub-auto", "no".into()),
        ("audio-file-auto", "no".into()),
        // No config file of the person's, and nothing said on a console that is not there.
        ("config", "no".into()),
        ("terminal", "no".into()),
        ("load-scripts", "no".into()),
        ("ytdl", "no".into()),
    ];
    match r.wrapping {
        Wrapping::Mp4 => o.extend([
            ("of", "mp4".into()),
            (
                "ofopts",
                "movflags=frag_keyframe+empty_moov+default_base_moof".into(),
            ),
        ]),
        Wrapping::Ts => o.push(("of", "mpegts".into())),
    }
    // Never larger, an even number of lines, and 8 bits a colour.
    let tone = if r.hdr { TONE } else { "" };
    o.push((
        "vf",
        format!(
            "lavfi=[scale=w=-2:h='min({},trunc(ih/2)*2)'{tone},format=yuv420p]",
            r.height
        ),
    ));
    o.push(("aid", r.audio.map_or("auto".into(), |n| n.to_string())));
    match &r.subtitles {
        None => o.push(("sid", "no".into())),
        Some(Drawn::Track(n)) => o.push(("sid", n.to_string())),
        Some(Drawn::File { path, after }) => o.extend([
            (ADDED, path.to_string_lossy().into_owned()),
            ("sid", (after + 1).to_string()),
        ]),
    }
    o.push(("sub-delay", format!("{:.3}", r.subtitle_delay)));
    o
}

/// From an HDR film's brightness to an ordinary screen's.
const TONE: &str = ",zscale=t=linear:npl=203,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv";

/// A film being made. Read to the end, or dropped: either way the encoder stops.
pub struct Made {
    pipe: NamedPipeServer,
    stop: Arc<AtomicBool>,
}

impl Drop for Made {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl AsyncRead for Made {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match Pin::new(&mut self.pipe).poll_read(cx, buf) {
            // The encoder has closed its end: that is the film's end.
            Poll::Ready(Err(e)) if e.kind() == io::ErrorKind::BrokenPipe => Poll::Ready(Ok(())),
            other => other,
        }
    }
}

static RUNNING: AtomicUsize = AtomicUsize::new(0);

/// How many films are being made at this moment.
pub fn running() -> usize {
    RUNNING.load(Ordering::SeqCst)
}

/// Begin making it. Returns once the encoder has something to say, or cannot.
pub async fn make(dll: &Path, recipe: &Recipe) -> io::Result<Made> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    // Named so that nobody can guess it, and refused if anybody already has: another program must not be given the film.
    let name = format!(
        r"\\.\pipe\sinephile-{}-{}-{:016x}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::SeqCst),
        rand::random::<u64>()
    );
    let pipe = ServerOptions::new()
        .access_outbound(false)
        .first_pipe_instance(true)
        .max_instances(1)
        .in_buffer_size(1 << 20)
        .create(&name)?;
    let stop = Arc::new(AtomicBool::new(false));
    let (dll, options, source) = (
        dll.to_path_buf(),
        options(recipe, &name),
        recipe.source.clone(),
    );
    let (tell, told) = tokio::sync::oneshot::channel();
    let stopping = stop.clone();
    std::thread::Builder::new()
        .name("make".into())
        .spawn(move || {
            RUNNING.fetch_add(1, Ordering::SeqCst);
            let done = encode(&dll, &options, &source, &stopping);
            RUNNING.fetch_sub(1, Ordering::SeqCst);
            let _ = tell.send(done);
        })?;
    let made = Made { pipe, stop };
    tokio::select! {
        joined = tokio::time::timeout(Duration::from_secs(20), made.pipe.connect()) => {
            joined.map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "the film could not be opened to convert"))??;
            Ok(made)
        }
        // It ended before it wrote anything.
        why = told => Err(io::Error::other(why.ok().and_then(Result::err).unwrap_or_else(|| "nothing to convert".into()))),
    }
}

/// One conversion, start to end, on a thread of its own: libmpv's events are waited for, not polled.
fn encode(
    dll: &Path,
    options: &[(&'static str, String)],
    source: &str,
    stop: &AtomicBool,
) -> Result<(), String> {
    let mpv = Mpv::load(dll)?;
    for (key, value) in options.iter().filter(|(k, _)| *k != ADDED) {
        mpv.set_option(key, value)?;
    }
    mpv.request_log_messages("error")?;
    mpv.initialize()?;
    for (_, value) in options.iter().filter(|(k, _)| *k == ADDED) {
        mpv.command(&["change-list", "sub-files", "append", value])?;
    }
    mpv.command(&["loadfile", source])?;
    let mut said = String::new();
    loop {
        if stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        let event = mpv.wait_event(0.2);
        match event.id {
            ffi::MPV_EVENT_LOG_MESSAGE => {
                if let Some(text) = event
                    .log
                    .filter(|t| said.is_empty() && !t.trim().is_empty())
                {
                    said = crate::quiet(text.trim());
                    tracing::warn!(said, "converting");
                }
            }
            ffi::MPV_EVENT_END_FILE => {
                return match event.end {
                    Some((4, why)) => Err(if said.is_empty() { why } else { said }),
                    _ => Ok(()),
                }
            }
            ffi::MPV_EVENT_SHUTDOWN => return Ok(()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe() -> Recipe {
        Recipe {
            source: "film.mkv".into(),
            from: 61.5,
            wrapping: Wrapping::Mp4,
            audio: Some(2),
            subtitles: None,
            subtitle_delay: 0.0,
            height: 1080,
            hdr: false,
        }
    }

    #[test]
    fn a_recipe_becomes_the_encoders_options() {
        let get = |r: &Recipe, k: &str| {
            let o = options(r, r"\\.\pipe\x");
            o.iter().find(|(a, _)| *a == k).map(|(_, v)| v.clone())
        };
        let r = recipe();
        assert_eq!(get(&r, "start").as_deref(), Some("61.500"));
        assert_eq!(get(&r, "aid").as_deref(), Some("2"));
        assert_eq!(
            get(&r, "sid").as_deref(),
            Some("no"),
            "none unless asked for"
        );
        assert_eq!(get(&r, "of").as_deref(), Some("mp4"));
        assert!(!get(&r, "vf").unwrap().contains("tonemap"));
        let with = Recipe {
            subtitles: Some(Drawn::File {
                path: "C:/a b.srt".into(),
                after: 2,
            }),
            wrapping: Wrapping::Ts,
            hdr: true,
            audio: None,
            ..recipe()
        };
        assert_eq!(get(&with, ADDED).as_deref(), Some("C:/a b.srt"));
        assert_eq!(get(&with, "sid").as_deref(), Some("3"));
        assert_eq!(get(&with, "of").as_deref(), Some("mpegts"));
        assert_eq!(get(&with, "aid").as_deref(), Some("auto"));
        // Made smaller before its colours are worked out: a quarter of the work on a 4K film.
        let vf = get(&with, "vf").unwrap();
        assert!(
            vf.find("scale=w").unwrap() < vf.find("tonemap").unwrap(),
            "{vf}"
        );
    }
}
