//! The player: libmpv behind a small, safe API (SPEC.md Phase 8, ADR-0004).
//!
//! - Commands and property reads come from any thread; one event thread pumps
//!   `mpv_wait_event` and records what happened (see the SAFETY note in `ffi.rs`).
//! - mpv is configured for an embedded player, not a standalone one: no default key
//!   bindings, no on-screen controller, no config files or scripts from the user's
//!   profile, and **no youtube-dl** — the player opens exactly the address it is given
//!   and never goes looking for content itself (SPEC.md §2.1).
//! - Seeks are exact (`hr-seek`), so "seeking is frame-accurate" (E3) is a property of
//!   every seek, not a mode.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::ffi::{self, Mpv};
use crate::patience::{Patience, FIRST};

#[derive(Debug, thiserror::Error)]
pub enum PlayerError {
    #[error("the player library could not be loaded: {0}")]
    Load(String),
    #[error("{0}")]
    Mpv(String),
    #[error("timed out waiting for {0}")]
    Timeout(&'static str),
    #[error("could not play this: {0}")]
    Playback(String),
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The native window to render into. `None` with `headless` renders nowhere.
    pub wid: Option<i64>,
    /// No video or audio output at all — for tests and measurements.
    pub headless: bool,
    /// Hardware decoding (`auto-safe`). Off forces software decode.
    pub hwdec: bool,
    /// Where mpv keeps compiled GPU shaders between runs. Without it (`config=no` leaves
    /// none) every launch recompiles them before the first frame.
    pub cache_dir: Option<std::path::PathBuf>,
    /// Appendix F, I19: a display in HDR mode (`sinephile_tiers`), so HDR is passed through to it.
    pub hdr_display: bool,
    /// Measure each HDR frame's brightness to tone-map it (a shader every frame: not on Tier 0).
    pub hdr_peak_detect: bool,
}

/// Appendix F, I19: how HDR is shown, deliberately. On a display in HDR mode, mpv is told to switch the output to the
/// film's own colour space (PQ or HLG, BT.2020), so the display shows it as made. Otherwise it is tone-mapped to SDR
/// (mpv's `auto` curve), measuring each frame's brightness where the machine can afford it. An SDR film is unchanged
/// either way.
pub fn hdr_options(hdr_display: bool, peak_detect: bool) -> [(&'static str, &'static str); 3] {
    [
        (
            "target-colorspace-hint",
            if hdr_display { "yes" } else { "no" },
        ),
        ("tone-mapping", "auto"),
        ("hdr-compute-peak", if peak_detect { "auto" } else { "no" }),
    ]
}

/// What the event thread has seen since the last `load`.
#[derive(Debug, Clone, Default)]
struct Seen {
    loaded_at: Option<Instant>,
    first_frame_at: Option<Instant>,
    ended: Option<(i32, String)>,
    started_at: Option<Instant>,
    shutdown: bool,
    /// How many times playback has (re)started: once after load, once after each seek.
    restarts: u64,
    /// The last stop for want of more was not the first.
    stops_again: bool,
}

/// A track as the UI lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub id: i64,
    /// `video`, `audio` or `sub`.
    pub kind: String,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub codec: Option<String>,
    pub selected: bool,
    /// Shown as the second language's subtitles, above the picture's own (Appendix F, I06); not `selected` then.
    #[serde(default)]
    pub second: bool,
    /// A forced subtitle: only the foreign-language lines.
    #[serde(default)]
    pub forced: bool,
    /// A subtitle marked as describing the sounds too, for the deaf and hard of hearing.
    #[serde(default)]
    pub sdh: bool,
    /// Loaded from a separate file rather than inside the media.
    #[serde(default)]
    pub external: bool,
    /// That file.
    #[serde(default)]
    pub file: Option<PathBuf>,
}

/// What a file is made of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// `mov,mp4,m4a,3gp,3g2,mj2`, `mkv`, `mpegts`.
    pub container: String,
    /// `h264`, `hevc`; empty without a picture.
    pub video: String,
    /// Of each colour.
    pub bits: u8,
    pub hdr: bool,
    pub height: u32,
    /// The sound playing: `aac`, `ac3`; empty without one.
    pub audio: String,
}

/// A chapter mark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    /// Seconds from the start.
    pub time: f64,
    pub title: Option<String>,
}

/// How plain subtitles look (Settings → Subtitles).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleStyle {
    pub font: String,
    /// mpv's scale: 55 is its default, at 720 lines.
    pub size: u32,
    /// 0 top … 100 bottom.
    pub position: u32,
    /// A dark box behind the text instead of an outline.
    pub background: bool,
    /// The text's colour, `#RRGGBB` (Phase 16).
    pub colour: String,
    /// The outline's thickness, 0 none … 6 heavy; mpv's default is 3.
    pub outline: u32,
}

impl Default for SubtitleStyle {
    fn default() -> Self {
        Self {
            font: "Segoe UI".into(),
            size: 46,
            position: 95,
            background: false,
            colour: "#FFFFFF".into(),
            outline: 3,
        }
    }
}

/// A snapshot of the player.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub position: Option<f64>,
    pub duration: Option<f64>,
    pub paused: bool,
    /// The furthest point buffered ahead, in seconds of media time.
    pub buffered_until: Option<f64>,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    /// The hardware decoder in use, e.g. `d3d11va`; `None` is software decode.
    pub hwdec: Option<String>,
    pub idle: bool,
    pub ended: bool,
    /// A seek is still in progress. mpv reports the TARGET as `position` as soon as a
    /// seek starts, so "done" is `!seeking`, not "the position reads right".
    pub seeking: bool,
    /// Frames the video output dropped since the file opened: the stutter measure
    /// (Phase 11 E2) and the stats overlay's.
    #[serde(default)]
    pub dropped_frames: Option<i64>,
    /// The decoded picture's size, in pixels.
    #[serde(default)]
    pub video_size: Option<(i64, i64)>,
    /// The chapter playing, as an index into [`Player::chapters`].
    #[serde(default)]
    pub chapter: Option<i64>,
    /// The first frame of what was last loaded is on screen. Until then the screen is
    /// the page's "opening" state, not a black video window.
    pub started: bool,
    /// Playing stopped to wait for more of the film (Appendix F, I07), and what it needs a second against what it gets.
    #[serde(default)]
    pub stall: Option<Stall>,
}

/// A stop to wait for the film, in bytes a second. Neither number is always known.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Stall {
    pub coming: Option<f64>,
    pub needed: Option<f64>,
    /// It is not the first: the film keeps stopping.
    pub again: bool,
}

pub struct Player {
    mpv: Arc<Mpv>,
    seen: Arc<(Mutex<Seen>, Condvar)>,
    events: Option<JoinHandle<()>>,
    pointer: Arc<Mutex<Option<PointerHandler>>>,
}

/// Night mode's filter: `docs/eval-results.md` has what it does to a film's loudness range.
pub const NIGHT: &str = "lavfi=[dynaudnorm=f=250:g=7:p=0.5:m=8]";

/// What the mouse did over the picture: `"click"` or `"move"`.
pub type PointerHandler = Box<dyn Fn(&str) + Send + Sync>;

/// The video is a native window above the page, so the page never sees a click or a
/// movement over the picture (Phase 16: "I can't click to pause"). In the app those reach
/// the host window (`host::on_pointer`, measured in the real window); should mpv's own
/// window ever take them, it reports them the same way, as script messages, and does
/// nothing else: its own bindings stay off. A double click is the page's to recognise
/// from two clicks, so it is not reported here, or it would count twice.
const POINTER_SECTION: &str = concat!(
    "MBTN_LEFT script-message sinephile click\n",
    "MOUSE_MOVE script-message sinephile move",
);

impl Player {
    pub fn new(dll: &Path, options: &Options) -> Result<Self, PlayerError> {
        let mpv = Mpv::load(dll).map_err(PlayerError::Load)?;
        let set = |k: &str, v: &str| mpv.set_option(k, v).map_err(PlayerError::Mpv);
        set("config", "no")?;
        set("load-scripts", "no")?;
        set("ytdl", "no")?;
        set("input-default-bindings", "no")?;
        set("input-vo-keyboard", "no")?;
        set("osc", "no")?;
        set("osd-level", "0")?;
        set("terminal", "no")?;
        set("idle", "yes")?;
        set("keep-open", "yes")?;
        set("hr-seek", "yes")?;
        set("cache", "yes")?;
        // Interlaced television and DVDs, without comb lines (Appendix F, I10): only frames marked interlaced are touched.
        set("deinterlace", "auto")?;
        // mpv would load a subtitle beside the file by itself, unaligned, and report it as
        // a track. The subtitle chain (crates/subtitles) finds, aligns and loads those.
        set("sub-auto", "no")?;
        set("demuxer-max-bytes", "256MiB")?;
        set("hwdec", if options.hwdec { "auto-safe" } else { "no" })?;
        for (key, value) in hdr_options(options.hdr_display, options.hdr_peak_detect) {
            set(key, value)?;
        }
        if options.headless {
            set("vo", "null")?;
            set("ao", "null")?;
        } else {
            set("vo", "gpu-next")?;
        }
        if let Some(dir) = &options.cache_dir {
            let _ = std::fs::create_dir_all(dir);
            set("gpu-shader-cache-dir", &dir.to_string_lossy())?;
        }
        if let Some(wid) = options.wid {
            set("wid", &wid.to_string())?;
        }
        // Warnings by default; `SINEPHILE_MPV_LOG=v` (or `debug`) to diagnose playback.
        let level = std::env::var("SINEPHILE_MPV_LOG").unwrap_or_else(|_| "warn".into());
        mpv.request_log_messages(&level).map_err(PlayerError::Mpv)?;
        mpv.initialize().map_err(PlayerError::Mpv)?;
        mpv.command(&[
            "define-section",
            "sinephile-pointer",
            POINTER_SECTION,
            "force",
        ])
        .and_then(|()| mpv.command(&["enable-section", "sinephile-pointer"]))
        .map_err(PlayerError::Mpv)?;

        let mpv = Arc::new(mpv);
        let seen: Arc<(Mutex<Seen>, Condvar)> = Arc::default();
        let pointer: Arc<Mutex<Option<PointerHandler>>> = Arc::default();
        let events = {
            let (mpv, seen, pointer) = (mpv.clone(), seen.clone(), pointer.clone());
            std::thread::Builder::new()
                .name("mpv-events".into())
                .spawn(move || pump(&mpv, &seen, &pointer))
                .map_err(|e| PlayerError::Mpv(e.to_string()))?
        };
        Ok(Self {
            mpv,
            seen,
            events: Some(events),
            pointer,
        })
    }

    /// Press a key or button through mpv's own input, as the window would: for tests of
    /// what mpv answers and what it reports.
    #[doc(hidden)]
    pub fn press_key(&self, key: &str) -> Result<(), PlayerError> {
        self.cmd(&["keypress", key])
    }

    /// Who hears about clicks and movement over the picture (see `POINTER_SECTION`).
    /// Called on mpv's event thread, so it must be quick.
    pub fn on_pointer(&self, handler: PointerHandler) {
        *self.pointer.lock().expect("pointer") = Some(handler);
    }

    /// Appendix F, I17: the output device (a Windows endpoint id, or None for Windows' default) and passthrough of
    /// surround formats to a receiver.
    pub fn set_audio_output(
        &self,
        endpoint: Option<&str>,
        passthrough: bool,
    ) -> Result<(), PlayerError> {
        self.prop("audio-device", &crate::audio_out::mpv_device(endpoint))?;
        self.prop("audio-spdif", crate::audio_out::mpv_spdif(passthrough))
    }

    /// Appendix F, I20 (D64): sound on, or off for a device another app holds for itself, which mpv would retry for
    /// about 1.3 s before the first frame and then play silently anyway. Set before a film loads it holds for that film;
    /// set during one, on picks its audio again.
    pub fn set_sound(&self, on: bool) -> Result<(), PlayerError> {
        self.prop("aid", if on { "auto" } else { "no" })
    }

    /// Appendix F, I16: the frame on screen to a PNG at `path`, at the film's own resolution, with the subtitles
    /// drawn in or not (the pause overlay's still is [`Player::screenshot`], at window resolution).
    pub fn save_screenshot(
        &self,
        path: &std::path::Path,
        subtitles: bool,
    ) -> Result<(), PlayerError> {
        let what = if subtitles { "subtitles" } else { "video" };
        self.cmd(&["screenshot-to-file", &path.to_string_lossy(), what])
    }

    fn cmd(&self, args: &[&str]) -> Result<(), PlayerError> {
        self.mpv.command(args).map_err(PlayerError::Mpv)
    }

    fn prop(&self, key: &str, value: &str) -> Result<(), PlayerError> {
        self.mpv.set_property(key, value).map_err(PlayerError::Mpv)
    }

    /// Open a URL or a path, optionally starting at `start` seconds (position resume).
    pub fn load(&self, target: &str, start: Option<f64>) -> Result<(), PlayerError> {
        let start = start.filter(|s| *s > 0.0);
        let options = start.map_or(String::new(), |t| format!("start={t:.3}"));
        self.load_with(target, &options)
    }

    /// Open `target` with options for this file alone, as `loadfile` takes them.
    pub(crate) fn load_with(&self, target: &str, options: &str) -> Result<(), PlayerError> {
        *self.seen.0.lock().expect("seen") = Seen {
            started_at: Some(Instant::now()),
            ..Default::default()
        };
        if options.is_empty() {
            return self.cmd(&["loadfile", target, "replace"]);
        }
        self.cmd(&["loadfile", target, "replace", "-1", options])
    }

    /// Why what was opened last could not be played, or broke off.
    pub fn failed(&self) -> Option<String> {
        let seen = self.seen.0.lock().expect("seen");
        let ended = seen.ended.as_ref().filter(|(reason, _)| *reason == 4);
        ended.map(|(_, why)| why.clone())
    }

    /// What the player holds of what it plays, as mpv describes it.
    pub(crate) fn cached(&self) -> serde_json::Value {
        let state = self.get("demuxer-cache-state").unwrap_or_default();
        serde_json::from_str(&state).unwrap_or_default()
    }

    /// Wait for the file to load, or for it to fail with mpv's reason.
    pub fn wait_loaded(&self, timeout: Duration) -> Result<(), PlayerError> {
        self.wait(timeout, "the file to load", |s| {
            if let Some((reason, text)) = &s.ended {
                if *reason == 4 {
                    return Some(Err(PlayerError::Playback(if text.is_empty() {
                        "the file could not be opened".into()
                    } else {
                        text.clone()
                    })));
                }
            }
            s.loaded_at.map(|_| Ok(()))
        })
    }

    /// Time from `load` to the first frame shown (or decoded, headless).
    pub fn wait_first_frame(&self, timeout: Duration) -> Result<Duration, PlayerError> {
        self.wait(timeout, "the first frame", |s| {
            if let Some((4, text)) = &s.ended {
                return Some(Err(PlayerError::Playback(text.clone())));
            }
            match (s.started_at, s.first_frame_at) {
                (Some(a), Some(b)) => Some(Ok(b - a)),
                _ => None,
            }
        })
    }

    fn wait<T>(
        &self,
        timeout: Duration,
        what: &'static str,
        done: impl Fn(&Seen) -> Option<Result<T, PlayerError>>,
    ) -> Result<T, PlayerError> {
        let (lock, cv) = &*self.seen;
        let deadline = Instant::now() + timeout;
        let mut s = lock.lock().expect("seen");
        loop {
            if let Some(r) = done(&s) {
                return r;
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(PlayerError::Timeout(what));
            }
            s = cv.wait_timeout(s, deadline - now).expect("seen").0;
        }
    }

    pub fn set_paused(&self, paused: bool) -> Result<(), PlayerError> {
        self.prop("pause", if paused { "yes" } else { "no" })
    }

    /// Whether the place `at` seconds in can be written from, or gone back to without asking for it again. mpv counts a
    /// passage as here only once the key frame after it, or the end, was read, and leaves out what it does not count.
    pub fn holds(&self, at: f64) -> bool {
        let state = self.cached();
        let place = |range: &serde_json::Value, side: &str| range.get(side)?.as_f64();
        let ranges = state["seekable-ranges"].as_array().into_iter().flatten();
        // The first picture of a film is often a little after its zero.
        ranges
            .filter_map(|r| place(r, "start").zip(place(r, "end")))
            .any(|(from, to)| from <= at + 1.0 && to > at)
    }

    /// Write what comes of a stream to `path`, from `from` seconds on, once the player [`Player::holds`] it: what is
    /// here already, and the rest as it comes (Phase 24). Nothing is fetched for it, and what is written can be read
    /// while it grows. Its own clock starts at zero. One place at a time; it goes on until [`Player::stop_writing`], or
    /// another film.
    pub fn write_coming(&self, path: &Path, from: f64) -> Result<(), PlayerError> {
        let (from, path) = (format!("{from:.3}"), path.to_string_lossy());
        // Begun before this returns, and left running. Queued instead, a stop right after it could be done first, and
        // the file was read before it was written (2026-12-26).
        self.cmd(&["async", "dump-cache", &from, "no", &path])
    }

    /// Finish what [`Player::write_coming`] writes: when this returns, the file is whole and nobody has it open.
    pub fn stop_writing(&self) -> Result<(), PlayerError> {
        self.cmd(&["dump-cache", "0", "no", ""])
    }

    /// Seek to an absolute time, exactly.
    pub fn seek_to(&self, seconds: f64) -> Result<(), PlayerError> {
        self.cmd(&["seek", &format!("{seconds:.3}"), "absolute+exact"])
    }

    /// Seek to an absolute time and wait until mpv has finished: it sends one
    /// `playback-restart` per completed seek. Neither `position` (which reads the target
    /// at once) nor `seeking` (raised asynchronously) says that reliably; this does.
    pub fn seek_to_and_wait(&self, seconds: f64, timeout: Duration) -> Result<(), PlayerError> {
        let before = self.seen.0.lock().expect("seen").restarts;
        self.seek_to(seconds)?;
        self.wait(timeout, "the seek to finish", |s| {
            (s.restarts > before).then_some(Ok(()))
        })
    }

    /// Seek by `delta` seconds from the current position, exactly.
    pub fn seek_by(&self, delta: f64) -> Result<(), PlayerError> {
        self.cmd(&["seek", &format!("{delta:.3}"), "relative+exact"])
    }

    /// One frame forward or back (`,` and `.`).
    pub fn frame_step(&self, forward: bool) -> Result<(), PlayerError> {
        self.cmd(&[if forward {
            "frame-step"
        } else {
            "frame-back-step"
        }])
    }

    pub fn set_volume(&self, percent: f64) -> Result<(), PlayerError> {
        self.prop("volume", &format!("{:.0}", percent.clamp(0.0, 130.0)))
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), PlayerError> {
        self.prop("mute", if muted { "yes" } else { "no" })
    }

    pub fn set_speed(&self, speed: f64) -> Result<(), PlayerError> {
        self.prop("speed", &format!("{:.2}", speed.clamp(0.25, 4.0)))
    }

    /// Select an audio track by id.
    pub fn set_audio(&self, id: i64) -> Result<(), PlayerError> {
        self.prop("aid", &id.to_string())
    }

    /// Select a subtitle track by id, or `None` for no subtitles.
    pub fn set_subtitles(&self, id: Option<i64>) -> Result<(), PlayerError> {
        self.prop("sid", &id.map_or("no".to_string(), |i| i.to_string()))
    }

    /// Show a second subtitle track with the first, above the picture's own (Appendix F, I06), or none.
    pub fn set_second_subtitles(&self, id: Option<i64>) -> Result<(), PlayerError> {
        self.prop(
            "secondary-sid",
            &id.map_or("no".to_string(), |i| i.to_string()),
        )
    }

    /// Load a subtitle file and show it as the second language's.
    pub fn add_second_subtitle(
        &self,
        path: &str,
        title: &str,
        lang: Option<&str>,
    ) -> Result<(), PlayerError> {
        match self.list_subtitle(path, title, lang)? {
            Some(id) => self.set_second_subtitles(Some(id)),
            None => Ok(()),
        }
    }

    /// Load a subtitle file without showing it: one more in the list. Its track, if there is one now.
    pub fn list_subtitle(
        &self,
        path: &str,
        title: &str,
        lang: Option<&str>,
    ) -> Result<Option<i64>, PlayerError> {
        let last = |p: &Self| {
            let tracks = p.tracks();
            let subs = tracks.iter().filter(|t| t.kind == "sub");
            subs.map(|t| t.id).max()
        };
        let before = last(self);
        self.cmd(&["sub-add", path, "auto", title, lang.unwrap_or("")])?;
        Ok(last(self).filter(|now| Some(*now) > before))
    }

    /// Take a subtitle loaded from a file out of the list.
    pub fn remove_subtitle(&self, id: i64) -> Result<(), PlayerError> {
        self.cmd(&["sub-remove", &id.to_string()])
    }

    /// Appendix F, I09: play the part from `a` to `b` over and over, from its start at once; either `None` clears it.
    /// mpv only goes round as the picture reaches `b`, and a `b` marked while it plays is already behind the picture.
    pub fn set_repeat(&self, a: Option<f64>, b: Option<f64>) -> Result<(), PlayerError> {
        let at = |t: Option<f64>| t.map_or("no".to_string(), |t| format!("{t:.3}"));
        self.prop("ab-loop-a", &at(a))?;
        self.prop("ab-loop-b", &at(b))?;
        match (a, b) {
            (Some(a), Some(_)) => self.seek_to(a),
            _ => Ok(()),
        }
    }

    /// Appendix F, I04: night mode. Quiet speech brought up and loud scenes held down, for a film heard at a low volume
    /// with someone asleep. The sound must be decoded here for it, so it wins over passthrough to a receiver.
    pub fn set_night_mode(&self, on: bool) -> Result<(), PlayerError> {
        self.prop("af", if on { NIGHT } else { "" })
    }

    /// Load a subtitle file and show it (SPEC.md Phase 10).
    pub fn add_subtitle(
        &self,
        path: &str,
        title: &str,
        lang: Option<&str>,
    ) -> Result<(), PlayerError> {
        self.cmd(&["sub-add", path, "select", title, lang.unwrap_or("")])
    }

    /// Read subtitle track `old`'s file again (one still being made has grown), showing it if it was showing. mpv's own
    /// `sub-reload` loses the track's title, so it is taken out and added afresh.
    pub fn renew_subtitle(
        &self,
        old: &Track,
        path: &str,
        title: &str,
        lang: Option<&str>,
    ) -> Result<(), PlayerError> {
        self.cmd(&["sub-remove", &old.id.to_string()])?;
        let how = if old.selected { "select" } else { "auto" };
        self.cmd(&["sub-add", path, how, title, lang.unwrap_or("")])
    }

    /// Which of the file's streams is the sound playing, as FFmpeg counts them.
    pub fn sound_stream(&self) -> Option<u32> {
        self.get("current-tracks/audio/ff-index")?.parse().ok()
    }

    /// Shift the subtitles: positive shows them later. The viewer's nudge.
    pub fn set_subtitle_delay(&self, seconds: f64) -> Result<(), PlayerError> {
        self.prop("sub-delay", &format!("{seconds:.3}"))
    }

    /// Shift the sound: positive plays it later (Phase 11's audio delay).
    pub fn set_audio_delay(&self, seconds: f64) -> Result<(), PlayerError> {
        self.prop("audio-delay", &format!("{seconds:.3}"))
    }

    pub fn audio_delay(&self) -> f64 {
        self.num("audio-delay").unwrap_or(0.0)
    }

    /// Picture adjustments for a badly encoded source, each −100…100, 0 untouched.
    pub fn set_picture(
        &self,
        brightness: i64,
        contrast: i64,
        saturation: i64,
    ) -> Result<(), PlayerError> {
        self.prop("brightness", &brightness.clamp(-100, 100).to_string())?;
        self.prop("contrast", &contrast.clamp(-100, 100).to_string())?;
        self.prop("saturation", &saturation.clamp(-100, 100).to_string())
    }

    /// The picture's shape and size on screen (Phase 16): `aspect` is one of [`ASPECTS`],
    /// `zoom_percent` 50…300 with 100 untouched. See [`framing`].
    pub fn set_framing(&self, aspect: &str, zoom_percent: i64) -> Result<(), PlayerError> {
        for (key, value) in framing(aspect, zoom_percent) {
            self.prop(key, &value)?;
        }
        Ok(())
    }

    /// What the stats overlay shows: (property, value) in display order, only those mpv
    /// reports for this file.
    pub fn stats(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        let mut put = |k: &'static str, v: Option<String>| {
            if let Some(v) = v.filter(|v| !v.is_empty()) {
                out.push((k, v));
            }
        };
        put("Video", self.get("current-tracks/video/codec"));
        put(
            "Size",
            self.num("video-params/w")
                .zip(self.num("video-params/h"))
                .map(|(w, h)| format!("{w}×{h}")),
        );
        put(
            "Frame rate",
            self.num("container-fps").map(|f| format!("{f:.3} fps")),
        );
        put(
            "Decoder",
            Some(
                self.get("hwdec-current")
                    .filter(|h| h != "no")
                    .unwrap_or_else(|| "software".into()),
            ),
        );
        put("Video bitrate", self.num("video-bitrate").map(bitrate));
        put("Audio", self.get("audio-codec-name"));
        put("Audio bitrate", self.num("audio-bitrate").map(bitrate));
        put(
            "Dropped frames",
            self.num("frame-drop-count").map(|n| format!("{n}")),
        );
        put(
            "Decoder drops",
            self.num("decoder-frame-drop-count").map(|n| format!("{n}")),
        );
        put(
            "Buffered ahead",
            self.num("demuxer-cache-duration")
                .map(|s| format!("{s:.1} s")),
        );
        put(
            "Audio delay",
            Some(format!("{:+.0} ms", self.audio_delay() * 1000.0)),
        );
        put(
            "Subtitle delay",
            Some(format!("{:+.0} ms", self.subtitle_delay() * 1000.0)),
        );
        out
    }

    pub fn subtitle_delay(&self) -> f64 {
        self.num("sub-delay").unwrap_or(0.0)
    }

    /// The viewer's subtitle style. Applies to plain subtitles only: an ASS/SSA file keeps
    /// its own typesetting (`sub-ass-override=no`), since it was styled on purpose.
    pub fn set_subtitle_style(&self, style: &SubtitleStyle) -> Result<(), PlayerError> {
        self.prop("sub-ass-override", "no")?;
        self.prop("sub-font", &style.font)?;
        self.prop("sub-font-size", &style.size.to_string())?;
        // 100 is the bottom edge; lower raises the line.
        self.prop("sub-pos", &style.position.clamp(0, 100).to_string())?;
        self.prop("sub-color", &colour_or_white(&style.colour))?;
        self.prop("sub-border-size", &style.outline.min(6).to_string())?;
        if style.background {
            self.prop("sub-border-style", "opaque-box")?;
            self.prop("sub-back-color", "#B0000000")
        } else {
            self.prop("sub-border-style", "outline-and-shadow")
        }
    }

    /// Save the frame on screen, at window resolution, to `path` (JPEG by extension).
    /// The pause overlay shows it while the video window is hidden (ADR-0021).
    pub fn screenshot(&self, path: &Path) -> Result<(), PlayerError> {
        let p = path.to_string_lossy();
        // "window" is what the viewer saw, at window resolution, so its cost does not
        // grow with a 4K source (ADR-0021). With no video output (headless) there is no
        // window, and the decoded frame is the next best thing.
        self.cmd(&["screenshot-to-file", &p, "window"])
            .or_else(|_| self.cmd(&["screenshot-to-file", &p, "video"]))
    }

    /// Capture the frame on screen and return it once mpv has finished writing it.
    pub fn capture_still(&self, path: &Path, timeout: Duration) -> Result<Vec<u8>, PlayerError> {
        let _ = std::fs::remove_file(path);
        self.screenshot(path)?;
        let deadline = Instant::now() + timeout;
        loop {
            if let Ok(bytes) = std::fs::read(path) {
                if crate::still::is_complete_jpeg(&bytes) {
                    let _ = std::fs::remove_file(path);
                    return Ok(bytes);
                }
            }
            if Instant::now() >= deadline {
                return Err(PlayerError::Timeout("the still frame"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn stop(&self) -> Result<(), PlayerError> {
        self.cmd(&["stop"])
    }

    fn get(&self, key: &str) -> Option<String> {
        self.mpv.get_property(key)
    }

    /// One of mpv's properties, as text: for checking in a real window that a setting
    /// reached the player (the debug probe, Phase 16).
    pub fn property(&self, key: &str) -> Option<String> {
        self.get(key)
    }

    fn num(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(|v| v.parse().ok())
    }

    fn flag(&self, key: &str) -> bool {
        self.get(key).as_deref() == Some("yes")
    }

    pub fn state(&self) -> State {
        let hwdec = self
            .get("hwdec-current")
            .filter(|v| !v.is_empty() && v != "no");
        let buffered_until = self.num("demuxer-cache-time");
        // Asked once: inside the struct below, a lock is held until the whole of it is made.
        let (started, again) = {
            let seen = self.seen.0.lock().expect("seen");
            (seen.first_frame_at.is_some(), seen.stops_again)
        };
        State {
            position: self.num("time-pos"),
            duration: self.num("duration"),
            paused: self.flag("pause"),
            buffered_until,
            volume: self.num("volume").unwrap_or(100.0),
            muted: self.flag("mute"),
            speed: self.num("speed").unwrap_or(1.0),
            hwdec,
            idle: self.flag("idle-active"),
            ended: self.flag("eof-reached"),
            seeking: self.flag("seeking"),
            started,
            stall: self.flag("paused-for-cache").then(|| Stall {
                coming: self.num("cache-speed"),
                needed: self.needed(),
                again,
            }),
            chapter: self.num("chapter").filter(|c| *c >= 0.0).map(|c| c as i64),
            dropped_frames: self.num("frame-drop-count").map(|n| n as i64),
            video_size: self
                .num("video-params/w")
                .zip(self.num("video-params/h"))
                .map(|(w, h)| (w as i64, h as i64)),
        }
    }

    /// Appendix F, I19: what is playing is HDR (its transfer is PQ or HLG).
    pub fn video_hdr(&self) -> bool {
        self.get("video-params/gamma")
            .is_some_and(|g| g == "pq" || g == "hlg")
    }

    /// What the file playing is made of, as its own words say (Phase 27: what another screen can play of it).
    pub fn facts(&self) -> Facts {
        let word = |key: &str| self.get(key).unwrap_or_default().to_ascii_lowercase();
        // Decoded by the graphics card, a picture's own format is told apart from the card's.
        let format = match word("video-params/hw-pixelformat") {
            f if f.is_empty() => word("video-params/pixelformat"),
            f => f,
        };
        Facts {
            container: word("file-format"),
            video: word("current-tracks/video/codec"),
            bits: match format.as_str() {
                f if f.contains("p010") || f.contains("10") => 10,
                f if f.contains("p012") || f.contains("12") => 12,
                f if f.contains("p016") || f.contains("16") => 16,
                _ => 8,
            },
            hdr: self.video_hdr(),
            height: self.num("video-params/h").unwrap_or(0.0) as u32,
            audio: word("current-tracks/audio/codec"),
        }
    }

    /// The file's chapters, in order (Phase 11: the scrub bar's marks and the overlay's
    /// "current chapter").
    pub fn chapters(&self) -> Vec<Chapter> {
        let n = self.num("chapter-list/count").unwrap_or(0.0) as usize;
        (0..n)
            .map(|i| Chapter {
                time: self.num(&format!("chapter-list/{i}/time")).unwrap_or(0.0),
                title: self
                    .get(&format!("chapter-list/{i}/title"))
                    .filter(|t| !t.is_empty()),
            })
            .collect()
    }

    /// How much of the film goes by in a second, in bytes: its size over its length, else its streams' bitrates now.
    fn needed(&self) -> Option<f64> {
        let speed = self.num("speed").unwrap_or(1.0);
        let whole = self.num("file-size").zip(self.num("duration"));
        let rate = match whole.filter(|(size, secs)| *size > 0.0 && *secs > 0.0) {
            Some((size, secs)) => size / secs,
            None => {
                let bits = |k| self.num(k).unwrap_or(0.0);
                (bits("video-bitrate") + bits("audio-bitrate")) / 8.0
            }
        };
        (rate > 0.0).then_some(rate * speed)
    }

    pub fn tracks(&self) -> Vec<Track> {
        let n = self.num("track-list/count").unwrap_or(0.0) as usize;
        let second = self.num("secondary-sid").map(|v| v as i64);
        (0..n)
            .map(|i| {
                let p = |k: &str| self.get(&format!("track-list/{i}/{k}"));
                let id = p("id").and_then(|v| v.parse().ok()).unwrap_or(0);
                let kind = p("type").unwrap_or_default();
                let is_second = kind == "sub" && second == Some(id);
                Track {
                    id,
                    kind,
                    second: is_second,
                    lang: p("lang"),
                    title: p("title"),
                    codec: p("codec"),
                    selected: p("selected").as_deref() == Some("yes") && !is_second,
                    forced: p("forced").as_deref() == Some("yes"),
                    sdh: p("hearing-impaired").as_deref() == Some("yes"),
                    external: p("external").as_deref() == Some("yes"),
                    file: p("external-filename").map(PathBuf::from),
                }
            })
            .collect()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.mpv.command(&["quit"]);
        if let Some(h) = self.events.take() {
            let _ = h.join();
        }
    }
}

/// The one thread that calls `mpv_wait_event`. It records load, first frame and end of
/// file, wakes anyone waiting, and passes mpv's warnings to the log.
///
/// It also asks, a few times a second, whether the film has stopped for want of more of itself, and has mpv gather more
/// before it plays on if that keeps happening (`patience`).
fn pump(mpv: &Mpv, seen: &(Mutex<Seen>, Condvar), pointer: &Mutex<Option<PointerHandler>>) {
    const LOOK: Duration = Duration::from_millis(200);
    let began = Instant::now();
    let (mut patience, mut looked, mut waiting) = (Patience::default(), began, false);
    let gather = |seconds: f64| {
        if let Err(error) = mpv.set_property("cache-pause-wait", &seconds.to_string()) {
            tracing::warn!(%error, "how much to gather could not be set");
        }
    };
    loop {
        if looked.elapsed() >= LOOK {
            looked = Instant::now();
            let waits = mpv.get_property("paused-for-cache").as_deref() == Some("yes");
            if waits && !waiting {
                gather(patience.stopped(began.elapsed().as_secs_f64()));
                seen.0.lock().expect("seen").stops_again = patience.again;
            }
            waiting = waits;
        }
        let ffi::Event {
            id,
            log: text,
            end,
            message,
        } = mpv.wait_event(0.25);
        if id == ffi::MPV_EVENT_NONE {
            continue;
        }
        if let Some(what) = pointer_message(message.as_deref()) {
            // A still pointer over a window that changed shape is not a movement (host.rs).
            #[cfg(windows)]
            if what == "move" && !crate::host::pointer_moved() {
                continue;
            }
            if let Some(f) = pointer.lock().expect("pointer").as_ref() {
                f(what);
            }
            continue;
        }
        if let Some(t) = text.map(|t| crate::quiet::quiet(&t)) {
            // Writing what comes of a stream always says that it is experimental, and where it begins.
            if t.starts_with("[recorder]") {
                tracing::debug!(target: "mpv", "{t}");
            } else {
                tracing::warn!(target: "mpv", "{t}");
            }
        }
        let mut s = seen.0.lock().expect("seen");
        match id {
            ffi::MPV_EVENT_FILE_LOADED => {
                s.loaded_at = Some(Instant::now());
                patience = Patience::default();
                patience.jumped(began.elapsed().as_secs_f64());
                gather(FIRST);
            }
            // The first "playback restart" after a load is the first frame on screen
            // (or decoded, headless): mpv sends it once playback actually begins.
            ffi::MPV_EVENT_PLAYBACK_RESTART => {
                s.restarts += 1;
                patience.jumped(began.elapsed().as_secs_f64());
                if s.first_frame_at.is_none() && s.loaded_at.is_some() {
                    s.first_frame_at = Some(Instant::now());
                }
            }
            ffi::MPV_EVENT_END_FILE => s.ended = end,
            ffi::MPV_EVENT_SHUTDOWN => {
                s.shutdown = true;
                seen.1.notify_all();
                return;
            }
            _ => {}
        }
        seen.1.notify_all();
    }
}

/// The pointer event a client message carries, if it is one of ours.
fn pointer_message(words: Option<&[String]>) -> Option<&str> {
    match words? {
        [who, what] if who == "sinephile" && matches!(what.as_str(), "click" | "move") => {
            Some(what.as_str())
        }
        _ => None,
    }
}

/// A bitrate for the stats panel, in bits per second: Mbit/s from one megabit up,
/// kbit/s below it. A still or near-static picture encodes to a few kbit/s, which
/// one-decimal Mbit/s printed as a misleading "0.0".
pub fn bitrate(bits_per_second: f64) -> String {
    if bits_per_second >= 1e6 {
        format!("{:.1} Mbit/s", bits_per_second / 1e6)
    } else {
        format!("{:.0} kbit/s", bits_per_second / 1e3)
    }
}

#[cfg(test)]
mod bitrate_tests {
    use super::bitrate;

    #[test]
    fn a_low_bitrate_reads_in_kilobits_not_as_zero() {
        assert_eq!(bitrate(4_200_000.0), "4.2 Mbit/s");
        assert_eq!(bitrate(1_000_000.0), "1.0 Mbit/s");
        assert_eq!(bitrate(38_400.0), "38 kbit/s");
        assert_eq!(bitrate(128_000.0), "128 kbit/s");
    }
}

/// A `#RRGGBB` colour as given, or white: anything else would be sent to mpv as is, and a
/// colour mpv cannot read leaves the subtitles unreadable.
pub fn colour_or_white(c: &str) -> String {
    let ok = c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit());
    if ok {
        c.to_ascii_uppercase()
    } else {
        "#FFFFFF".into()
    }
}

#[cfg(test)]
mod colour_tests {
    use super::colour_or_white;

    #[test]
    fn a_colour_mpv_cannot_read_falls_back_to_white() {
        assert_eq!(colour_or_white("#ffd400"), "#FFD400");
        assert_eq!(colour_or_white("yellow"), "#FFFFFF");
        assert_eq!(colour_or_white("#12345"), "#FFFFFF");
        assert_eq!(colour_or_white("#GGGGGG"), "#FFFFFF");
    }
}

/// The picture shapes the panel offers (Phase 16): the file's own, three forced ratios for a
/// file that carries the wrong one, and "fill", which crops instead of showing black bars.
pub const ASPECTS: [&str; 5] = ["auto", "16:9", "4:3", "2.35:1", "fill"];

/// The mpv properties for a shape and a zoom, in the order they are set.
///
/// - A forced ratio goes to `video-aspect-override`; "auto" and "fill" hand the ratio back to
///   the file (`-1`), and anything not in [`ASPECTS`] is treated as "auto" rather than sent on.
/// - "fill" is `panscan` 1: scale until the window is covered, cropping what overflows.
/// - mpv's `video-zoom` is a power of two (1 doubles the picture), so a percentage becomes
///   its base-2 logarithm; the percentage is held to 50…300.
pub fn framing(aspect: &str, zoom_percent: i64) -> [(&'static str, String); 3] {
    let ratio = match aspect {
        "16:9" | "4:3" | "2.35:1" => aspect.to_string(),
        _ => "-1".to_string(),
    };
    let panscan = if aspect == "fill" { "1.0" } else { "0.0" };
    let zoom = (zoom_percent.clamp(50, 300) as f64 / 100.0).log2();
    [
        ("video-aspect-override", ratio),
        ("panscan", panscan.to_string()),
        ("video-zoom", format!("{zoom:.4}")),
    ]
}

#[cfg(test)]
mod framing_tests {
    use super::framing;

    fn values(aspect: &str, zoom: i64) -> [String; 3] {
        framing(aspect, zoom).map(|(_, v)| v)
    }

    #[test]
    fn a_forced_ratio_is_sent_and_anything_else_hands_the_ratio_back_to_the_file() {
        assert_eq!(values("16:9", 100), ["16:9", "0.0", "0.0000"]);
        assert_eq!(values("2.35:1", 100), ["2.35:1", "0.0", "0.0000"]);
        assert_eq!(values("auto", 100), ["-1", "0.0", "0.0000"]);
        assert_eq!(values("21:9; quit", 100), ["-1", "0.0", "0.0000"]);
    }

    #[test]
    fn fill_crops_rather_than_stretching() {
        assert_eq!(values("fill", 100), ["-1", "1.0", "0.0000"]);
    }

    #[test]
    fn zoom_is_a_power_of_two_and_held_to_its_range() {
        assert_eq!(values("auto", 200)[2], "1.0000");
        assert_eq!(values("auto", 50)[2], "-1.0000");
        assert_eq!(values("auto", 10)[2], "-1.0000");
        assert_eq!(values("auto", 9000)[2], format!("{:.4}", 3f64.log2()));
    }
}
