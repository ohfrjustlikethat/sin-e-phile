//! Which picture of a channel to play. An HLS channel is often sent in several sizes at once, listed in a master
//! playlist; the player opens every one of them to look at it before showing the first, and cannot change from one to
//! another as it plays. So the list is read here, one size is chosen for the line there is, and the player is given
//! only that. When the line turns out worse or better than thought, another is chosen and the channel opened again.

use url::Url;

/// A line's speed goes up and down; a picture is chosen that needs no more than this much of it.
const SHARE: f64 = 0.75;
/// With less than this ready to play, in seconds, a line slower than the picture is about to run dry.
const THIN: f64 = 3.0;
/// How long a smaller picture is kept before a better one is tried, in seconds, and after one that was tried and
/// failed. Changing is seen, so it is rare.
const SETTLED: f64 = 60.0;
pub(crate) const BURNT: f64 = 600.0;

/// One size of a channel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Size {
    /// What it takes, in bits a second, at its busiest.
    pub bits: u64,
    pub height: Option<u32>,
    pub address: String,
    /// Its sound is a stream of its own, named only in the master playlist, so the player must have that.
    pub apart: bool,
}

/// The sizes in a master playlist, the best first. None when the text is not one: then the address is the channel.
pub fn sizes(text: &str, own: &Url) -> Vec<Size> {
    let mut found: Vec<Size> = Vec::new();
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    while let Some(line) = lines.next() {
        let Some(said) = line.strip_prefix("#EXT-X-STREAM-INF:") else {
            continue;
        };
        let Some(address) = lines.find(|l| !l.starts_with('#')) else {
            break;
        };
        let said = pairs(said);
        let of = |key: &str| said.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        let (Some(bits), Ok(address)) = (
            of("BANDWIDTH").and_then(|b| b.parse().ok()),
            own.join(address),
        ) else {
            continue;
        };
        // Sound alone, for a telephone in a tunnel.
        let sound_only = of("RESOLUTION").is_none()
            && of("CODECS").is_some_and(|c| {
                !["avc", "hvc", "hev", "av01", "vp09", "dvh"]
                    .iter()
                    .any(|v| c.contains(v))
            });
        if sound_only {
            continue;
        }
        found.push(Size {
            bits,
            height: of("RESOLUTION")
                .and_then(|r| r.split_once('x'))
                .and_then(|(_, h)| h.parse().ok()),
            address: address.to_string(),
            apart: of("AUDIO").is_some(),
        });
    }
    found.sort_by_key(|s| (std::cmp::Reverse(s.height), std::cmp::Reverse(s.bits)));
    // The same picture listed twice is a second server for it, or a second sound.
    found.dedup_by(|a, b| a.height == b.height && a.bits == b.bits);
    found
}

/// `BANDWIDTH=1280000,CODECS="avc1.4d401f,mp4a.40.2",RESOLUTION=1280x720`: commas inside quotes are the value's.
fn pairs(said: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut quoted = false;
    let mut part = String::new();
    for c in said.chars().chain([',']) {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                if let Some((key, value)) = part.split_once('=') {
                    out.push((key.trim().to_owned(), value.trim().to_owned()));
                }
                part.clear();
            }
            c => part.push(c),
        }
    }
    out
}

/// What a person may have asked for: the best there is, or no more than a height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wish {
    /// `None` chooses by the line.
    pub height: Option<u32>,
    /// The screen's own height: a picture taller than that is work nobody sees.
    pub screen: Option<u32>,
}

/// The size to open with: the one asked for, or the best the line carries, by what is known of it in bits a second.
/// With nothing known the best is tried, since the first few seconds say more than any guess.
pub fn first(sizes: &[Size], wish: Wish, line: Option<f64>) -> usize {
    if let Some(height) = wish.height {
        let near = |s: &Size| s.height.unwrap_or(0).abs_diff(height);
        return (0..sizes.len())
            .min_by_key(|&i| near(&sizes[i]))
            .unwrap_or(0);
    }
    let fits = |s: &Size| {
        let seen = match (s.height, wish.screen) {
            // On a very small screen 720 is still allowed: many channels have nothing between that and 360.
            (Some(h), Some(screen)) => h <= screen.max(720),
            _ => true,
        };
        seen && line.is_none_or(|line| s.bits as f64 <= line * SHARE)
    };
    sizes
        .iter()
        .position(fits)
        .unwrap_or(sizes.len().saturating_sub(1))
}

/// The size to record: the best there is, since nobody waits for a recording and it is watched later on a large screen.
/// `None` when its sound is a stream of its own: then the channel is recorded by the address it has, sound and all.
pub fn to_record(sizes: &[Size]) -> Option<&Size> {
    sizes
        .get(first(sizes, Wish::default(), None))
        .filter(|s| !s.apart)
}

/// How the channel is playing now.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Playing {
    /// Bits a second that are coming.
    pub line: f64,
    /// Seconds ready to play.
    pub ahead: f64,
    /// It has stopped to wait.
    pub waiting: bool,
    /// Seconds since this size was opened.
    pub since: f64,
    /// Seconds since a better size was gone up to and given up; `None` if none was.
    pub burnt: Option<f64>,
    /// Bits a second the line was found to carry when it was last tried on purpose.
    pub tried: Option<f64>,
}

/// The size to change to, if this one is wrong for the line.
pub fn change(sizes: &[Size], now: usize, wish: Wish, playing: Playing) -> Option<usize> {
    if wish.height.is_some() || sizes.len() < 2 {
        return None;
    }
    let needs = sizes.get(now)?.bits as f64;
    let dry = playing.waiting || playing.ahead < THIN;
    // At the live edge what comes is only what has been made, so a slow line is one that is slow while running dry.
    if dry && playing.since > 5.0 && playing.line < needs && playing.line > 0.0 {
        let below = first(&sizes[now..], wish, Some(playing.line)) + now;
        return Some(below.max(now + 1).min(sizes.len() - 1)).filter(|&i| i != now);
    }
    let rested = playing.since > SETTLED && playing.burnt.is_none_or(|b| b > BURNT);
    // Straight to the best the line was found to carry: each step on the way would be a gap of its own.
    let best = first(sizes, wish, Some(playing.tried?));
    (rested && !dry && best < now).then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTER: &str = "#EXTM3U\n#EXT-X-VERSION:6\n\
        #EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360,CODECS=\"avc1.4d401f,mp4a.40.2\"\nlow/index.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=6000000,RESOLUTION=1920x1080\nhttps://other.example/high.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=6000000,RESOLUTION=1920x1080\nhttps://spare.example/high.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=3000000,RESOLUTION=1280x720,AUDIO=\"a\"\n#EXT-X-SOMETHING\nmid.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=64000,CODECS=\"mp4a.40.2\"\nsound.m3u8\n";

    fn three() -> Vec<Size> {
        sizes(
            MASTER,
            &Url::parse("https://tv.example/news/master.m3u8?t=1").unwrap(),
        )
    }

    #[test]
    fn the_sizes_of_a_channel_best_first() {
        let sizes = three();
        assert_eq!(
            sizes
                .iter()
                .map(|s| (s.height.unwrap(), s.bits, s.apart))
                .collect::<Vec<_>>(),
            [
                (1080, 6_000_000, false),
                (720, 3_000_000, true),
                (360, 900_000, false)
            ]
        );
        assert_eq!(sizes[0].address, "https://other.example/high.m3u8");
        assert_eq!(sizes[2].address, "https://tv.example/news/low/index.m3u8");
        let own = Url::parse("https://tv.example/a.m3u8").unwrap();
        assert!(
            super::sizes("#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6,\n1.ts\n", &own).is_empty()
        );
    }

    #[test]
    fn two_of_one_height_are_two_and_a_picture_is_no_sound() {
        let own = Url::parse("https://tv.example/a.m3u8").unwrap();
        let sizes = super::sizes(
            "#EXTM3U\n\
             #EXT-X-STREAM-INF:BANDWIDTH=8000000,RESOLUTION=1920x1080\na.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080\nb.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360,CODECS=\"mp4a.40.2\"\nc.m3u8\n",
            &own,
        );
        let bits: Vec<u64> = sizes.iter().map(|s| s.bits).collect();
        assert_eq!(bits, [8_000_000, 5_000_000, 900_000]);
    }

    #[test]
    fn a_recording_is_the_best_there_is_and_never_silent() {
        let mut sizes = three();
        assert_eq!(to_record(&sizes).and_then(|s| s.height), Some(1080));
        sizes[0].apart = true;
        assert_eq!(to_record(&sizes), None);
        assert_eq!(to_record(&[]), None);
    }

    #[test]
    fn the_best_the_line_carries() {
        let (sizes, any) = (three(), Wish::default());
        assert_eq!(first(&sizes, any, None), 0);
        assert_eq!(first(&sizes, any, Some(20e6)), 0);
        assert_eq!(first(&sizes, any, Some(7e6)), 1);
        assert_eq!(
            first(&sizes, any, Some(1e5)),
            2,
            "the least, when nothing fits"
        );
        let small = Wish {
            screen: Some(768),
            height: None,
        };
        assert_eq!(
            first(&sizes, small, Some(20e6)),
            1,
            "no taller than the screen"
        );
        let asked = Wish {
            height: Some(480),
            screen: None,
        };
        assert_eq!(
            first(&sizes, asked, Some(20e6)),
            2,
            "nearest to what was asked"
        );
    }

    #[test]
    fn down_before_it_stops() {
        let sizes = three();
        let slow = Playing {
            line: 2e6,
            ahead: 2.0,
            since: 20.0,
            ..Playing::default()
        };
        assert_eq!(change(&sizes, 0, Wish::default(), slow), Some(2));
        // The next one down even when the line would carry this one by a hair.
        let near = Playing {
            line: 5.9e6,
            ..slow
        };
        assert_eq!(change(&sizes, 0, Wish::default(), near), Some(1));
        // At the live edge little comes because little has been made: plenty is ready, so nothing is wrong.
        assert_eq!(
            change(&sizes, 0, Wish::default(), Playing { ahead: 9.0, ..slow }),
            None
        );
        assert_eq!(
            change(&sizes, 0, Wish::default(), Playing { since: 2.0, ..slow }),
            None,
            "just opened"
        );
        assert_eq!(
            change(&sizes, 2, Wish::default(), Playing { line: 1e5, ..slow }),
            None,
            "nothing smaller"
        );
        let asked = Wish {
            height: Some(1080),
            screen: None,
        };
        assert_eq!(change(&sizes, 0, asked, slow), None, "it was asked for");
    }

    #[test]
    fn up_only_when_the_line_was_tried_and_is_good() {
        let sizes = three();
        let good = Playing {
            line: 9e5,
            ahead: 12.0,
            since: 90.0,
            tried: Some(9e6),
            ..Playing::default()
        };
        assert_eq!(
            change(&sizes, 2, Wish::default(), good),
            Some(0),
            "in one step, not two"
        );
        let less = Playing {
            tried: Some(4.5e6),
            ..good
        };
        assert_eq!(change(&sizes, 2, Wish::default(), less), Some(1));
        assert_eq!(change(&sizes, 1, Wish::default(), good), Some(0));
        assert_eq!(
            change(
                &sizes,
                2,
                Wish::default(),
                Playing {
                    tried: Some(2e6),
                    ..good
                }
            ),
            None
        );
        assert_eq!(
            change(
                &sizes,
                2,
                Wish::default(),
                Playing {
                    tried: None,
                    ..good
                }
            ),
            None
        );
        assert_eq!(
            change(
                &sizes,
                2,
                Wish::default(),
                Playing {
                    since: 30.0,
                    ..good
                }
            ),
            None
        );
        assert_eq!(
            change(
                &sizes,
                2,
                Wish::default(),
                Playing {
                    burnt: Some(100.0),
                    ..good
                }
            ),
            None
        );
        let small = Wish {
            screen: Some(720),
            height: None,
        };
        assert_eq!(
            change(&sizes, 1, small, good),
            None,
            "already as tall as the screen"
        );
        assert_eq!(change(&sizes, 0, Wish::default(), good), None);
    }
}
