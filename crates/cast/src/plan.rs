//! What a device can play as it is, and what must be made into something it can (Phase 27 E2, ADR-0070).
//!
//! **As it is, whenever it may work.** The film then arrives untouched and the whole of it can be sought in. It is
//! converted only for a reason this module can name, and the reason is shown. A device that was sent the film as it is
//! and would not play it is a reason too (`session`).

/// What of a film decides it, as the player playing it here says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Film {
    /// The player's name for its container: `mov,mp4,m4a,…`, `mkv`, `matroska,webm`, `mpegts`.
    pub container: String,
    pub video: String,
    /// `h264`'s and `hevc`'s bits a sample: 8, 10, 12.
    pub bits: u8,
    pub hdr: bool,
    pub height: u32,
    /// The sound chosen, and whether it is the one a device would play by itself.
    pub audio: String,
    pub audio_is_first: bool,
    /// The subtitles chosen, if any.
    pub subtitles: Subtitles,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Subtitles {
    #[default]
    None,
    /// Words: a Chromecast draws them itself.
    Words,
    /// Pictures (a disc's own): only ever part of the picture.
    Pictures,
}

/// Why a film is converted, for the person to read after "Converting, because".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Container,
    Video,
    Bits,
    Size,
    Sound,
    OtherSound,
    Subtitles,
    Refused,
}

impl Why {
    pub fn words(self) -> &'static str {
        match self {
            Why::Container => "this screen does not open this kind of file",
            Why::Video => "this screen does not play this kind of video",
            Why::Bits => "this screen does not play video with this many colours",
            Why::Size => "the picture is larger than this screen takes",
            Why::Sound => "this screen does not play this kind of sound",
            Why::OtherSound => "the sound you chose is not the file's first",
            Why::Subtitles => "the subtitles have to be drawn into the picture",
            Why::Refused => "this screen would not play the file as it is",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    AsItIs { content_type: &'static str },
    Made(Why),
}

/// What a device takes.
#[derive(Debug, Clone, PartialEq)]
pub enum Abilities {
    /// The kinds of file it lists. A television says nothing true about codecs, so it is tried.
    Dlna {
        types: Vec<String>,
    },
    Chromecast(Class),
}

/// What Google says each Chromecast plays, by what it calls itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// H.264 at 1080p.
    Plain,
    /// H.265 in 10 bits, and 4K.
    Uhd,
}

impl Abilities {
    pub fn dlna(types: &[&str]) -> Self {
        let mut types: Vec<String> = types
            .iter()
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| t.starts_with("video/") || t == "*")
            .collect();
        types.sort();
        types.dedup();
        Self::Dlna { types }
    }

    pub fn chromecast(model: &str) -> Self {
        let model = model.to_ascii_lowercase();
        let uhd = ["ultra", "google tv", "4k", "streamer"];
        Self::Chromecast(match uhd.iter().any(|u| model.contains(u)) {
            true => Class::Uhd,
            false => Class::Plain,
        })
    }

    /// What a converted film is sent as, in this device's own name for it. A television gets what broadcasts are made
    /// of, unless it lists MP4 and no broadcast; a Chromecast takes only MP4.
    pub fn made_as(&self) -> &'static str {
        let broadcast = ["video/mp2t", "video/vnd.dlna.mpeg-tts", "video/mpeg"];
        let Self::Dlna { types } = self else {
            return MP4;
        };
        let lists = |name: &str| types.iter().any(|t| t == name);
        match broadcast.into_iter().find(|n| lists(n)) {
            Some(name) => name,
            None if lists(MP4) && !lists("*") => MP4,
            None => broadcast[0],
        }
    }

    fn opens(&self, names: &[&'static str]) -> Option<&'static str> {
        match self {
            Self::Dlna { types } => names
                .iter()
                .find(|n| types.iter().any(|t| t == *n || t == "*"))
                .copied(),
            // Its own list: MP4 and WebM. Matroska plays on some and shows a black screen on others.
            Self::Chromecast(_) => names
                .iter()
                .find(|n| matches!(**n, "video/mp4" | "video/webm"))
                .copied(),
        }
    }
}

const MP4: &str = "video/mp4";

/// The names a container goes by. A television that lists only `video/x-mkv` must be told that very name.
fn names(film: &Film) -> &'static [&'static str] {
    let is = |what: &str| film.container.split(',').any(|c| c == what);
    // A WebM is a Matroska file with only these inside, and the player says "matroska,webm" of both.
    let web = matches!(film.video.as_str(), "vp8" | "vp9" | "av1")
        && matches!(film.audio.as_str(), "opus" | "vorbis" | "");
    if is("mp4") {
        &["video/mp4"]
    } else if (is("webm") || is("mkv")) && web {
        &["video/webm", "video/x-matroska"]
    } else if is("matroska") || is("mkv") || is("webm") {
        &["video/x-matroska", "video/x-mkv", "video/matroska"]
    } else if is("mpegts") {
        &["video/mp2t", "video/vnd.dlna.mpeg-tts", "video/mpeg"]
    } else if is("avi") {
        &["video/x-msvideo", "video/avi", "video/divx"]
    } else if is("mpeg") {
        &["video/mpeg"]
    } else {
        &[]
    }
}

pub fn how(film: &Film, device: &Abilities) -> How {
    let Some(content_type) = device.opens(names(film)) else {
        return How::Made(Why::Container);
    };
    let video = film.video.as_str();
    let trouble = match device {
        Abilities::Dlna { .. } => match video {
            "h264" if film.bits > 8 => Some(Why::Bits),
            "h264" | "hevc" | "mpeg2video" | "mpeg4" | "vp9" | "av1" => None,
            _ => Some(Why::Video),
        },
        Abilities::Chromecast(class) => match (video, class) {
            ("h264", _) if film.bits > 8 => Some(Why::Bits),
            ("h264" | "vp8", Class::Plain) if film.height > 1080 => Some(Why::Size),
            ("h264" | "vp8", _) => None,
            ("hevc" | "vp9", Class::Uhd) => None,
            _ => Some(Why::Video),
        },
    };
    if let Some(why) = trouble {
        return How::Made(why);
    }
    let heard = match device {
        Abilities::Dlna { .. } => {
            matches!(
                film.audio.as_str(),
                "aac" | "mp3" | "ac3" | "eac3" | "mp2" | ""
            )
        }
        // Dolby goes through a Chromecast to a television that may or may not know it: silence is the price of a guess.
        Abilities::Chromecast(_) => {
            matches!(
                film.audio.as_str(),
                "aac" | "mp3" | "opus" | "vorbis" | "flac" | ""
            )
        }
    };
    if !heard {
        return How::Made(Why::Sound);
    }
    if !film.audio_is_first {
        return How::Made(Why::OtherSound);
    }
    match (film.subtitles, device) {
        (Subtitles::None, _) | (Subtitles::Words, Abilities::Chromecast(_)) => {
            How::AsItIs { content_type }
        }
        _ => How::Made(Why::Subtitles),
    }
}

/// The largest picture made for a device, in lines: what every one of them plays.
pub const MADE_HEIGHT: u32 = 1080;

#[cfg(test)]
mod tests {
    use super::*;

    fn film(container: &str, video: &str, audio: &str) -> Film {
        Film {
            container: container.into(),
            video: video.into(),
            bits: 8,
            height: 1080,
            audio: audio.into(),
            audio_is_first: true,
            ..Film::default()
        }
    }
    const MP4: &str = "mov,mp4,m4a,3gp,3g2,mj2";
    /// What a Samsung Smart Monitor of 2022 says it opens, asked on 2026-12-27.
    const SAMSUNG: [&str; 16] = [
        "video/3gpp",
        "video/avi",
        "video/hevc",
        "video/mp4",
        "video/mpeg",
        "video/mpeg2",
        "video/quicktime",
        "video/vnd.dlna.mpeg-tts",
        "video/webm",
        "video/x-avi",
        "video/x-divx",
        "video/x-flv",
        "video/x-mkv",
        "video/x-ms-asf",
        "video/x-ms-wmv",
        "video/x-msvideo",
    ];

    #[test]
    fn a_real_screen_is_sent_films_by_its_own_names_for_them() {
        let tv = Abilities::dlna(&SAMSUNG);
        for (container, name) in [
            (MP4, "video/mp4"),
            (MKV, "video/x-mkv"),
            ("mpegts", "video/vnd.dlna.mpeg-tts"),
            ("avi", "video/x-msvideo"),
        ] {
            let way = how(&film(container, "h264", "ac3"), &tv);
            assert_eq!(way, How::AsItIs { content_type: name }, "{container}");
        }
        assert_eq!(tv.made_as(), "video/vnd.dlna.mpeg-tts");
        let made = |types: &[&str]| Abilities::dlna(types).made_as();
        assert_eq!(made(&["video/mp4", "video/mpeg"]), "video/mpeg");
        assert_eq!(made(&["video/mp4", "audio/mpeg"]), "video/mp4");
        assert_eq!(made(&["*"]), "video/mp2t");
        assert_eq!(made(&[]), "video/mp2t", "one that says nothing");
        assert_eq!(Abilities::chromecast("Chromecast").made_as(), "video/mp4");
    }

    const MKV: &str = "matroska,webm";

    #[test]
    fn a_film_a_device_plays_is_sent_as_it_is() {
        let as_it_is = |t| How::AsItIs { content_type: t };
        let tv = Abilities::dlna(&["video/mp4", "video/x-mkv", "audio/mpeg"]);
        assert_eq!(how(&film(MP4, "h264", "aac"), &tv), as_it_is("video/mp4"));
        assert_eq!(
            how(&film(MKV, "hevc", "ac3"), &tv),
            as_it_is("video/x-mkv"),
            "by the television's own name for it"
        );
        let cast = Abilities::chromecast("Chromecast");
        assert_eq!(how(&film(MP4, "h264", "aac"), &cast), as_it_is("video/mp4"));
        assert_eq!(
            how(&film("mkv", "hevc", "ac3"), &tv),
            as_it_is("video/x-mkv")
        );
        assert_eq!(
            how(&film(MKV, "vp8", "opus"), &cast),
            as_it_is("video/webm")
        );
        let ultra = Abilities::chromecast("Chromecast Ultra");
        let mut uhd = film(MP4, "hevc", "aac");
        (uhd.bits, uhd.height, uhd.hdr) = (10, 2160, true);
        assert_eq!(how(&uhd, &ultra), as_it_is("video/mp4"));
        // Words are drawn by a Chromecast; a silent film has no sound to refuse.
        let mut told = film(MP4, "h264", "");
        told.subtitles = Subtitles::Words;
        assert_eq!(how(&told, &cast), as_it_is("video/mp4"));
    }

    #[test]
    fn it_is_converted_only_for_a_reason_that_can_be_said() {
        let tv = Abilities::dlna(&["video/mp4", "video/x-matroska"]);
        let cast = Abilities::chromecast("Chromecast");
        let made = |f: &Film, d: &Abilities| match how(f, d) {
            How::Made(why) => Some(why),
            How::AsItIs { .. } => None,
        };
        assert_eq!(made(&film(MKV, "h264", "aac"), &cast), Some(Why::Container));
        assert_eq!(
            made(&film("avi", "mpeg4", "mp3"), &tv),
            Some(Why::Container)
        );
        assert_eq!(made(&film(MP4, "hevc", "aac"), &cast), Some(Why::Video));
        assert_eq!(made(&film(MP4, "vc1", "aac"), &tv), Some(Why::Video));
        assert_eq!(made(&film(MP4, "h264", "dts"), &tv), Some(Why::Sound));
        assert_eq!(made(&film(MP4, "h264", "eac3"), &cast), Some(Why::Sound));
        let with = |f: fn(&mut Film)| {
            let mut x = film(MP4, "h264", "aac");
            f(&mut x);
            x
        };
        let deep = with(|f| f.bits = 10);
        assert_eq!(
            (made(&deep, &tv), made(&deep, &cast)),
            (Some(Why::Bits), Some(Why::Bits))
        );
        assert_eq!(made(&with(|f| f.height = 2160), &cast), Some(Why::Size));
        assert_eq!(
            made(&with(|f| f.audio_is_first = false), &tv),
            Some(Why::OtherSound)
        );
        assert_eq!(
            made(&with(|f| f.subtitles = Subtitles::Words), &tv),
            Some(Why::Subtitles)
        );
        assert_eq!(
            made(&with(|f| f.subtitles = Subtitles::Pictures), &cast),
            Some(Why::Subtitles)
        );
        // One that will not say what it takes is sent something every television knows.
        assert_eq!(
            made(&film(MP4, "h264", "aac"), &Abilities::dlna(&[])),
            Some(Why::Container)
        );
        assert_eq!(
            made(&film(MP4, "h264", "aac"), &Abilities::dlna(&["*"])),
            None
        );
    }
}
