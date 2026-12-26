//! What a copy says about itself, read by FFmpeg and FFprobe. Behind a trait, so that what is made of it is tested
//! without either.

use std::process::{Command, Stdio};

use serde::Deserialize;
use sinephile_segments::chapters::{best, EITHER_SIDE};
use sinephile_segments::named::Chapter;
use sinephile_segments::read::{self, Part, ReadError};
use sinephile_segments::recap::{Line, WITHIN};
use sinephile_segments::sound::Printer;
use sinephile_segments::Prints;

/// How long a copy is, and what its maker wrote in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct About {
    pub duration: f64,
    pub chapters: Vec<Chapter>,
    /// The first subtitles in it are text, and not pictures of it.
    pub text: bool,
}

pub trait Evidence {
    /// `None` when the copy cannot be read at all.
    fn about(&self, target: &str) -> Option<About>;
    fn prints(&self, target: &str, part: Part, pictures: bool) -> Result<Prints, ReadError>;
    /// The subtitles of the first minutes, where a recap would be announced.
    fn said(&self, target: &str) -> Vec<Line>;
    /// Where a scene starts near `at`, for a chapter mark.
    fn scene(&self, target: &str, at: f64) -> Option<f64>;
}

/// The real one.
#[derive(Default)]
pub struct Ffmpeg {
    printer: Printer,
}

impl Evidence for Ffmpeg {
    fn about(&self, target: &str) -> Option<About> {
        let mut cmd = Command::new("ffprobe");
        cmd.args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_chapters",
        ])
        .args(["-show_entries", "stream=codec_type,codec_name", target])
        .stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
        }
        about(&cmd.output().ok()?.stdout)
    }

    fn prints(&self, target: &str, part: Part, pictures: bool) -> Result<Prints, ReadError> {
        read::prints(&self.printer, target, part, pictures)
    }

    fn said(&self, target: &str) -> Vec<Line> {
        lines(&read::subtitles(target, WITHIN as u32).unwrap_or_default())
    }

    fn scene(&self, target: &str, at: f64) -> Option<f64> {
        let from = (at - EITHER_SIDE).max(0.0);
        let part = Part::From {
            at: from,
            secs: 2 * EITHER_SIDE as u32,
        };
        let looks = read::looks(target, part).ok()?;
        // A silent film has scenes too.
        let samples = read::samples(target, part).unwrap_or_default();
        Some(from + best(&looks, &samples)?)
    }
}

/// FFprobe's answer. Codecs whose subtitles are text are named; any other is pictures, or unknown, which is the same.
fn about(json: &[u8]) -> Option<About> {
    #[derive(Deserialize)]
    struct Raw {
        format: Format,
        #[serde(default)]
        chapters: Vec<RawChapter>,
        #[serde(default)]
        streams: Vec<Stream>,
    }
    #[derive(Deserialize)]
    struct Format {
        duration: Option<String>,
    }
    #[derive(Deserialize)]
    struct RawChapter {
        start_time: String,
        #[serde(default)]
        tags: Tags,
    }
    #[derive(Deserialize, Default)]
    struct Tags {
        title: Option<String>,
    }
    #[derive(Deserialize)]
    struct Stream {
        codec_type: Option<String>,
        codec_name: Option<String>,
    }
    const TEXT: [&str; 6] = ["subrip", "ass", "ssa", "webvtt", "mov_text", "text"];
    let raw: Raw = serde_json::from_slice(json).ok()?;
    let duration = raw
        .format
        .duration?
        .parse::<f64>()
        .ok()
        .filter(|d| *d > 0.0)?;
    let first = raw
        .streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("subtitle"));
    Some(About {
        duration,
        text: first
            .and_then(|s| s.codec_name.as_deref())
            .is_some_and(|c| TEXT.contains(&c)),
        chapters: raw
            .chapters
            .into_iter()
            .filter_map(|c| {
                Some(Chapter {
                    from: c.start_time.parse().ok()?,
                    title: c.tags.title,
                })
            })
            .collect(),
    })
}

/// SubRip text as its lines.
fn lines(srt: &str) -> Vec<Line> {
    let srt = srt.replace('\r', "");
    srt.split("\n\n")
        .filter_map(|block| {
            let (when, text) = block.trim().split_once(" --> ")?;
            let from = when.lines().last()?;
            // 00:01:02,500
            let mut parts = from.split([':', ',']).map(|p| p.parse::<f32>());
            let mut part = || parts.next()?.ok();
            let from = part()? * 3600.0 + part()? * 60.0 + part()? + part()? / 1000.0;
            let text = text.lines().skip(1).collect::<Vec<_>>().join(" ");
            Some(Line { from, text })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ffprobe_says_is_read() {
        let said = br#"{
            "streams": [{"codec_name": "h264", "codec_type": "video"}, {"codec_name": "subrip", "codec_type": "subtitle"},
                        {"codec_name": "hdmv_pgs_subtitle", "codec_type": "subtitle"}],
            "chapters": [{"id": 1, "start_time": "0.000000", "end_time": "90.0", "tags": {"title": "Opening"}},
                         {"id": 2, "start_time": "90.000000", "end_time": "1420.0"}],
            "format": {"duration": "1420.500000"}
        }"#;
        let about = about(said).unwrap();
        assert_eq!((about.duration, about.text), (1420.5, true));
        let titles: Vec<_> = about
            .chapters
            .iter()
            .map(|c| (c.from, c.title.as_deref()))
            .collect();
        assert_eq!(titles, [(0.0, Some("Opening")), (90.0, None)]);
    }

    #[test]
    fn subtitles_that_are_pictures_and_files_with_no_length_say_nothing() {
        let pictures = br#"{"streams": [{"codec_name": "hdmv_pgs_subtitle", "codec_type": "subtitle"}], "format": {"duration": "9.0"}}"#;
        assert!(!about(pictures).unwrap().text);
        for none in [
            &b""[..],
            b"{}",
            br#"{"format": {}}"#,
            br#"{"format": {"duration": "N/A"}}"#,
        ] {
            assert_eq!(about(none), None);
        }
    }

    #[test]
    fn subrip_becomes_lines() {
        let srt = "1\r\n00:00:01,500 --> 00:00:03,000\r\nPreviously on\r\n<i>A Show</i>...\r\n\r\n2\r\n00:01:02,250 --> 00:01:04,000\r\nNo.\r\n\r\nrubbish\r\n";
        let lines = lines(srt);
        assert_eq!(lines.len(), 2);
        assert_eq!(
            (lines[0].from, lines[0].text.as_str()),
            (1.5, "Previously on <i>A Show</i>...")
        );
        assert_eq!(lines[1].from, 62.25);
    }
}
