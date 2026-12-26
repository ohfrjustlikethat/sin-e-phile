//! `eval film-speech` (Phase 23, D100): subtitles made on the PC against a film's published ones.
//!
//!     eval film-speech --model DIR --films DIR [--only NAME] [--from SECONDS] [--threads N] [--show]
//!                      [--language en [--translate]]
//!
//! DIR holds, for each film, `name.flac` (or any sound FFmpeg reads) and `name.srt`, the published English subtitles.
//! `--from` says where in the film the sound starts, when it is an excerpt (600 for the set in docs/eval-results.md).
//!
//! What is measured, and what it can say:
//! - **words found**: how many of the published words were heard, in order. Published subtitles are shortened speech,
//!   so this is the fair measure of what a reader would miss.
//! - **words added**: heard words the published file does not have. Some were spoken and left out of it; the rest are
//!   the model's own.
//! - **on time**: of the lines whose first word is also a published line's first word, how far apart they start, as
//!   the published file stands and without its own offset (many are timed to another copy of the film).
//! - **the cost**: seconds of work for a minute of film.

use std::path::{Path, PathBuf};
use std::time::Instant;

use sinephile_whisper::film::{self, Line};
use sinephile_whisper::timed::{Task, Timed};
use sinephile_whisper::voices::Syllables;

use crate::error::EvalError;

/// A word, when it is said, and whether it opens its line.
#[derive(Debug, Clone, PartialEq)]
struct Word {
    text: String,
    at: i64,
    opens: bool,
}

fn missing(e: impl std::fmt::Display) -> EvalError {
    EvalError::Missing(e.to_string())
}

pub fn run(args: &[String]) -> Result<bool, EvalError> {
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
    };
    let model = value("--model").ok_or_else(|| missing("--model DIR"))?;
    let films = PathBuf::from(value("--films").ok_or_else(|| missing("--films DIR"))?);
    let from: i64 = value("--from").and_then(|s| s.parse().ok()).unwrap_or(0);
    let threads: usize = value("--threads").and_then(|s| s.parse().ok()).unwrap_or(6);
    let started = Instant::now();
    let mut ears = Timed::load(Path::new(model), threads).map_err(missing)?;
    println!(
        "film-speech: {model} on {threads} threads, loaded in {:.1?}",
        started.elapsed()
    );
    if let Some(language) = value("--language") {
        let task = if args.iter().any(|a| a == "--translate") {
            Task::Translate
        } else {
            Task::Transcribe
        };
        // `any`: as for a film whose file does not say, decided from its speech, each film afresh.
        if language != "any" {
            ears.expect(language, task).map_err(missing)?;
        }
    }
    let mut names: Vec<PathBuf> = std::fs::read_dir(&films)
        .map_err(missing)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "srt"))
        .collect();
    names.sort();
    let mut all = Score::default();
    for srt in names {
        let name = srt
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if value("--only").is_some_and(|only| !only.split(',').any(|o| o == name)) {
            continue;
        }
        let Some(sound) = ["flac", "wav", "mp4", "mkv", "webm"]
            .iter()
            .map(|e| srt.with_extension(e))
            .find(|p| p.is_file())
        else {
            continue;
        };
        let published = read_srt(&String::from_utf8_lossy(
            &std::fs::read(&srt).map_err(missing)?,
        ));
        let mut child = std::process::Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(&sound)
            .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "-"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .map_err(missing)?;
        let from = if name == "tears-of-steel" {
            0
        } else {
            from * 1000
        };
        if value("--language").is_some_and(|l| l == "any") {
            ears.expect_any().map_err(missing)?;
        }
        let started = Instant::now();
        let (mut lines, mut upto) = (Vec::new(), from);
        film::listen(
            child.stdout.take().expect("piped"),
            from,
            &mut Syllables,
            &mut ears,
            |heard, at| {
                lines.extend(heard);
                upto = at;
                true
            },
        )
        .map_err(missing)?;
        let _ = child.wait();
        let took = started.elapsed().as_secs_f64();
        let inside: Vec<Line> = published
            .into_iter()
            .filter(|l| l.start >= from && l.end <= upto)
            .collect();
        if args.iter().any(|a| a == "--show") {
            side_by_side(&inside, &lines);
        }
        let mut score = compare(&words(&inside), &words(&lines));
        score.minutes = (upto - from) as f64 / 60_000.0;
        score.seconds = took;
        println!("  {name:<16} {score}");
        all.add(score);
    }
    println!("  {:<16} {all}", "together");
    Ok(true)
}

/// The two files, minute by minute, to read.
fn side_by_side(published: &[Line], heard: &[Line]) {
    let mut both: Vec<(i64, char, &str)> = published
        .iter()
        .map(|l| (l.start, ' ', l.text.as_str()))
        .chain(heard.iter().map(|l| (l.start, '>', l.text.as_str())))
        .collect();
    both.sort_by_key(|b| b.0);
    for (at, who, text) in both {
        println!(
            "{who} {:>7.1}  {}",
            at as f64 / 1000.0,
            text.replace('\n', " / ")
        );
    }
}

/// Published lines: tags, speakers' names, and sounds described for the deaf taken out.
fn read_srt(text: &str) -> Vec<Line> {
    let format = subtitle_align::cue::Format::Srt;
    let times = subtitle_align::cue::cues(text, format);
    let mut bodies = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if !line.contains("-->") {
            continue;
        }
        let mut body = String::new();
        while let Some(next) = lines.next_if(|l| !l.trim().is_empty() && !l.contains("-->")) {
            body.push_str(next.trim());
            body.push('\n');
        }
        bodies.push(body);
    }
    times
        .into_iter()
        .zip(bodies)
        .map(|(t, body)| Line {
            start: t.start,
            end: t.end,
            text: spoken(&body),
        })
        .filter(|l| !l.text.is_empty())
        .collect()
}

/// What of a published line is speech.
fn spoken(body: &str) -> String {
    let mut out = String::new();
    let mut inside = 0;
    for c in body.chars() {
        match c {
            '<' | '[' | '(' | '{' => inside += 1,
            '>' | ']' | ')' | '}' => inside = (inside - 1).max(0),
            _ if inside == 0 => out.push(c),
            _ => {}
        }
    }
    out.lines()
        .map(|l| {
            let l = l.trim().trim_start_matches('-').trim();
            // "NARRATOR: ..."
            match l.split_once(':') {
                Some((who, said)) if who.chars().all(|c| !c.is_lowercase()) && who.len() > 1 => {
                    said.trim()
                }
                _ => l,
            }
        })
        .filter(|l| !l.is_empty() && !l.contains('♪') && !l.contains("www.") && !l.contains("#"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The words of the lines, each at its share of its line's time.
fn words(lines: &[Line]) -> Vec<Word> {
    let mut out = Vec::new();
    for l in lines {
        let these: Vec<String> = l
            .text
            .to_lowercase()
            .replace(['’', '\''], "")
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect();
        let n = these.len() as i64;
        for (i, text) in these.into_iter().enumerate() {
            out.push(Word {
                text,
                at: l.start + (l.end - l.start) * i as i64 / n,
                opens: i == 0,
            });
        }
    }
    out
}

#[derive(Debug, Clone, Default)]
struct Score {
    published: usize,
    heard: usize,
    found: usize,
    /// How far a line starts from the published line that opens with the same word, in milliseconds.
    apart: Vec<i64>,
    /// The same, once each published file's own offset is taken out: files are often timed to another copy of the
    /// film, and that is the file's error, not the ears'.
    steadied: Vec<i64>,
    minutes: f64,
    seconds: f64,
}

impl Score {
    fn add(&mut self, o: Score) {
        self.published += o.published;
        self.heard += o.heard;
        self.found += o.found;
        self.apart.extend(o.apart);
        self.steadied.extend(o.steadied);
        self.minutes += o.minutes;
        self.seconds += o.seconds;
    }
}

/// The middle one of `of`, or 0 of none.
fn middle(of: &[i64]) -> i64 {
    let mut of = of.to_vec();
    of.sort_unstable();
    of.get(of.len() / 2).copied().unwrap_or(0)
}

impl std::fmt::Display for Score {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let share = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
        let size = |a: &[i64]| middle(&a.iter().map(|a| a.abs()).collect::<Vec<_>>());
        let within = self.steadied.iter().filter(|a| a.abs() <= 1_000).count();
        write!(
            f,
            "{:>5} words published, {:>4.1}% found, {:>4.1}% of the {} heard added; {} lines to compare: {} ms apart (median), {} ms and {:.0}% within 1 s without the files' own offsets; {:.1} min in {:.0} s = {:.1} s a minute",
            self.published,
            share(self.found, self.published),
            share(self.heard - self.found, self.heard),
            self.heard,
            self.apart.len(),
            size(&self.apart),
            size(&self.steadied),
            share(within, self.steadied.len()),
            self.minutes,
            self.seconds,
            self.seconds / self.minutes.max(0.01),
        )
    }
}

/// The longest run of words both have, in order (words said within ten seconds of each other only).
fn compare(published: &[Word], heard: &[Word]) -> Score {
    const NEAR: i64 = 10_000;
    let (n, m) = (published.len(), heard.len());
    let mut best = vec![0u16; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    let same = |i: usize, j: usize| {
        published[i].text == heard[j].text && (published[i].at - heard[j].at).abs() <= NEAR
    };
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            best[at(i, j)] = if same(i, j) {
                best[at(i + 1, j + 1)] + 1
            } else {
                best[at(i + 1, j)].max(best[at(i, j + 1)])
            };
        }
    }
    let mut score = Score {
        published: n,
        heard: m,
        found: usize::from(best[0]),
        ..Default::default()
    };
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if same(i, j) {
            if published[i].opens && heard[j].opens {
                score.apart.push(heard[j].at - published[i].at);
            }
            i += 1;
            j += 1;
        } else if best[at(i + 1, j)] >= best[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let offset = middle(&score.apart);
    score.steadied = score.apart.iter().map(|a| a - offset).collect();
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: i64, end: i64, text: &str) -> Line {
        Line {
            start,
            end,
            text: text.into(),
        }
    }

    #[test]
    fn a_published_line_is_its_speech() {
        let srt = "1\r\n00:00:01,000 --> 00:00:03,000\r\n<i>MAN: Get out!</i>\r\n- [DOOR SLAMS]\r\n\r\n2\r\n00:00:04,000 --> 00:00:05,000\r\n(SIGHS)\r\n";
        assert_eq!(read_srt(srt), [line(1_000, 3_000, "Get out!")]);
    }

    #[test]
    fn words_are_found_in_order_and_near_their_time() {
        let published = words(&[
            line(0, 2_000, "It's all over now."),
            line(60_000, 61_000, "Good night."),
        ]);
        let heard = words(&[
            line(300, 2_000, "Its all over, now then."),
            line(5_000, 6_000, "Good night."),
        ]);
        let s = compare(&published, &heard);
        assert_eq!(
            (s.published, s.heard, s.found),
            (6, 7, 4),
            "the good night is a minute away"
        );
        assert_eq!(s.apart, [300]);
    }
}
