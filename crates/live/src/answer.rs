//! Whether a channel answers, from the first bytes of its reply: enough to mark a dead one without playing it.

use std::time::Duration;

/// How long a channel is given to say anything. A working one answers in well under a second.
pub const PATIENCE: Duration = Duration::from_secs(8);
/// How much of the reply is read.
pub const FIRST: usize = 4096;
/// A channel marked dead is asked again after this long before it is believed dead still: they come back.
pub const BELIEVED: i64 = 24 * 3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Plays,
    /// The service answered with a refusal: 401, 403, 404, 509…
    Refused(u16),
    /// Something came, and it is not television: a web page saying the subscription ended, most often.
    NotVideo,
    Silent,
}

impl Answer {
    /// What came back, read: the status and the first bytes.
    pub fn of(status: u16, kind: Option<&str>, first: &[u8]) -> Self {
        if !(200..300).contains(&status) {
            return Self::Refused(status);
        }
        let kind = kind.unwrap_or_default().to_ascii_lowercase();
        if is_video(first) || kind.starts_with("video/") || kind.starts_with("audio/") {
            return Self::Plays;
        }
        if first.is_empty() {
            return Self::Silent;
        }
        Self::NotVideo
    }

    pub fn plays(&self) -> bool {
        *self == Self::Plays
    }

    /// It said that it sends as many streams as it will: nothing about whether the channel is there.
    pub fn busy(&self) -> bool {
        matches!(self, Self::Refused(429 | 509))
    }

    /// In a person's words, after the channel's name. `None` for one that plays.
    pub fn why(&self) -> Option<String> {
        Some(match self {
            Self::Plays => return None,
            Self::Refused(401 | 403) => {
                "The service refused it: this channel may not be in your subscription.".into()
            }
            Self::Refused(404 | 410) => "The service no longer has this channel.".into(),
            Self::Refused(429 | 509) => {
                "The service allows no more streams at the same time.".into()
            }
            Self::Refused(status @ 500..) => {
                format!("The service has a fault of its own (it said {status}).")
            }
            Self::Refused(status) => format!("The service refused it (it said {status})."),
            Self::NotVideo => "It answered, but not with television.".into(),
            Self::Silent => "It did not answer.".into(),
        })
    }
}

/// A playlist, a transport stream (0x47 every 188 bytes), an fMP4 or an FLV.
fn is_video(first: &[u8]) -> bool {
    let text = first.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(first);
    let start = text
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(0);
    let stream = |at: usize| first.get(at) == Some(&0x47) && first.get(at + 188) == Some(&0x47);
    text[start..].starts_with(b"#EXTM3U")
        || (0..188).any(stream)
        || matches!(first.get(4..8), Some(b"ftyp" | b"styp" | b"moof"))
        || first.starts_with(b"FLV")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_plays() {
        let mut stream = vec![0u8; 600];
        for at in [5, 193, 381] {
            stream[at] = 0x47;
        }
        assert!(Answer::of(200, None, &stream).plays());
        assert!(Answer::of(200, None, b"\xEF\xBB\xBF\n#EXTM3U\n").plays());
        assert!(Answer::of(206, None, b"\0\0\0\x18ftypiso5").plays());
        assert!(Answer::of(200, Some("video/mp2t"), b"??").plays());
    }

    #[test]
    fn what_does_not_and_why() {
        let page = Answer::of(200, Some("text/html"), b"<html>GGGG expired");
        assert_eq!(page, Answer::NotVideo);
        assert_eq!(Answer::of(200, None, b""), Answer::Silent);
        for (status, word) in [
            (403, "subscription"),
            (404, "no longer"),
            (509, "same time"),
            (502, "502"),
            (302, "302"),
        ] {
            let why = Answer::of(status, Some("video/mp2t"), &[]).why().unwrap();
            assert!(why.contains(word), "{status}: {why}");
        }
        assert_eq!(Answer::Plays.why(), None);
    }
}
