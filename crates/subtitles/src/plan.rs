//! What subtitle to show when a film opens, ready to hand to the player (SPEC.md Phase 10:
//! "Subtitles are in sync on the first frame, always, with no user action").
//!
//! 1. **What this show was last watched with**, if it is an episode: the same subtitles, or none (Appendix F, I05).
//! 2. **Whether at all.** With the film's audio in one of the viewer's languages, none —
//!    unless they asked for subtitles always. A foreign film gets them without asking.
//! 3. **Which** — [`crate::fetch::pick`]: embedded first, then files, then a download. Never one the viewer passed
//!    over for the next (I11).
//! 4. **In step** — an embedded track already is. Anything else is aligned to the film's
//!    speech where the tier allows it (§8: Tier 1+), else scaled by the film's length
//!    (Tier 0), and written to `cache/subtitles/aligned/` so the original is untouched.
//! 5. **The viewer's nudge** for this file and this subtitle, from last time.
//! 6. **A second language beside it** (I06), from what the film has.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use sinephile_persistence::repositories::SubtitleRepository;
use sinephile_persistence::Db;
use subtitle_align::{align_text, cue, scale_from_duration, Options};

use crate::fetch::{self, pick, FetchError, Provider};
use crate::{files, hash, Found, Origin};

/// An embedded track, as the player lists it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Track {
    pub id: i64,
    pub language: Option<String>,
    /// Its name in the file ("Commentary", "English (SDH)").
    pub title: Option<String>,
    pub forced: bool,
    /// The file marks it as describing the sounds too.
    pub sdh: bool,
}

/// What the viewer wants.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wants {
    /// Subtitle languages, most preferred first (BCP 47 primary subtags).
    pub languages: Vec<String>,
    /// Show subtitles even when the audio is in one of `languages`.
    pub always: bool,
    /// A second language shown with the first (Appendix F, I06).
    pub second: Option<String>,
    /// With the sounds described too, for the deaf and hard of hearing, where there is a choice.
    pub sdh: bool,
    /// How this show was last watched (I05); nothing for a film.
    pub before: Before,
}

/// What a show's subtitles were when it was last watched (Appendix F, I05).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Before {
    /// Turned off by hand.
    pub off: bool,
    pub language: Option<String>,
    pub title: Option<String>,
    /// The shift given to them, for the next episode's that nothing has put in step.
    pub delay_ms: i64,
}

/// How a subtitle that is not embedded is put in step.
#[derive(Clone, Copy)]
pub enum Alignment<'a> {
    /// Against the film's speech (Tier 1+).
    Speech(&'a dyn Speech),
    /// By the film's length, in milliseconds (Tier 0).
    Duration(Option<i64>),
}

/// Where the film's speech comes from: FFmpeg in the app ([`ffmpeg_speech`]), a
/// synthetic trace in tests. Called only when a subtitle needs aligning.
pub trait Speech: Sync {
    fn speech(&self) -> Option<Vec<bool>>;
}

pub type Asked<'a, T> = Pin<Box<dyn Future<Output = Option<T>> + Send + 'a>>;

/// What a stream is asked for that a file on this PC has by itself (Appendix F, I53). Both cost the stream something,
/// so each is asked only when its answer decides which subtitles are shown.
pub trait Stream: Sync {
    /// The hash OpenSubtitles knows the film by ([`hash::movie_hash`]), from its length and its two ends.
    fn hash(&self) -> Asked<'_, String>;
    /// File `index` of its torrent, brought to this PC.
    fn fetch(&self, index: u32) -> Asked<'_, PathBuf>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Show {
    Off {
        why: String,
    },
    Embedded {
        track_id: i64,
    },
    File {
        path: PathBuf,
        language: Option<String>,
        /// Put in step with the film's speech, or made from it: a shift given to other subtitles is not for these.
        in_step: bool,
        /// What alignment did, in words, for the log and the expert eye.
        note: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub show: Show,
    /// What it is, for its name in the player's list; nothing when off.
    pub chosen: Option<Found>,
    /// The second language's (I06): never [`Show::Off`].
    pub second: Option<(Found, Show)>,
    /// The other files beside the film: a person may want one of these instead.
    pub others: Vec<Found>,
    /// The file's identity for nudges: its hash, else its address.
    pub file_key: String,
    /// Which subtitle, for nudges.
    pub subtitle_key: Option<String>,
    /// Its language, and its track's name if it is one.
    pub language: Option<String>,
    pub title: Option<String>,
    /// The saved nudge, in milliseconds (positive: later).
    pub nudge_ms: i64,
}

/// Everything known about the film when it opens.
pub struct Film<'a> {
    /// What the player opened: a path or a URL.
    pub target: &'a str,
    /// The file on disk, if it is one (for its folder and its hash).
    pub local: Option<&'a Path>,
    /// What a stream's nudges are kept by: its torrent and file, since its address changes. `None`: its address.
    pub key: Option<String>,
    /// The selected audio track's language.
    pub audio_language: Option<&'a str>,
    pub tracks: Vec<Track>,
    /// The files of its torrent, (index, path), and which of them is the film.
    pub torrent: Vec<(u32, String)>,
    pub file_index: u32,
    pub stream: Option<&'a dyn Stream>,
}

impl<'a> Film<'a> {
    /// A film on this PC.
    pub fn on_disk(path: &'a Path, target: &'a str) -> Self {
        Self {
            target,
            local: Some(path),
            key: None,
            audio_language: None,
            tracks: vec![],
            torrent: vec![],
            file_index: 0,
            stream: None,
        }
    }
}

/// The track of `tracks` a person meant when they chose (`language`, `title`) in another episode: the same name in the
/// same language, else the first full one in that language, else the same name where no language is given.
pub fn same_track<'a>(
    tracks: &'a [Track],
    language: Option<&str>,
    title: Option<&str>,
) -> Option<&'a Track> {
    let speaks = |t: &&Track| match (language, t.language.as_deref()) {
        (Some(a), Some(b)) => same(a, b),
        (None, None) => true,
        _ => false,
    };
    let named = |t: &&Track| title.is_some() && t.title.as_deref() == title;
    tracks.iter().find(|t| speaks(t) && named(t)).or_else(|| {
        language?;
        tracks.iter().filter(speaks).min_by_key(|t| t.forced)
    })
}

/// What to show when `film` opens, and what else is beside it.
#[allow(clippy::too_many_arguments)]
pub async fn plan<P: Provider>(
    db: &Db,
    data: &Path,
    provider: Option<&P>,
    film: &Film<'_>,
    wants: &Wants,
    alignment: Alignment<'_>,
    today: &str,
) -> Result<Plan, FetchError> {
    let mut plan = decide(db, data, provider, film, wants, alignment, today).await?;
    let shown = [
        plan.chosen.as_ref(),
        plan.second.as_ref().map(|(found, _)| found),
    ];
    plan.others = here(film)
        .into_iter()
        .filter(|f| matches!(f.origin, Origin::Sidecar { .. }))
        .filter(|f| !shown.contains(&Some(f)))
        .collect();
    Ok(plan)
}

#[allow(clippy::too_many_arguments)]
async fn decide<P: Provider>(
    db: &Db,
    data: &Path,
    provider: Option<&P>,
    film: &Film<'_>,
    wants: &Wants,
    alignment: Alignment<'_>,
    today: &str,
) -> Result<Plan, FetchError> {
    let on_disk = film.local.and_then(|p| hash::of_file(p).ok().flatten());
    let file_key = on_disk
        .clone()
        .or_else(|| film.key.clone())
        .unwrap_or_else(|| film.target.to_string());
    let off = |why: &str| Plan {
        show: Show::Off { why: why.into() },
        chosen: None,
        second: None,
        others: vec![],
        file_key: file_key.clone(),
        subtitle_key: None,
        language: None,
        title: None,
        nudge_ms: 0,
    };
    let before = &wants.before;
    if before.off {
        return Ok(off("turned off for this show"));
    }

    let repo = SubtitleRepository::new(db);
    let rejected = repo.rejected(&file_key).await?;
    let local: Vec<Found> = here(film)
        .into_iter()
        .filter(|f| !rejected.contains(&f.origin.key()))
        .collect();
    let search = |languages: Vec<String>| {
        let (local, rejected) = (local.clone(), &rejected);
        let (file_key, on_disk) = (&file_key, on_disk.clone());
        async move {
            // A stream is asked for its hash only when nothing in it will do.
            let media = match (on_disk, film.stream) {
                (Some(h), _) => Some(h),
                (None, Some(s))
                    if provider.is_some() && crate::worth_fetching(&local, &languages) =>
                {
                    s.hash().await
                }
                _ => None,
            };
            let found = pick(
                db,
                provider,
                data,
                media.as_deref(),
                local,
                fetch::Asked {
                    languages: &languages,
                    rejected,
                    sdh: wants.sdh,
                    today,
                },
            )
            .await;
            // Ones made on this PC stand in when a person's are not to be had: none found, the provider not
            // answering, or only a forced track, which is not a film's subtitles.
            let made = crate::made::of(data, file_key, &languages)
                .filter(|m| !rejected.contains(&m.origin.key()));
            match (found, made) {
                (Ok(Some(f)), _) if !f.forced => Ok(Some(f)),
                (_, Some(made)) => Ok(Some(made)),
                (found, None) => found,
            }
        }
    };

    // As the show was last watched: the very track, or any in its language.
    let mut chosen = None;
    if let Some(language) = &before.language {
        let kept: Vec<Track> = film
            .tracks
            .iter()
            .filter(|t| !rejected.contains(&Origin::Embedded { track_id: t.id }.key()))
            .cloned()
            .collect();
        chosen = match same_track(&kept, Some(language), before.title.as_deref()) {
            Some(t) if !t.forced || before.title == t.title => Some(embedded(t)),
            _ => search(vec![primary(language)]).await.unwrap_or_default(),
        };
    }
    let as_before = chosen.is_some();
    let chosen = match chosen {
        Some(f) => f,
        None => {
            if let Some(audio) = film.audio_language {
                if !wants.always && wants.languages.iter().any(|l| same(l, audio)) {
                    return Ok(off("the audio is in your language"));
                }
            }
            match search(wants.languages.clone()).await? {
                Some(f) => f,
                None => return Ok(off("no subtitles in your languages")),
            }
        }
    };

    let Some(show) = ready(film, data, &chosen, &file_key, alignment).await else {
        return Ok(off("the subtitles in the torrent could not be fetched"));
    };
    let subtitle_key = chosen.origin.key();
    let in_step = matches!(&show, Show::File { in_step: true, .. });
    let nudge_ms = match repo.nudge(&file_key, &subtitle_key).await? {
        Some(ms) => ms,
        None if as_before && !in_step => before.delay_ms,
        None => 0,
    };
    let title = match &chosen.origin {
        Origin::Embedded { track_id } => film
            .tracks
            .iter()
            .find(|t| t.id == *track_id)
            .and_then(|t| t.title.clone()),
        _ => None,
    };
    let second = match &wants.second {
        Some(l) if chosen.language.as_deref().is_none_or(|c| !same(c, l)) => {
            let others: Vec<Found> = local.into_iter().filter(|f| *f != chosen).collect();
            let found = crate::choose(&others, &[primary(l)], wants.sdh)
                .cloned()
                .or_else(|| crate::made::of(data, &file_key, &[primary(l)]));
            match found {
                Some(f) => ready(film, data, &f, &file_key, alignment)
                    .await
                    .map(|show| (f, show)),
                None => None,
            }
        }
        _ => None,
    };
    Ok(Plan {
        show,
        second,
        file_key,
        subtitle_key: Some(subtitle_key),
        language: chosen.language.clone(),
        chosen: Some(chosen),
        others: vec![],
        title,
        nudge_ms,
    })
}

fn embedded(t: &Track) -> Found {
    Found {
        origin: Origin::Embedded { track_id: t.id },
        language: t.language.as_deref().map(primary),
        forced: t.forced,
        sdh: t.sdh || t.title.as_deref().is_some_and(files::title_says_sdh),
    }
}

/// What the film comes with: the tracks in it, the files beside it, the files in its torrent.
fn here(film: &Film<'_>) -> Vec<Found> {
    let mut out: Vec<Found> = film.tracks.iter().map(embedded).collect();
    if let Some(path) = film.local {
        let names: Vec<String> = path
            .parent()
            .and_then(|d| std::fs::read_dir(d).ok())
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .collect();
        out.extend(files::beside(&path.to_string_lossy(), &names));
    }
    out.extend(files::in_torrent(film.file_index, &film.torrent));
    out
}

/// `found`, as something the player can be given. `None`: it is in the torrent and could not be fetched.
async fn ready(
    film: &Film<'_>,
    data: &Path,
    found: &Found,
    file_key: &str,
    alignment: Alignment<'_>,
) -> Option<Show> {
    Some(match &found.origin {
        Origin::Embedded { track_id } => Show::Embedded {
            track_id: *track_id,
        },
        Origin::Sidecar { path } => in_step(data, Path::new(path), found, file_key, alignment),
        Origin::Downloaded { relative_path, .. } => {
            in_step(data, &data.join(relative_path), found, file_key, alignment)
        }
        Origin::Made { relative_path } => Show::File {
            path: data.join(relative_path),
            language: found.language.clone(),
            in_step: true,
            note: "made on this PC, in step already".into(),
        },
        Origin::Torrent { file_index, .. } => {
            let path = film.stream?.fetch(*file_index).await?;
            in_step(data, &path, found, file_key, alignment)
        }
    })
}

/// A subtitle file the viewer chose (downloaded from the offers, or loaded from disk),
/// aligned to the film if it can be, as a file the player can load (Phase 16). `again`:
/// "align again" — the same, run afresh.
pub fn prepare(
    data: &Path,
    path: &Path,
    language: Option<String>,
    file_key: &str,
    alignment: Alignment<'_>,
) -> Show {
    let found = Found {
        origin: Origin::Sidecar {
            path: path.to_string_lossy().into_owned(),
        },
        language,
        forced: false,
        sdh: false,
    };
    in_step(data, path, &found, file_key, alignment)
}

/// The subtitle at `path`, aligned if it can be, as a file the player can load.
fn in_step(
    data: &Path,
    path: &Path,
    found: &Found,
    file_key: &str,
    alignment: Alignment<'_>,
) -> Show {
    let language = found.language.clone();
    let original = |note: &str| Show::File {
        path: path.to_path_buf(),
        language: language.clone(),
        in_step: false,
        note: note.into(),
    };
    let Ok(bytes) = std::fs::read(path) else {
        return original("could not be read; loaded as it is");
    };
    let text = decode(&bytes);
    let Some(format) = cue::detect(&text) else {
        return original("format not recognised; loaded as it is");
    };
    let (fixed, in_step, note) = match alignment {
        Alignment::Speech(source) => match source.speech() {
            None => return original("no audio to align to; loaded as it is"),
            Some(speech) => match align_text(&text, &speech, &Options::default()) {
                Ok((fixed, a)) => {
                    let split = a
                        .split
                        .map(|s| format!(", then {:+} ms from {} ms", s.offset_ms, s.at_ms))
                        .unwrap_or_default();
                    (
                        fixed,
                        true,
                        format!(
                            "aligned: scale {:.5}, offset {:+} ms{split}, confidence {:.2}",
                            a.scale, a.offset_ms, a.confidence
                        ),
                    )
                }
                // Refusing is the point: an unconfident shift is worse than none.
                Err(why) => return original(&format!("not aligned ({why}); loaded as it is")),
            },
        },
        Alignment::Duration(media_ms) => {
            let cues = cue::cues(&text, format);
            match media_ms.and_then(|ms| scale_from_duration(&cues, ms)) {
                Some(scale) => (
                    cue::retime(&text, format, |t| (t as f64 * scale).round() as i64),
                    false,
                    format!("scaled by {scale:.5} to fit the film's length"),
                ),
                None => return original("fits the film's length; loaded as it is"),
            }
        }
    };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("srt");
    let key = found.origin.key();
    let key = key.strip_suffix(&format!(".{ext}")).unwrap_or(&key);
    let name: String = format!("{file_key}-{key}")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let out = data
        .join("cache")
        .join("subtitles")
        .join("aligned")
        .join(format!("{name}.{ext}"));
    let written = out
        .parent()
        .map(std::fs::create_dir_all)
        .transpose()
        .and_then(|_| std::fs::write(&out, fixed));
    match written {
        Ok(()) => Show::File {
            path: out,
            language,
            in_step,
            note,
        },
        Err(e) => original(&format!(
            "could not save the aligned copy ({e}); loaded as it is"
        )),
    }
}

/// Subtitle files are UTF-8 (with or without a BOM), UTF-16 from some editors, or an old
/// single-byte code page; the last is read as Windows-1252's Latin-1 subset, which is right
/// for most Western files and never fails.
fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

/// A language as the app names it (`en`), from any of the ways files and players do (`eng`, `en-GB`).
pub fn primary(l: &str) -> String {
    // mpv reports ISO 639-2 ("eng"); files and prefs use 639-1 ("en").
    let l = l.to_ascii_lowercase();
    let two = match l.as_str() {
        "eng" => "en",
        "fre" | "fra" => "fr",
        "ger" | "deu" => "de",
        "spa" => "es",
        "ita" => "it",
        "jpn" => "ja",
        "hin" => "hi",
        "por" => "pt",
        "dut" | "nld" => "nl",
        "kor" => "ko",
        "chi" | "zho" => "zh",
        "rus" => "ru",
        other => other.split(['-', '_']).next().unwrap_or(other),
    };
    two.to_string()
}

fn same(a: &str, b: &str) -> bool {
    primary(a) == primary(b)
}

/// FFmpeg, set to write a film's sound to its output as 16 kHz mono, 16-bit: from `from` to `to` milliseconds of it
/// (the end, if `None`), of the stream FFmpeg numbers `stream` (its own choice, if `None`).
pub fn ffmpeg_sound(
    target: &str,
    stream: Option<u32>,
    from: i64,
    to: Option<i64>,
) -> std::process::Command {
    let seconds = |ms: i64| format!("{:.3}", ms as f64 / 1000.0);
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.args(["-nostdin", "-v", "error"]);
    if from > 0 {
        cmd.args(["-ss", &seconds(from)]);
    }
    if let Some(to) = to {
        cmd.args(["-t", &seconds((to - from).max(0))]);
    }
    cmd.args(["-i", target]);
    if let Some(stream) = stream {
        cmd.args(["-map", &format!("0:{stream}")]);
    }
    cmd.args(["-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "-"]);
    // A console program started from the windowed release build opens a console window
    // of its own unless told not to (found in Phase 12; thumbs.rs already did this).
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// The film's speech from FFmpeg: the first `seconds` of the default audio track, 16 kHz
/// mono, through the speech detector. `None` if FFmpeg cannot read it.
pub fn ffmpeg_speech(target: &str, seconds: u32) -> Option<Vec<bool>> {
    let out = ffmpeg_sound(target, None, 0, Some(i64::from(seconds) * 1000))
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    let samples: Vec<f32> = out
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| f32::from(i16::from_le_bytes(*c)) / 32768.0)
        .collect();
    Some(subtitle_align::vad::speech(&samples, 16_000))
}

/// [`ffmpeg_speech`] as a [`Speech`] source.
pub struct Ffmpeg<'a> {
    pub target: &'a str,
    pub seconds: u32,
}

impl Speech for Ffmpeg<'_> {
    fn speech(&self) -> Option<Vec<bool>> {
        ffmpeg_speech(self.target, self.seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_whatever_its_encoding() {
        assert_eq!(decode(b"\xEF\xBB\xBFhi"), "hi");
        assert_eq!(decode(&[0xFF, 0xFE, b'h', 0, b'i', 0]), "hi");
        assert_eq!(decode(b"caf\xE9"), "café", "Latin-1 never fails");
        assert_eq!(decode("café".as_bytes()), "café");
    }

    #[test]
    fn mpv_languages_meet_file_languages() {
        assert!(same("eng", "en"));
        assert!(same("fra", "fr-CA"));
        assert!(!same("eng", "fr"));
    }
}
