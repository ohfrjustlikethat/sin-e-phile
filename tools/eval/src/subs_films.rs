//! The aligner on real films (Phase 24): `eval subs --films <folder>`.
//!
//! The corpus in `fixtures/subtitles/` is synthetic speech over room noise. A real film has music, shouting and long
//! silences, and only ten minutes of it are heard while its subtitles run for ninety. The folder is the evaluator's
//! own: openly licensed films' sound (`name.flac`, or any file FFmpeg reads) beside their published subtitles
//! (`name.srt`), and `truth.tsv`, a line for each: its name and how far those subtitles are from the sound, in
//! milliseconds (positive: they must move later). Nothing of it is in the repository.
//!
//! Each file is moved by known amounts, and stretched as a release at another frame rate would be; the aligner must put
//! it back within half a second, or leave it alone. Then every film's subtitles are tried on every other film's sound,
//! where anything but a refusal is wrong.

use std::path::Path;

use sinephile_subtitles::plan::ffmpeg_speech;
use subtitle_align::{align, cue, Cue, Options};

use crate::error::EvalError;

/// As much as the app hears (`commands/subtitles.rs`).
const SECONDS: u32 = 600;
/// A line this far from its speech still reads as in step with it.
const NEAR_MS: i64 = 500;
const MOVED_MS: [i64; 11] = [
    0, 1_500, -1_500, 4_000, -4_000, 7_000, 12_000, -12_000, 30_000, -45_000, 90_000,
];
const STRETCHED: [f64; 3] = [25.0 / 23.976, 23.976 / 25.0, 25.0 / 24.0];

struct Film {
    name: String,
    cues: Vec<Cue>,
    speech: Vec<bool>,
    truth: i64,
}

/// How one trial ended: put right, left alone, or moved wrongly by this much.
enum End {
    Right,
    Refused(f64),
    Wrong(i64, f64),
}

fn io(path: &Path, source: std::io::Error) -> EvalError {
    EvalError::Io {
        path: path.display().to_string(),
        source,
    }
}

fn films(folder: &Path, seconds: u32) -> Result<Vec<Film>, EvalError> {
    let list = folder.join("truth.tsv");
    let list = std::fs::read_to_string(&list).map_err(|e| io(&list, e))?;
    let mut out = Vec::new();
    for line in list.lines().filter(|l| !l.trim().is_empty()) {
        let mut at = line.split('\t');
        let (Some(file), Some(truth)) = (at.next(), at.next().and_then(|t| t.parse().ok())) else {
            return Err(EvalError::Missing(format!("a name and a number: {line}")));
        };
        let sound = folder.join(file);
        let srt = sound.with_extension("srt");
        let text = std::fs::read(&srt).map_err(|e| io(&srt, e))?;
        let text = String::from_utf8_lossy(&text).into_owned();
        let format = cue::detect(&text)
            .ok_or_else(|| EvalError::Missing(format!("subtitles in {}", srt.display())))?;
        let speech = ffmpeg_speech(&sound.to_string_lossy(), seconds)
            .ok_or_else(|| EvalError::Missing(format!("sound in {}", sound.display())))?;
        out.push(Film {
            name: sound
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            cues: cue::cues(&text, format),
            speech,
            truth,
        });
    }
    Ok(out)
}

/// `cues` as a release stretched by `scale` and moved by `by` would time them.
fn damaged(cues: &[Cue], scale: f64, by: i64) -> Vec<Cue> {
    let to = |t: i64| ((t as f64 / scale).round() as i64 + by).max(0);
    cues.iter()
        .map(|c| Cue {
            start: to(c.start),
            end: to(c.end),
        })
        .collect()
}

/// The damaged file aligned, and judged by the cues that fall in what was heard.
fn trial(film: &Film, scale: f64, by: i64, heard_ms: i64) -> End {
    let cues = damaged(&film.cues, scale, by);
    match align::align(&film.speech, &cues, &Options::default()) {
        Err(subtitle_align::Refusal::NotConfident(c)) => End::Refused(c),
        Err(_) => End::Refused(0.0),
        Ok(a) => {
            let mut off: Vec<i64> = film
                .cues
                .iter()
                .zip(&cues)
                .filter(|(own, moved)| own.end + film.truth < heard_ms && moved.start > 0)
                .map(|(own, moved)| a.map(moved.start) - (own.start + film.truth))
                .collect();
            off.sort_unstable_by_key(|d| d.abs());
            // Nine lines in ten.
            let worst = off.get(off.len() * 9 / 10).copied().unwrap_or(0);
            if worst.abs() <= NEAR_MS {
                End::Right
            } else {
                End::Wrong(worst, a.confidence)
            }
        }
    }
}

pub fn run(folder: &Path, seconds: Option<u32>) -> Result<bool, EvalError> {
    let seconds = seconds.unwrap_or(SECONDS);
    let films = films(folder, seconds)?;
    let heard = i64::from(seconds) * 1000;
    let (mut right, mut refused, mut wrong) = (0, 0, 0);
    for film in &films {
        let talk = film.speech.iter().filter(|s| **s).count() as f64 / film.speech.len() as f64;
        println!("{} ({:.0}% speech)", film.name, talk * 100.0);
        let moved = MOVED_MS.iter().map(|by| (1.0, *by));
        let stretched = STRETCHED.iter().map(|scale| (*scale, 0));
        for (scale, by) in moved.chain(stretched) {
            let words = match trial(film, scale, by, heard) {
                End::Right => {
                    right += 1;
                    "right".to_string()
                }
                End::Refused(c) => {
                    refused += 1;
                    format!("left alone ({c:.2})")
                }
                End::Wrong(ms, c) => {
                    wrong += 1;
                    format!("WRONG by {ms} ms ({c:.2})")
                }
            };
            println!("  x{scale:.4} {by:+7} ms  {words}");
        }
    }
    let (mut pairs, mut taken) = (0, 0);
    for sound in &films {
        for words in films.iter().filter(|f| f.name != sound.name) {
            pairs += 1;
            if let Ok(a) = align::align(&sound.speech, &words.cues, &Options::default()) {
                taken += 1;
                println!(
                    "{} on {}'s sound: accepted at {:.2}, {:+} ms",
                    words.name, sound.name, a.confidence, a.offset_ms
                );
            }
        }
    }
    println!("right {right}, left alone {refused}, wrong {wrong}; another film's accepted {taken} of {pairs}");
    Ok(wrong == 0 && taken == 0)
}
