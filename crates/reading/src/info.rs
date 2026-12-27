//! What a book says of itself: `ComicInfo.xml` in an archive (the page beside this reads an EPUB's own). Its words are
//! somebody's typing, so each is taken for what it is worth and an odd one costs only itself.

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::pages::Mark;

/// Which way pages follow one another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    #[default]
    LeftToRight,
    /// Manga as it was printed.
    RightToLeft,
}

/// Whom a book says it is for. Only what is said plainly is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Age {
    Children,
    Teenagers,
    Adults,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Writer,
    Artist,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Info {
    pub title: Option<String>,
    pub series: Option<String>,
    /// The issue or chapter. Not always whole: 12.5 exists.
    pub number: Option<f64>,
    pub volume: Option<f64>,
    pub year: Option<i32>,
    pub summary: Option<String>,
    pub people: Vec<(Role, String)>,
    pub publisher: Option<String>,
    pub genres: Vec<String>,
    pub language: Option<String>,
    pub direction: Option<Direction>,
    /// It is manga, whichever way it is read.
    pub manga: bool,
    pub age: Option<Age>,
    /// Chapters it marks, by page.
    pub marks: Vec<Mark>,
}

/// Read a `ComicInfo.xml`. Whatever it holds up to where it breaks off is kept.
pub fn comic_info(xml: &[u8]) -> Info {
    let text = decoded(xml);
    let mut reader = Reader::from_str(&text);
    reader.config_mut().check_end_names = false;
    reader.config_mut().allow_dangling_amp = true;
    reader.config_mut().allow_unmatched_ends = true;
    let mut info = Info::default();
    let mut said = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag)) => {
                said.clear();
                mark(&tag, &mut info);
            }
            Ok(Event::Empty(tag)) => mark(&tag, &mut info),
            Ok(Event::Text(t)) => said.push_str(&t.decode().unwrap_or_default()),
            Ok(Event::CData(t)) => said.push_str(&String::from_utf8_lossy(&t.into_inner())),
            Ok(Event::GeneralRef(r)) => said.push_str(&entity(&String::from_utf8_lossy(&r))),
            Ok(Event::End(tag)) => {
                let words = said.trim();
                if !words.is_empty() {
                    field(&mut info, tag.name().as_ref(), words);
                }
                said.clear();
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    info
}

fn field(info: &mut Info, name: &[u8], words: &str) {
    let some = || Some(words.to_owned());
    match name {
        b"Title" => info.title = some(),
        b"Series" => info.series = some(),
        b"Number" => info.number = number(words),
        // Some write the year a series began here. That is no volume.
        b"Volume" => info.volume = number(words).filter(|v| *v < 1000.0),
        b"Year" => info.year = words.parse().ok().filter(|y| (1800..2200).contains(y)),
        b"Summary" => info.summary = some(),
        b"Publisher" => info.publisher = some(),
        b"Genre" => info.genres = list(words),
        b"LanguageISO" => {
            info.language = Some(
                words
                    .split('-')
                    .next()
                    .unwrap_or(words)
                    .to_ascii_lowercase(),
            )
            .filter(|l| l.len() == 2)
        }
        b"Writer" => add(info, Role::Writer, words),
        b"Penciller" => add(info, Role::Artist, words),
        b"Manga" => {
            info.manga =
                !words.eq_ignore_ascii_case("no") && !words.eq_ignore_ascii_case("unknown");
            if words.eq_ignore_ascii_case("YesAndRightToLeft") {
                info.direction = Some(Direction::RightToLeft);
            }
        }
        b"AgeRating" => info.age = age(words),
        _ => {}
    }
}

fn add(info: &mut Info, role: Role, words: &str) {
    for name in list(words) {
        info.people.push((role, name));
    }
}

fn list(words: &str) -> Vec<String> {
    words
        .split([',', ';'])
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `12`, `12.5`, `012`. A half written as a sign is a half.
pub(crate) fn number(words: &str) -> Option<f64> {
    let (words, half) = match words.trim().strip_suffix('½') {
        Some(rest) => (rest, 0.5),
        None => (words.trim(), 0.0),
    };
    let n = if words.is_empty() && half > 0.0 {
        0.0
    } else {
        words.parse::<f64>().ok()?
    };
    (n.is_finite() && (0.0..100_000.0).contains(&n)).then_some(n + half)
}

fn age(words: &str) -> Option<Age> {
    let w = words.to_ascii_lowercase();
    Some(match w.as_str() {
        "everyone" | "early childhood" | "g" | "kids to adults" | "everyone 10+" => Age::Children,
        "teen" | "pg" => Age::Teenagers,
        "mature 17+" | "m" | "ma15+" | "r18+" | "x18+" | "adults only 18+" => Age::Adults,
        _ => return None,
    })
}

/// `<Page Image="23" Bookmark="Chapter 2"/>`.
fn mark(tag: &BytesStart<'_>, info: &mut Info) {
    if tag.name().as_ref() != b"Page" {
        return;
    }
    let of = |name: &[u8]| {
        tag.attributes()
            .with_checks(false)
            .flatten()
            .find(|a| a.key.as_ref() == name)
            .map(|a| unescaped(&String::from_utf8_lossy(&a.value)))
    };
    if let (Some(page), Some(title)) = (of(b"Image").and_then(|n| n.parse().ok()), of(b"Bookmark"))
    {
        if !title.trim().is_empty() {
            info.marks.push(Mark {
                title: title.trim().to_owned(),
                page,
            });
        }
    }
}

/// Text whose first bytes may say it is UTF-16, which Windows programs still write.
pub(crate) fn decoded(bytes: &[u8]) -> String {
    let wide = |order: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|b| order([b[0], b[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
            .into_owned(),
    }
}

/// `&amp;`, `&#233;` and the few others, in words that are not read by the parser.
pub(crate) fn unescaped(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    let mut rest = words;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        match rest.find(';').filter(|end| *end < 10) {
            Some(end) => {
                out.push_str(&entity(&rest[..end]));
                rest = &rest[end + 1..];
            }
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> String {
    let code = name
        .strip_prefix("#x")
        .or(name.strip_prefix("#X"))
        .map(|h| u32::from_str_radix(h, 16).ok());
    let code = code.or_else(|| name.strip_prefix('#').map(|d| d.parse().ok()));
    match (code, name) {
        (Some(code), _) => code
            .and_then(char::from_u32)
            .map(String::from)
            .unwrap_or_default(),
        (_, "amp") => "&".into(),
        (_, "lt") => "<".into(),
        (_, "gt") => ">".into(),
        (_, "quot") => "\"".into(),
        (_, "apos") => "'".into(),
        (_, "nbsp") => " ".into(),
        _ => format!("&{name};"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comic_says_what_it_is() {
        let info = comic_info(
            br#"<?xml version="1.0"?><ComicInfo xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
            <Title>The Ferry &amp; the Fog</Title><Series>Harbour Lights</Series><Number>12.5</Number><Volume>3</Volume>
            <Year>1988</Year><Summary>A ferry does not come back.</Summary><Writer>Ann Reyes, Tom Vale</Writer>
            <Penciller>Ann Reyes</Penciller><Genre>Drama, Mystery</Genre><LanguageISO>en-GB</LanguageISO>
            <Manga>YesAndRightToLeft</Manga><AgeRating>Teen</AgeRating>
            <Pages><Page Image="0" Type="FrontCover"/><Page Image="23" Bookmark="Chapter 2"/></Pages></ComicInfo>"#,
        );
        assert_eq!(info.title.as_deref(), Some("The Ferry & the Fog"));
        assert_eq!(info.series.as_deref(), Some("Harbour Lights"));
        assert_eq!(
            (info.number, info.volume, info.year),
            (Some(12.5), Some(3.0), Some(1988))
        );
        assert_eq!(info.people.len(), 3);
        assert_eq!(info.genres, ["Drama", "Mystery"]);
        assert_eq!(info.language.as_deref(), Some("en"));
        assert_eq!(
            (info.direction, info.manga, info.age),
            (Some(Direction::RightToLeft), true, Some(Age::Teenagers))
        );
        assert_eq!(
            info.marks,
            [Mark {
                title: "Chapter 2".into(),
                page: 23
            }]
        );
    }

    #[test]
    fn what_makes_no_sense_costs_only_itself() {
        let info = comic_info(b"<ComicInfo><Series>Tidefall</Series><Number>one</Number><Volume>1986</Volume><Year>0</Year><Manga>No</Manga><AgeRating>Unknown</AgeRating><Summary>Cut");
        assert_eq!(
            info,
            Info {
                series: Some("Tidefall".into()),
                ..Info::default()
            }
        );
        let crossed = comic_info(
            b"<ComicInfo><Pages><Page></Pages><Series>Tidefall</Series></Other><Volume>3</Volume>",
        );
        assert_eq!(crossed.series.as_deref(), Some("Tidefall"));
        assert_eq!(crossed.volume, Some(3.0));
        assert_eq!(comic_info(b""), Info::default());
        assert_eq!(comic_info(b"\xff\xfe<\0"), Info::default());
        assert_eq!(number("½"), Some(0.5));
        assert_eq!(number("3½"), Some(3.5));
        assert_eq!(number("-1"), None);
        assert_eq!(number("inf"), None);
    }

    #[test]
    fn text_written_by_windows_programs_is_read() {
        let mut wide = vec![0xff, 0xfe];
        for u in "<ComicInfo><Series>Müller</Series></ComicInfo>".encode_utf16() {
            wide.extend(u.to_le_bytes());
        }
        assert_eq!(comic_info(&wide).series.as_deref(), Some("Müller"));
        assert_eq!(unescaped("a &amp; b &#233; & c"), "a & b é & c");
    }
}
