//! Reading an M3U playlist: the plain-text list of channels a television service gives its subscribers.
//!
//! The format was never written down. What services send is `#EXTINF:-1 key="value" …,Name` and an address on a later
//! line, with quotes left open, commas in names, films mixed in with the channels, and rows of `#####` as headings.
//! Every rule here is for something such a file does; none of it may stop the rest of the file from being read.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::names;

/// No service has more channels than this; a file that says it does is not read past it.
pub const MOST: usize = 100_000;

/// What an address may start with. Never `file:` or one of mpv's own (`edl:`, `lavf:`, `memory:`): a playlist from
/// somebody else must not say what this PC opens.
const SCHEMES: &[&str] = &[
    "http", "https", "rtmp", "rtmps", "rtsp", "rtsps", "rtp", "udp", "srt",
];

/// A channel, as the playlist gives it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    /// The name as given: it is what the channel is known by from one reading of the list to the next.
    pub name: String,
    pub number: Option<u32>,
    pub group: Option<String>,
    /// ISO 3166's two letters.
    pub country: Option<String>,
    pub language: Option<String>,
    pub logo: Option<String>,
    /// The channel's id in the guide, when the list gives one.
    pub guide_id: Option<String>,
    pub address: String,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    pub catchup: Option<Catchup>,
}

/// That a service keeps what a channel has shown, for how many days, and how to ask for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catchup {
    /// The list's own word for the way of asking: "default", "append", "shift", "flussonic", "xc".
    pub kind: String,
    pub days: u32,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Playlist {
    /// The guides the list names for itself.
    pub guides: Vec<String>,
    pub channels: Vec<Entry>,
    /// Films and episodes in the list, which are not channels and are left out.
    pub films: usize,
    /// Lines that named a channel and could not be used.
    pub unusable: usize,
    pub too_many: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Unreadable {
    #[error("that address gave a web page, not a playlist")]
    WebPage,
    #[error("there are no channels in it")]
    Empty,
}

/// The text of a playlist in whatever it was saved as: UTF-8, UTF-16, or Windows' Western European.
pub fn text_of(bytes: &[u8]) -> String {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().map(|b| western(*b)).collect(),
        },
    }
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units = bytes.chunks_exact(2).map(|b| unit([b[0], b[1]]));
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Windows-1252, which is Latin-1 but for the punctuation in 0x80 to 0x9F.
fn western(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// Read a playlist. `own` is the address it came from: relative addresses are relative to it, and a list that turns out
/// to be one channel's own stream is that channel.
pub fn read(text: &str, own: Option<&Url>) -> Result<Playlist, Unreadable> {
    let start = text.trim_start();
    if start.starts_with('<') {
        return Err(Unreadable::WebPage);
    }
    if text.contains("#EXT-X-STREAM-INF") || text.contains("#EXT-X-TARGETDURATION") {
        let own = own.ok_or(Unreadable::Empty)?;
        return Ok(Playlist {
            channels: vec![Entry {
                name: own.host_str().unwrap_or("Channel").to_owned(),
                address: own.to_string(),
                ..Entry::default()
            }],
            ..Playlist::default()
        });
    }

    let mut out = Playlist::default();
    let mut next: Option<Entry> = None;
    let mut long = false;
    // `#EXTGRP:` holds for the channels after it, until another; a channel's own group-title is stronger.
    let mut group: Option<String> = None;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(rest) = strip(line, "#EXTM3U") {
            let given = attributes(rest).0;
            for key in ["url-tvg", "x-tvg-url", "tvg-url"] {
                let guides = value(&given, key).unwrap_or_default();
                for guide in guides.split(',').map(str::trim) {
                    // Beside the list, as one on a receiver of one's own often is.
                    let beside = || Some(own?.join(guide).ok()?.to_string());
                    let guide = if web(guide) {
                        Some(guide.to_owned())
                    } else {
                        beside().filter(|g| !guide.is_empty() && web(g))
                    };
                    if let Some(guide) = guide.filter(|g| !out.guides.contains(g)) {
                        out.guides.push(guide);
                    }
                }
            }
        } else if let Some(rest) = strip(line, "#EXTINF:") {
            let (entry, seconds) = described(rest);
            long = seconds > 0.0;
            next = Some(entry);
        } else if let Some(rest) = strip(line, "#EXTGRP:") {
            let named = Some(rest.trim().to_owned()).filter(|g| !g.is_empty());
            match next.as_mut() {
                Some(entry) if entry.group.is_none() => entry.group = named,
                _ => group = named,
            }
        } else if let Some(rest) = strip(line, "#EXTVLCOPT:") {
            if let (Some(entry), Some((key, said))) = (next.as_mut(), rest.split_once('=')) {
                header(entry, key.trim().trim_start_matches("http-"), said.trim());
            }
        } else if line.starts_with('#') {
            continue;
        } else {
            let named = next.is_some();
            let mut entry = next.take().unwrap_or_default();
            let long = std::mem::take(&mut long);
            if entry.group.is_none() {
                entry.group.clone_from(&group);
            }
            if names::is_heading(&entry.name) {
                continue;
            }
            let Some(address) = address(line, own, &mut entry) else {
                out.unusable += usize::from(named);
                continue;
            };
            if is_a_film(&address, long) {
                out.films += 1;
                continue;
            }
            entry.address = address;
            if entry.name.is_empty() {
                entry.name = name_from(&entry.address);
            }
            if out.channels.len() == MOST {
                out.too_many = true;
                break;
            }
            entry.country = entry
                .country
                .take()
                .and_then(|c| names::country(&c))
                .or_else(|| names::country_of(&entry.name, &entry.group, &entry.guide_id));
            out.channels.push(entry);
        }
    }
    if out.channels.is_empty() {
        return Err(Unreadable::Empty);
    }
    Ok(out)
}

fn strip<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    let head = line.get(..tag.len())?;
    head.eq_ignore_ascii_case(tag).then(|| &line[tag.len()..])
}

/// `-1 tvg-id="…" group-title="…",Name`: the channel, and how long it says it is.
fn described(rest: &str) -> (Entry, f64) {
    let (given, name) = attributes(rest);
    let seconds = rest
        .split([' ', ','])
        .next()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(-1.0);
    let of = |key| value(&given, key);
    let name = Some(name.trim())
        .filter(|n| !n.is_empty())
        .or_else(|| of("tvg-name"))
        .unwrap_or_default();
    let days = ["catchup-days", "timeshift", "tvg-rec"]
        .into_iter()
        .find_map(|key| of(key)?.parse::<u32>().ok())
        .unwrap_or(0);
    let kind = of("catchup").or_else(|| of("catchup-type"));
    let mut entry = Entry {
        name: name.to_owned(),
        number: ["tvg-chno", "channel-number", "ch-number"]
            .into_iter()
            .find_map(|key| of(key)?.parse().ok()),
        // Several groups, "News;General": the first is the one a person would look under.
        group: of("group-title")
            .and_then(|g| g.split(';').next())
            .map(|g| g.trim().to_owned())
            .filter(|g| !g.is_empty() && !g.eq_ignore_ascii_case("undefined")),
        country: of("tvg-country").map(str::to_owned),
        language: of("tvg-language")
            .and_then(|l| l.split(';').next())
            .map(str::to_owned),
        logo: of("tvg-logo")
            .or_else(|| of("logo"))
            .filter(|l| web(l))
            .map(str::to_owned),
        guide_id: of("tvg-id").map(str::to_owned),
        catchup: kind.map(str::to_ascii_lowercase).map(|kind| Catchup {
            kind,
            days: if days == 0 { 1 } else { days.min(30) },
            source: of("catchup-source").map(str::to_owned),
        }),
        ..Entry::default()
    };
    for key in ["user-agent", "http-user-agent", "referrer", "http-referrer"] {
        if let Some(said) = of(key) {
            header(&mut entry, key.trim_start_matches("http-"), said);
        }
    }
    (entry, seconds)
}

/// The `key="value"` pairs of a line, and what follows the comma after the last of them.
///
/// A quote closes a value only before a space, a comma or the end, because services put quotes in names and do not
/// mark them (`tvg-name="The "Best" TV"`).
fn attributes(line: &str) -> (Vec<(String, String)>, &str) {
    let mut found = Vec::new();
    let bytes = line.as_bytes();
    let mut at = 0;
    let mut comma = None;
    while at < bytes.len() {
        match bytes[at] {
            b',' if comma.is_none() => {
                comma = Some(at);
                // Attributes after the name have been seen, but a name with an `=` in it is likelier.
                break;
            }
            b'=' if bytes.get(at + 1) == Some(&b'"') => {
                let from = line[..at].rfind([' ', '\t', ',', '"']).map_or(0, |i| i + 1);
                let open = at + 2;
                let close = (open..bytes.len()).find(|&i| {
                    bytes[i] == b'"' && matches!(bytes.get(i + 1), None | Some(b' ' | b'\t' | b','))
                });
                let Some(close) = close else {
                    // Left open: the value ends at the last comma, where the name starts.
                    let end = line[open..].rfind(',').map_or(line.len(), |i| open + i);
                    found.push((line[from..at].to_ascii_lowercase(), line[open..end].into()));
                    comma = Some(end).filter(|&i| i < line.len());
                    break;
                };
                found.push((
                    line[from..at].to_ascii_lowercase(),
                    line[open..close].trim().to_owned(),
                ));
                at = close + 1;
            }
            _ => at += 1,
        }
    }
    (found, comma.map_or("", |i| &line[i + 1..]))
}

fn value<'a>(given: &'a [(String, String)], key: &str) -> Option<&'a str> {
    let (_, said) = given.iter().find(|(k, _)| k == key)?;
    Some(said.as_str()).filter(|v| !v.is_empty())
}

fn header(entry: &mut Entry, key: &str, said: &str) {
    // A header is one line; anything else would be a second header of the list's choosing.
    let said = Some(said.to_owned()).filter(|v| !v.is_empty() && !v.contains(char::is_control));
    match key.to_ascii_lowercase().as_str() {
        "user-agent" => entry.user_agent = said,
        "referrer" | "referer" => entry.referrer = said,
        _ => {}
    }
}

fn web(address: &str) -> bool {
    Url::parse(address).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
}

/// An address as given, made whole, if it is one that may be opened. `address|User-Agent=…&Referer=…` is a way some
/// lists give headers.
fn address(line: &str, own: Option<&Url>, entry: &mut Entry) -> Option<String> {
    let (address, headers) = line.split_once('|').unwrap_or((line, ""));
    for (key, said) in url::form_urlencoded::parse(headers.as_bytes()) {
        header(entry, &key, &said);
    }
    let url = match Url::parse(address.trim()) {
        Err(url::ParseError::RelativeUrlWithoutBase) => own?.join(address.trim()).ok()?,
        parsed => parsed.ok()?,
    };
    SCHEMES.contains(&url.scheme()).then(|| url.to_string())
}

/// A film or an episode in the list, by its address: a service's lists have them beside the channels, by the ten thousand.
fn is_a_film(address: &str, long: bool) -> bool {
    const ENDINGS: &[&str] = &[".mp4", ".mkv", ".avi", ".mov", ".m4v", ".wmv", ".flv"];
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    let path = url.path().to_ascii_lowercase();
    long || ENDINGS.iter().any(|e| path.ends_with(e))
        || path.starts_with("/movie/")
        || path.starts_with("/series/")
}

fn name_from(address: &str) -> String {
    let Ok(url) = Url::parse(address) else {
        return address.to_owned();
    };
    let last = url.path_segments().and_then(|mut s| s.next_back());
    let last = last.unwrap_or_default();
    let stem = last.rsplit_once('.').map_or(last, |(stem, _)| stem);
    match stem {
        "" | "index" | "playlist" | "master" | "live" | "stream" => {
            url.host_str().unwrap_or(address).to_owned()
        }
        stem => stem.replace(['_', '-'], " "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(line: &str) -> Entry {
        let text = format!("#EXTM3U\n{line}\nhttp://tv.example/1.ts\n");
        read(&text, None).unwrap().channels.remove(0)
    }

    #[test]
    fn a_channel_and_everything_said_of_it() {
        let text = "\u{feff}#EXTM3U url-tvg=\"https://guide.example/a.xml,https://guide.example/b.xml.gz\"\r\n\
            #EXTINF:-1 tvg-id=\"news.uk\" tvg-name=\"News\" tvg-logo=\"https://img.example/n.png\" tvg-chno=\"12\" tvg-language=\"English;Welsh\" group-title=\"News;General\",The News, at Ten\r\n\
            #EXTVLCOPT:http-user-agent=Box/1.0\r\n\
            #EXTVLCOPT:http-referrer=https://tv.example/\r\n\
            https://tv.example/news/index.m3u8\r\n";
        let list = read(text.trim_start_matches('\u{feff}'), None).unwrap();
        assert_eq!(
            list.guides,
            [
                "https://guide.example/a.xml",
                "https://guide.example/b.xml.gz"
            ]
        );
        assert_eq!(
            list.channels,
            [Entry {
                name: "The News, at Ten".into(),
                number: Some(12),
                group: Some("News".into()),
                country: Some("GB".into()),
                language: Some("English".into()),
                logo: Some("https://img.example/n.png".into()),
                guide_id: Some("news.uk".into()),
                address: "https://tv.example/news/index.m3u8".into(),
                user_agent: Some("Box/1.0".into()),
                referrer: Some("https://tv.example/".into()),
                catchup: None,
            }]
        );
    }

    #[test]
    fn quotes_and_commas_a_service_did_not_think_about() {
        assert_eq!(
            one("#EXTINF:-1 tvg-name=\"The \"Best\" TV\" group-title=\"A, B\",Best").group,
            Some("A, B".into())
        );
        // Left open: the name is still after the last comma.
        assert_eq!(
            one("#EXTINF:-1 group-title=\"Films,Channel 9").name,
            "Channel 9"
        );
        assert_eq!(one("#EXTINF:-1,Plain").name, "Plain");
        assert_eq!(one("#EXTINF:-1 tvg-name=\"Only here\",").name, "Only here");
        assert_eq!(
            one("#extinf:0 TVG-ID=\"x\",Lower").guide_id,
            Some("x".into())
        );
    }

    #[test]
    fn a_group_line_holds_until_the_next() {
        let text = "#EXTM3U\n#EXTGRP:News\n#EXTINF:-1,A\nhttp://tv.example/a\n#EXTINF:-1,B\nhttp://tv.example/b\n\
            #EXTINF:-1 group-title=\"Sport\",C\nhttp://tv.example/c\n#EXTINF:-1,D\n#EXTGRP:Films\nhttp://tv.example/d\n";
        let groups: Vec<_> = read(text, None).unwrap().channels;
        let groups: Vec<_> = groups.iter().map(|c| c.group.as_deref().unwrap()).collect();
        assert_eq!(groups, ["News", "News", "Sport", "Films"]);
    }

    #[test]
    fn films_and_headings_are_not_channels() {
        let text = "#EXTM3U\n#EXTINF:-1,##### UK #####\nhttp://tv.example/0\n#EXTINF:-1,A film\nhttp://tv.example/movie/u/p/1.mkv\n\
            #EXTINF:5400,Another\nhttp://tv.example/2\n#EXTINF:-1,A channel\nhttp://tv.example/3.ts\n";
        let list = read(text, None).unwrap();
        assert_eq!(list.films, 2);
        assert_eq!(list.channels.len(), 1);
        assert_eq!(list.channels[0].name, "A channel");

        // By where they are, whatever they end in.
        let text = "#EXTM3U\n#EXTINF:-1,A film\nhttp://tv.example/movie/u/p/1.ts\n#EXTINF:-1,An episode\n\
            http://tv.example/series/u/p/1.ts\n#EXTINF:-1 group-title=\"Undefined\",A channel\nhttp://tv.example/3.ts\n";
        let list = read(text, None).unwrap();
        assert_eq!((list.films, list.channels.len()), (2, 1));
        assert_eq!(list.channels[0].group, None);
    }

    #[test]
    fn an_address_may_not_be_this_pcs_own() {
        let text =
            "#EXTM3U\n#EXTINF:-1,File\nfile:///C:/Windows/win.ini\n#EXTINF:-1,Edl\nedl://a;b\n\
            #EXTINF:-1,Path\nC:\\secret.txt\n#EXTINF:-1,Multicast\nudp://@239.0.0.1:1234\n";
        let list = read(text, None).unwrap();
        assert_eq!(list.unusable, 3);
        assert_eq!(list.channels.len(), 1);
        assert_eq!(list.channels[0].name, "Multicast");
    }

    #[test]
    fn relative_addresses_and_headers_after_a_bar() {
        let own = Url::parse("https://tv.example/lists/all.m3u").unwrap();
        let text = "#EXTM3U\n#EXTINF:-1,A\n../a.m3u8|User-Agent=Box%2F2&Referer=https%3A%2F%2Ftv.example%2F\n";
        let a = read(text, Some(&own)).unwrap().channels.remove(0);
        assert_eq!(a.address, "https://tv.example/a.m3u8");
        assert_eq!(a.user_agent.as_deref(), Some("Box/2"));
        assert_eq!(a.referrer.as_deref(), Some("https://tv.example/"));
        // Without an address of its own, a relative one names nothing.
        assert_eq!(read(text, None), Err(Unreadable::Empty));
    }

    #[test]
    fn a_header_is_one_line() {
        let mut entry = Entry::default();
        header(&mut entry, "User-Agent", "Box\r\nCookie: a=b");
        assert_eq!(entry.user_agent, None);
    }

    #[test]
    fn a_channels_own_stream_is_that_channel() {
        let own = Url::parse("https://news.example/live/master.m3u8").unwrap();
        let text = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1280000\nlow.m3u8\n";
        let list = read(text, Some(&own)).unwrap();
        assert_eq!(list.channels[0].name, "news.example");
        assert_eq!(list.channels[0].address, own.as_str());
    }

    #[test]
    fn a_web_page_and_an_empty_list_are_said_to_be_so() {
        assert_eq!(
            read("<!DOCTYPE html><html>", None),
            Err(Unreadable::WebPage)
        );
        assert_eq!(read("#EXTM3U\n", None), Err(Unreadable::Empty));
    }

    #[test]
    fn addresses_alone_are_a_list_too() {
        let list = read(
            "https://tv.example/city_news.m3u8\nhttps://b.example/index.m3u8\n",
            None,
        );
        let names: Vec<_> = list.unwrap().channels.into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["city news", "b.example"]);
    }

    #[test]
    fn whatever_it_was_saved_as() {
        assert_eq!(text_of("\u{feff}é".as_bytes()), "é");
        assert_eq!(text_of(&[0xFF, 0xFE, 0xE9, 0x00]), "é");
        assert_eq!(text_of(&[0xFE, 0xFF, 0x00, 0xE9]), "é");
        assert_eq!(text_of(&[b'T', 0xE9, b'l', 0xE9, 0x96]), "Télé–");
    }

    #[test]
    fn what_a_channel_keeps_of_what_it_has_shown() {
        let c = one("#EXTINF:-1 catchup=\"shift\" catchup-days=\"7\",A")
            .catchup
            .unwrap();
        assert_eq!((c.kind.as_str(), c.days, c.source), ("shift", 7, None));
        assert_eq!(one("#EXTINF:-1 catchup-days=\"7\",A").catchup, None);
    }

    #[test]
    fn no_more_than_the_most() {
        let mut text = String::from("#EXTM3U\n");
        for i in 0..MOST + 5 {
            text.push_str(&format!("#EXTINF:-1,C{i}\nhttp://tv.example/{i}\n"));
        }
        let list = read(&text, None).unwrap();
        assert!(list.too_many);
        assert_eq!(list.channels.len(), MOST);
    }
}
