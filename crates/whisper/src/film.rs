//! A whole film's speech as subtitle lines (D100): which half minutes to listen to, what to believe of what was
//! heard, and lines a person can read in the time they are up.
//!
//! The model hears 30 seconds at a time and makes words up when no one speaks, so it is only ever given voices
//! ([`crate::voices`]): a window starts just before one and ends in a silence. Where a window had to be cut mid-speech,
//! the next begins where the last whole phrase ended.

use std::io::Read;

use crate::mel::{N_SAMPLES, SAMPLE_RATE};
use crate::timed::{Heard, Phrase};
use crate::voices::{Voices, STEP};
use crate::WhisperError;

/// Steps the model hears at once.
const WINDOW: usize = N_SAMPLES / STEP;
/// Steps in a time.
const fn steps(ms: usize) -> usize {
    ms * SAMPLE_RATE / 1000 / STEP
}
/// A window starts this long before the voice, so its first sound is not cut.
const LEAD: usize = steps(220);
/// A silence this long ends a window: the model fills long silences with words of its own.
const PAUSE: usize = steps(3_000);
/// A voice shorter than this is a knock.
const KNOCK: usize = steps(130);
/// How much film is held at once, and how little before more is read.
const HELD: usize = steps(90_000);
const LOW: usize = steps(45_000);
/// Less sure of its words than this (the mean log probability), the model is guessing at a sound. Chosen on two films
/// with `eval film-speech`: over music and engines nearly every phrase it wrote is below, and 1 real one in 300.
const GUESSING: f32 = -1.0;
/// This many times running, it is a sound the model cannot make out. People do say things twice.
const AGAIN: usize = 3;

/// One subtitle line's words and times, in milliseconds of the film.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub start: i64,
    pub end: i64,
    pub text: String,
}

/// What hears a window: the model, or a test's stand-in.
pub trait Ears {
    /// `samples`: 16 kHz mono, at most 30 s.
    fn hear(&mut self, samples: &[f32]) -> Result<Heard, WhisperError>;
}

impl Ears for crate::timed::Timed {
    fn hear(&mut self, samples: &[f32]) -> Result<Heard, WhisperError> {
        crate::timed::Timed::hear(self, samples)
    }
}

/// The next stretch to listen to from step `from`, as steps of the trace: from just before the next voice to the last
/// silence that fits, or a full window when they never pause. `None` when no one speaks any more.
pub fn next_window(speech: &[bool], from: usize) -> Option<(usize, usize)> {
    let mut voice = from + speech.get(from..)?.iter().position(|s| *s)?;
    while speech[voice..].iter().take_while(|s| **s).count() < KNOCK {
        let quiet = voice + speech[voice..].iter().position(|s| !*s)?;
        voice = quiet + speech[quiet..].iter().position(|s| *s)?;
    }
    let start = voice.saturating_sub(LEAD).max(from);
    let limit = (start + WINDOW).min(speech.len());
    let (mut quiet, mut end) = (0, None);
    for (at, voiced) in speech.iter().enumerate().take(limit).skip(voice) {
        if *voiced {
            quiet = 0;
            continue;
        }
        quiet += 1;
        if quiet == LEAD {
            end = Some(at + 1);
        }
        if quiet >= PAUSE {
            break;
        }
    }
    // All of it to the end of the film, or to a cut mid-speech, when no silence was long enough to end on.
    Some((start, end.unwrap_or(limit)))
}

/// What stopped a film's listening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The sound ran out: the whole film was heard.
    Complete,
    /// The caller said stop.
    Stopped,
}

/// Listen to `sound` (16 kHz mono, 16-bit little endian, as FFmpeg writes it), which starts at `from_ms` of the film.
///
/// `heard` is given each window's lines and how far into the film it got, as soon as it is heard, and says whether to
/// go on.
pub fn listen(
    mut sound: impl Read,
    from_ms: i64,
    voices: &mut impl Voices,
    ears: &mut impl Ears,
    mut heard: impl FnMut(Vec<Line>, i64) -> bool,
) -> Result<Ended, WhisperError> {
    let ms = |step: usize| (step * STEP * 1000 / SAMPLE_RATE) as i64;
    // The sound held, whether someone speaks in each step of it, and how many steps came before it.
    let (mut held, mut speech): (Vec<f32>, Vec<bool>) = (Vec::new(), Vec::new());
    let (mut before, mut at, mut over) = (0, 0, false);
    loop {
        if !over && speech.len() < at + LOW {
            held.drain(..at * STEP);
            speech.drain(..at);
            before += at;
            at = 0;
            over = !fill(&mut sound, &mut held, HELD * STEP)?;
            speech.extend(voices.next(&held[speech.len() * STEP..]));
        }
        let Some((start, end)) = next_window(&speech, at) else {
            at = speech.len();
            if !heard(vec![], from_ms + ms(before + at)) {
                return Ok(Ended::Stopped);
            }
            if over {
                return Ok(Ended::Complete);
            }
            continue;
        };
        // The voice is near the end of what is held: hold more first.
        if !over && start + WINDOW > speech.len() {
            at = start;
            continue;
        }
        let window = ears.hear(&held[start * STEP..end * STEP])?;
        let from = from_ms + ms(before + start);
        let lines = believed(&window, from, from_ms + ms(before + end));
        // Cut mid-speech, or lost its way: on from the last whole phrase, if there was one worth the going back.
        let whole = window
            .phrases
            .last()
            .map(|p| start + (p.end * SAMPLE_RATE as f32) as usize / STEP);
        at = match whole {
            Some(to) if (window.stuck || speech[end - 1]) && to > start + WINDOW / 6 => to.min(end),
            _ => end,
        };
        if !heard(lines, from_ms + ms(before + at)) {
            return Ok(Ended::Stopped);
        }
    }
}

/// Read until `held` has `samples` or the sound is over (its last part step filled up with silence). False when it is
/// over.
fn fill(sound: &mut impl Read, held: &mut Vec<f32>, samples: usize) -> Result<bool, WhisperError> {
    let mut bytes = vec![0u8; samples.saturating_sub(held.len()) * 2];
    let mut got = 0;
    while got < bytes.len() {
        match sound.read(&mut bytes[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(WhisperError::Inference(format!("the film's sound: {e}"))),
        }
    }
    held.extend(
        bytes[..got]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| f32::from(i16::from_le_bytes(*c)) / 32768.0),
    );
    held.resize(held.len().next_multiple_of(STEP), 0.0);
    Ok(got == bytes.len())
}

/// The lines worth showing of what was heard in a window from `from` to `to`: not what the model was guessing at, nor
/// what it said again and again, nor a line without a letter or a digit.
fn believed(window: &Heard, from: i64, to: i64) -> Vec<Line> {
    let plain = |p: &Phrase| -> String {
        let text = p.text.to_lowercase();
        text.chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .collect()
    };
    let mut out = Vec::new();
    let mut rest = window.phrases.as_slice();
    while let Some(first) = rest.first() {
        let again = rest.iter().take_while(|p| plain(p) == plain(first)).count();
        if again < AGAIN {
            let sure = rest[..again].iter().filter(|p| p.sureness >= GUESSING);
            out.extend(sure.map(|p| Line {
                start: from + (p.start * 1000.0).round() as i64,
                end: (from + (p.end * 1000.0).round() as i64).min(to),
                text: p.text.clone(),
            }));
        }
        rest = &rest[again..];
    }
    out.retain(|l| l.end > l.start && l.text.chars().any(char::is_alphanumeric));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timed::Phrase;

    fn trace(runs: &[(bool, usize)]) -> Vec<bool> {
        runs.iter()
            .flat_map(|(on, n)| std::iter::repeat_n(*on, *n))
            .collect()
    }

    #[test]
    fn a_window_starts_before_the_voice_and_ends_in_a_silence() {
        // A knock, two sentences a second apart, then a long quiet.
        let t = trace(&[
            (false, 50),
            (true, KNOCK - 1),
            (false, 100),
            (true, 60),
            (false, 30),
            (true, 90),
            (false, 600),
        ]);
        let voice = 50 + KNOCK - 1 + 100;
        let (start, end) = next_window(&t, 0).unwrap();
        assert_eq!(start, voice - LEAD);
        let last = voice + 60 + 30 + 90;
        assert!(
            (last..last + 10).contains(&end),
            "{end}: with the last word, without the quiet"
        );
        assert_eq!(next_window(&t, end), None);
    }

    #[test]
    fn a_window_never_outgrows_what_the_model_hears() {
        // Sentence after sentence with half a second between, for two minutes: cut at the last pause that fits.
        let t: Vec<bool> = (0..3_750).map(|i| i % 125 < 109).collect();
        let (start, end) = next_window(&t, 0).unwrap();
        assert!(end - start <= WINDOW);
        assert!(!t[end - 1] && end - start > WINDOW - 125, "{end}");
        // No pause at all: a full window.
        assert_eq!(next_window(&[true; 3_750], 0), Some((0, WINDOW)));
    }

    /// Tells the tone from the quiet, and that it is given every step once.
    struct Tone;
    impl Voices for Tone {
        fn next(&mut self, samples: &[f32]) -> Vec<bool> {
            assert_eq!(samples.len() % STEP, 0);
            samples.chunks(STEP).map(|c| c[0].abs() > 0.1).collect()
        }
    }

    /// Hears a phrase for each run of tone, at its time.
    struct Echo {
        windows: Vec<usize>,
        stuck_first: bool,
    }
    impl Ears for Echo {
        fn hear(&mut self, samples: &[f32]) -> Result<Heard, WhisperError> {
            self.windows.push(samples.len() / STEP);
            let on: Vec<bool> = samples.chunks(STEP).map(|c| c[0].abs() > 0.1).collect();
            let seconds = |step: usize| (step * STEP) as f32 / SAMPLE_RATE as f32;
            let mut phrases = vec![];
            let mut i = 0;
            while i < on.len() {
                if !on[i] {
                    i += 1;
                    continue;
                }
                let end = (i..on.len()).find(|j| !on[*j]).unwrap_or(on.len());
                phrases.push(Phrase {
                    start: seconds(i),
                    end: seconds(end),
                    text: format!("Phrase {} of window {}.", phrases.len(), self.windows.len()),
                    sureness: -0.2,
                });
                i = end;
            }
            let stuck = self.stuck_first && self.windows.len() == 1;
            if stuck {
                phrases.truncate(3);
            }
            Ok(Heard { phrases, stuck })
        }
    }

    fn sound(t: &[bool]) -> Vec<u8> {
        t.iter()
            .flat_map(|on| std::iter::repeat_n(if *on { 9_000i16 } else { 0 }, STEP))
            .flat_map(i16::to_le_bytes)
            .collect()
    }
    fn echo(stuck_first: bool) -> Echo {
        Echo {
            windows: vec![],
            stuck_first,
        }
    }

    #[test]
    fn every_phrase_of_a_long_film_is_heard_once_at_its_time() {
        // Six minutes: two seconds of speech in every five, and two minutes in the middle where no one speaks.
        let quiet = 3_750..7_500;
        let t: Vec<bool> = (0..11_250)
            .map(|i| i % 150 < 60 && !quiet.contains(&i))
            .collect();
        let mut ears = echo(false);
        let (mut lines, mut upto) = (vec![], vec![]);
        let ended = listen(
            sound(&t).as_slice(),
            60_000,
            &mut Tone,
            &mut ears,
            |l, at| {
                lines.extend(l);
                upto.push(at);
                true
            },
        )
        .unwrap();
        assert_eq!(ended, Ended::Complete);
        let starts: Vec<i64> = lines.iter().map(|l| l.start).collect();
        let want: Vec<i64> = (0..11_250)
            .step_by(150)
            .filter(|i| !quiet.contains(i))
            .map(|i| 60_000 + i as i64 * 32)
            .collect();
        assert_eq!(starts, want);
        assert!(lines.iter().all(|l| l.end - l.start == 1_920), "{lines:?}");
        assert!(ears.windows.iter().all(|w| *w <= WINDOW));
        assert!(upto.is_sorted(), "{upto:?}");
        assert_eq!(upto.last(), Some(&420_000), "the whole of it");
    }

    #[test]
    fn one_that_lost_its_way_goes_on_from_its_last_whole_phrase() {
        let t: Vec<bool> = (0..1_875).map(|i| i % 125 < 60).collect();
        let mut lines = vec![];
        listen(
            sound(&t).as_slice(),
            0,
            &mut Tone,
            &mut echo(true),
            |l, _| {
                lines.extend(l);
                true
            },
        )
        .unwrap();
        let starts: Vec<i64> = lines.iter().map(|l| l.start).collect();
        assert_eq!(starts, (0..15).map(|i| i * 4_000).collect::<Vec<_>>());
    }

    #[test]
    fn it_stops_when_told() {
        let t = vec![true; 3_750];
        let mut ears = echo(false);
        let ended = listen(sound(&t).as_slice(), 0, &mut Tone, &mut ears, |_, _| false).unwrap();
        assert_eq!((ended, ears.windows.len()), (Ended::Stopped, 1));
    }

    fn said(texts: &[&str], sureness: f32) -> Heard {
        Heard {
            phrases: texts
                .iter()
                .enumerate()
                .map(|(i, t)| Phrase {
                    start: 1.0 + i as f32,
                    end: 2.0 + i as f32,
                    text: t.to_string(),
                    sureness,
                })
                .collect(),
            stuck: false,
        }
    }

    #[test]
    fn what_it_was_guessing_at_is_not_shown() {
        assert!(believed(&said(&["Thank you."], -1.4), 0, 9_000).is_empty());
        assert!(believed(&said(&["..."], -0.1), 0, 9_000).is_empty());
        assert_eq!(
            believed(&said(&["Thank you."], -0.3), 500, 9_000)[0].start,
            1_500
        );
    }

    #[test]
    fn what_is_said_three_times_running_was_not_said() {
        let heard = said(
            &["Where?", "Get out.", "get out!", "Get out", "Now.", "Now."],
            -0.2,
        );
        let texts: Vec<String> = believed(&heard, 0, 9_000)
            .into_iter()
            .map(|l| l.text)
            .collect();
        assert_eq!(
            texts,
            ["Where?", "Now.", "Now."],
            "a person does say a thing twice"
        );
    }
}
