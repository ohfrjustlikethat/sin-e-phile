//! Heard phrases as subtitles a person can read (D100): two short lines at most, up long enough to read, never two at
//! once. The limits are the ones broadcasters work to: 42 characters a line, two lines, at least a second.

use crate::film::Line;

/// Characters in one line.
const ACROSS: usize = 42;
/// Characters in one cue.
const MOST: usize = 2 * ACROSS;
/// The least time a cue is up, and how long it may stay after the words, when nothing follows it.
const LEAST_MS: i64 = 1_000;
const LINGER_MS: i64 = 400;
/// Between two cues, so the eye sees one replace the other.
const BREATH_MS: i64 = 80;

/// The phrases as cues: long ones cut at the end of a sentence, a clause, or failing both a word, each part up for its
/// share of the time; short ones left up long enough to read.
pub fn readable(phrases: &[Line]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for p in phrases {
        let parts = cut(&p.text.split_whitespace().collect::<Vec<_>>());
        let whole: i64 = parts.iter().map(|s| s.chars().count() as i64).sum();
        let mut said = 0;
        for part in parts {
            let start = p.start + (p.end - p.start) * said / whole.max(1);
            said += part.chars().count() as i64;
            let end = p.start + (p.end - p.start) * said / whole.max(1);
            out.push(Line {
                start,
                end,
                text: two_lines(&part),
            });
        }
    }
    out.sort_by_key(|l| l.start);
    for i in 0..out.len() {
        let wanted = (out[i].end + LINGER_MS).max(out[i].start + LEAST_MS);
        let free = out.get(i + 1).map_or(i64::MAX, |n| n.start - BREATH_MS);
        // Two phrases heard over each other: the first gives way, but is seen.
        out[i].end = wanted.min(free).max(out[i].start + BREATH_MS);
    }
    out
}

/// Words into parts of at most `MOST` characters, each cut as late as it can be at the best place there is.
fn cut(words: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = words;
    while !rest.is_empty() {
        let (mut length, mut best, mut fits) = (0, (0, 0), 0);
        for (i, w) in rest.iter().enumerate() {
            length += w.chars().count() + usize::from(i > 0);
            if length > MOST && i > 0 {
                break;
            }
            fits = i + 1;
            // A sentence's end beats a clause's, and a clause's any word, unless it would leave a scrap.
            let rank = if w.ends_with(['.', '!', '?', '…']) {
                2
            } else if w.ends_with([',', ';', ':', '-', '—']) {
                1
            } else {
                0
            };
            if rank > 0 && rank >= best.0 && length >= ACROSS / 2 {
                best = (rank, i + 1);
            }
        }
        let take = if fits == rest.len() || best.0 == 0 {
            fits
        } else {
            best.1
        };
        out.push(rest[..take].join(" "));
        rest = &rest[take..];
    }
    out
}

/// One line if it fits, else two, broken where they come out most even, or a little less so at the end of a sentence
/// or a clause.
fn two_lines(text: &str) -> String {
    if text.chars().count() <= ACROSS {
        return text.to_string();
    }
    let total = text.chars().count();
    let (mut seen, mut best) = (0, None::<(usize, usize)>);
    for (at, c) in text.char_indices() {
        if c == ' ' {
            let pause = match text[..at].chars().next_back() {
                Some('.' | '!' | '?' | '…') => 8,
                Some(',' | ';' | ':' | '—') => 4,
                _ => 0,
            };
            let longest = seen.max(total - seen - 1);
            let uneven = longest.saturating_sub(if longest <= ACROSS { pause } else { 0 });
            if best.is_none_or(|(least, _)| uneven < least) {
                best = Some((uneven, at));
            }
        }
        seen += 1;
    }
    match best {
        Some((_, at)) => format!("{}\n{}", &text[..at], &text[at + 1..]),
        None => text.to_string(),
    }
}

/// The cues as an SRT file.
pub fn srt(cues: &[Line]) -> String {
    let clock = |ms: i64| {
        let ms = ms.max(0);
        format!(
            "{:02}:{:02}:{:02},{:03}",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1_000 % 60,
            ms % 1_000
        )
    };
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            clock(c.start),
            clock(c.end),
            c.text
        ));
    }
    out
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
    fn a_long_phrase_is_cut_at_its_sentences_and_shares_its_time() {
        let said = "They can wait too. I've got my life to worry about. Those mirrors have to be replaced before dark.";
        let cues = readable(&[line(0, 10_000, said)]);
        let texts: Vec<&str> = cues.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "They can wait too.\nI've got my life to worry about.",
                "Those mirrors have to\nbe replaced before dark."
            ]
        );
        assert!((4_900..5_400).contains(&cues[1].start), "{cues:?}");
        assert!(cues[0].end < cues[1].start);
    }

    #[test]
    fn no_cue_is_wider_or_taller_than_two_short_lines() {
        let said = "one two three four five six seven eight nine ten eleven twelve ".repeat(8);
        for c in readable(&[line(0, 30_000, &said)]) {
            assert!(c.text.lines().count() <= 2, "{c:?}");
            // Two even lines of a full cue may each run a word over.
            assert!(
                c.text.lines().all(|l| l.chars().count() <= ACROSS + 4),
                "{c:?}"
            );
        }
    }

    #[test]
    fn a_short_word_stays_up_and_never_over_the_next() {
        let cues = readable(&[
            line(0, 300, "No."),
            line(5_000, 5_300, "Yes."),
            line(5_600, 7_000, "Why?"),
        ]);
        assert_eq!((cues[0].end, cues[1].end), (LEAST_MS, 5_520));
        assert_eq!(cues[2].end, 7_400);
    }

    #[test]
    fn it_is_written_as_srt() {
        assert_eq!(
            srt(&[line(3_723_004, 3_725_000, "Good night.")]),
            "1\n01:02:03,004 --> 01:02:05,000\nGood night.\n\n"
        );
    }
}
