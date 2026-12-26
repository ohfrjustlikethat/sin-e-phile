//! Reading a television guide in XMLTV: which channel shows what, from when to when.
//!
//! A guide for a few thousand channels is a few hundred megabytes of XML, so it is read as it comes, one programme at a
//! time, and only what is asked for is kept: channels the person has, on days still worth showing.

use std::io::{BufRead, BufReader, Read};

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

/// More than this, unpacked, is not a guide: gzip can make a gigabyte of a megabyte.
const MOST_BYTES: u64 = 2 << 30;
/// A description longer than this is cut: the page shows a paragraph.
const LONGEST_TEXT: usize = 600;

/// A channel the guide knows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuideChannel {
    pub id: String,
    pub names: Vec<String>,
    pub icon: Option<String>,
}

/// One programme. Times are seconds since 1970.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Programme {
    pub channel: String,
    pub start: i64,
    /// 0 when the guide does not say: it ends when the next one starts.
    pub stop: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub about: Option<String>,
    pub category: Option<String>,
    pub year: Option<i32>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub picture: Option<String>,
    /// Shown for the first time.
    pub new: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum GuideError {
    #[error("that address gave a web page, not a television guide")]
    WebPage,
    #[error("the guide could not be read: {0}")]
    Read(String),
}

/// What of a guide is worth keeping: programmes still on after `from` and starting before `until`.
#[derive(Debug, Clone, Copy)]
pub struct Days {
    pub from: i64,
    pub until: i64,
}

/// Read a guide, plain or gzipped. `channel` is told of each channel and says whether its programmes are wanted;
/// `programme` is given each of those. Guides list their channels first; a programme of a channel never listed is asked
/// about by its id alone.
///
/// What was read before a guide broke off has been given already, and is good: a guide cut short is common.
pub fn read(
    from: impl Read,
    days: Days,
    mut channel: impl FnMut(GuideChannel) -> bool,
    mut programme: impl FnMut(Programme),
) -> Result<usize, GuideError> {
    let mut from = BufReader::with_capacity(1 << 16, from);
    let start = from
        .fill_buf()
        .map_err(|e| GuideError::Read(e.to_string()))?;
    let packed = start.starts_with(&[0x1f, 0x8b]);
    let from: Box<dyn Read> = if packed {
        Box::new(flate2::bufread::MultiGzDecoder::new(from))
    } else {
        Box::new(from)
    };
    let mut reader = Reader::from_reader(BufReader::with_capacity(1 << 16, from.take(MOST_BYTES)));
    // Services leave tags open and `&` bare; one bad programme must not end the guide.
    reader.config_mut().check_end_names = false;
    reader.config_mut().allow_dangling_amp = true;
    reader.config_mut().allow_unmatched_ends = true;

    let mut wanted = std::collections::HashMap::<String, bool>::new();
    let mut buffer = Vec::new();
    let (mut text, mut kept, mut seen) = (String::new(), 0, false);
    let mut now = Inside::Nothing;
    loop {
        buffer.clear();
        let event = match reader.read_event_into(&mut buffer) {
            Ok(event) => event,
            Err(_) if seen => return Ok(kept),
            Err(e) => return Err(GuideError::Read(e.to_string())),
        };
        let (tag, alone) = match event {
            Event::Start(tag) => (tag, false),
            Event::Empty(tag) => (tag, true),
            Event::Text(t) => {
                text.push_str(&t.decode().unwrap_or_default());
                continue;
            }
            Event::CData(t) => {
                text.push_str(&String::from_utf8_lossy(&t.into_inner()));
                continue;
            }
            Event::GeneralRef(r) => {
                text.push_str(&entity(&String::from_utf8_lossy(&r)));
                continue;
            }
            Event::End(tag) => {
                match (&mut now, tag.name().as_ref()) {
                    (Inside::Channel(c), b"channel") => {
                        let c = std::mem::take(c);
                        let id = c.id.clone();
                        let yes = !id.is_empty() && channel(c);
                        wanted.insert(id, yes);
                        now = Inside::Nothing;
                    }
                    (Inside::Programme(p, _), b"programme") => {
                        let p = std::mem::take(p);
                        if !p.title.is_empty() {
                            programme(p);
                            kept += 1;
                        }
                        now = Inside::Nothing;
                    }
                    (Inside::Channel(c), b"display-name") => {
                        let name = tidy(&text);
                        if !name.is_empty() {
                            c.names.push(name);
                        }
                    }
                    (Inside::Programme(p, system), end) => said(p, end, &text, system),
                    _ => {}
                }
                text.clear();
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        text.clear();
        match (&mut now, tag.name().as_ref()) {
            (_, b"html" | b"HTML") if !seen => return Err(GuideError::WebPage),
            (_, b"tv") => seen = true,
            (_, b"channel") => {
                seen = true;
                now = Inside::Channel(GuideChannel {
                    id: attribute(&tag, b"id").unwrap_or_default(),
                    ..GuideChannel::default()
                });
            }
            (_, b"programme") => {
                seen = true;
                now = begun(&tag, days, &mut wanted, &mut channel);
            }
            (Inside::Channel(c), b"icon") => c.icon = c.icon.take().or(attribute(&tag, b"src")),
            (Inside::Programme(p, _), b"icon") => {
                p.picture = p.picture.take().or(attribute(&tag, b"src"));
            }
            (Inside::Programme(p, _), b"new" | b"premiere") => p.new = true,
            (Inside::Programme(_, system), b"episode-num") => {
                *system = attribute(&tag, b"system").unwrap_or_default();
            }
            _ => {}
        }
        if alone && matches!(tag.name().as_ref(), b"channel" | b"programme") {
            now = Inside::Nothing;
        }
    }
    if seen {
        Ok(kept)
    } else {
        Err(GuideError::WebPage)
    }
}

/// Which element's insides are being read.
enum Inside {
    Nothing,
    Channel(GuideChannel),
    /// With the way its `episode-num` is written.
    Programme(Programme, String),
}

fn begun(
    tag: &BytesStart<'_>,
    days: Days,
    wanted: &mut std::collections::HashMap<String, bool>,
    channel: &mut impl FnMut(GuideChannel) -> bool,
) -> Inside {
    let (Some(id), Some(start)) = (
        attribute(tag, b"channel"),
        attribute(tag, b"start").and_then(|t| moment(&t)),
    ) else {
        return Inside::Nothing;
    };
    let stop = attribute(tag, b"stop").and_then(|t| moment(&t));
    let stop = stop.filter(|stop| *stop > start).unwrap_or(0);
    if start >= days.until || (stop > 0 && stop <= days.from) || (stop == 0 && start < days.from) {
        return Inside::Nothing;
    }
    let yes = *wanted.entry(id.clone()).or_insert_with(|| {
        channel(GuideChannel {
            id: id.clone(),
            ..GuideChannel::default()
        })
    });
    if !yes {
        return Inside::Nothing;
    }
    let programme = Programme {
        channel: id,
        start,
        stop,
        ..Programme::default()
    };
    Inside::Programme(programme, String::new())
}

/// What one element of a programme says. A guide in several languages repeats the element; the first is the channel's own.
fn said(p: &mut Programme, element: &[u8], text: &str, system: &str) {
    let text = tidy(text);
    if text.is_empty() {
        return;
    }
    let first = |have: &mut Option<String>, text: String| {
        have.get_or_insert(text);
    };
    match element {
        b"title" if p.title.is_empty() => p.title = text,
        b"sub-title" => first(&mut p.subtitle, text),
        b"desc" => first(&mut p.about, cut(text)),
        b"category" => first(&mut p.category, text),
        b"date" => p.year = p.year.or_else(|| text.get(..4)?.parse().ok()),
        b"episode-num" => {
            let (season, episode) = numbers(&text, system);
            p.season = p.season.or(season);
            p.episode = p.episode.or(episode);
        }
        _ => {}
    }
}

fn attribute(tag: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    let mut all = tag.attributes();
    let mut all = all.with_checks(false).flatten();
    let found = all.find(|a| a.key.as_ref() == key)?;
    let raw = String::from_utf8_lossy(&found.value).into_owned();
    let said = quick_xml::escape::unescape(&raw).map_or(raw.clone(), |s| s.into_owned());
    Some(said.trim().to_owned()).filter(|s| !s.is_empty())
}

fn entity(name: &str) -> String {
    match name {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        "nbsp" => " ".into(),
        _ => name
            .strip_prefix('#')
            .and_then(|n| match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => n.parse().ok(),
            })
            .and_then(char::from_u32)
            .map(String::from)
            .unwrap_or_default(),
    }
}

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cut(text: String) -> String {
    match text.char_indices().nth(LONGEST_TEXT) {
        None => text,
        Some((at, _)) => {
            let at = text[..at].rfind(' ').unwrap_or(at);
            format!("{}…", text[..at].trim_end_matches([',', '.', ' ']))
        }
    }
}

/// "20261226183000 +0100" in seconds since 1970. Seconds and minutes may be left out; without an offset it is UTC.
pub fn moment(said: &str) -> Option<i64> {
    let digits = said.bytes().take_while(u8::is_ascii_digit).count();
    if !(8..=14).contains(&digits) || digits % 2 != 0 {
        return None;
    }
    let part = |from: usize, to: usize| -> Option<u32> {
        if from >= digits {
            return Some(0);
        }
        said.get(from..to)?.parse().ok()
    };
    let month = u8::try_from(part(4, 6)?).ok()?;
    let date = time::Date::from_calendar_date(
        i32::try_from(part(0, 4)?).ok()?,
        time::Month::try_from(month).ok()?,
        u8::try_from(part(6, 8)?).ok()?,
    )
    .ok()?;
    let (hour, minute, second) = (part(8, 10)?, part(10, 12)?, part(12, 14)?);
    if hour > 24 || minute > 59 || second > 60 {
        return None;
    }
    let days =
        i64::from(date.to_julian_day() - time::macros::date!(1970 - 01 - 01).to_julian_day());
    let at = days * 86_400 + i64::from(hour * 3600 + minute * 60 + second);
    Some(at - offset(said[digits..].trim()))
}

/// "+0100", "+01:00" or "-0330" in seconds; anything else, "UTC" and "GMT" among them, is none.
fn offset(said: &str) -> i64 {
    let (sign, rest) = match said.as_bytes().first() {
        Some(b'+') => (1, &said[1..]),
        Some(b'-') => (-1, &said[1..]),
        _ => return 0,
    };
    let digits: String = rest.chars().filter(char::is_ascii_digit).take(4).collect();
    if digits.len() != 4 {
        return 0;
    }
    let n: i64 = digits.parse().unwrap_or(0);
    sign * ((n / 100) * 3600 + (n % 100) * 60)
}

/// The season and the episode. `xmltv_ns` counts from zero ("1.4.0/1" is season 2, episode 5); anything else is as a
/// person writes it ("S02E05", "2x05").
fn numbers(said: &str, system: &str) -> (Option<i32>, Option<i32>) {
    if system.eq_ignore_ascii_case("xmltv_ns") {
        let mut parts = said.split('.').map(|part| {
            let of = part.split('/').next().unwrap_or_default();
            of.trim().parse::<i32>().ok().map(|n| n + 1)
        });
        return (parts.next().flatten(), parts.next().flatten());
    }
    // A programme's number in somebody's database, not in its show.
    if system.eq_ignore_ascii_case("dd_progid") {
        return (None, None);
    }
    let low = said.to_ascii_lowercase();
    if let Some((season, rest)) = after(&low, 's') {
        return (Some(season), after(rest, 'e').map(|(n, _)| n));
    }
    if let Some((season, episode)) = low.split_once('x') {
        if let (Ok(season), Ok(episode)) = (season.trim().parse(), episode.trim().parse()) {
            return (Some(season), Some(episode));
        }
    }
    (None, after(&low, 'e').map(|(n, _)| n))
}

/// The number after a word that starts with `mark` ("s2", "season 2", "ep. 5"), and what follows it.
fn after(text: &str, mark: char) -> Option<(i32, &str)> {
    let rest = &text[text.find(mark)? + mark.len_utf8()..];
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_lowercase() || c == '.' || c == ' ');
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    Some((rest[..digits].parse().ok()?, &rest[digits..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Days = Days {
        from: 0,
        until: i64::MAX,
    };

    fn programmes(xml: &str, days: Days) -> Vec<Programme> {
        let mut out = Vec::new();
        read(xml.as_bytes(), days, |_| true, |p| out.push(p)).unwrap();
        out
    }

    const GUIDE: &str = r#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE tv SYSTEM "xmltv.dtd">
<tv generator-info-name="x">
 <channel id="one.uk"><display-name>Channel One</display-name><display-name>One &amp; Only</display-name><icon src="https://img.example/1.png"/></channel>
 <channel id="two.uk"><display-name>Two</display-name></channel>
 <programme start="20261226180000 +0000" stop="20261226193000 +0000" channel="one.uk">
  <title lang="en">Night &amp; Day</title><title lang="fr">Nuit et jour</title><sub-title>The first &#8211; part</sub-title>
  <desc>Two  people
   meet.</desc><date>19460710</date><category>Film</category><category>Drama</category><icon src="https://img.example/p.jpg"/>
  <episode-num system="onscreen">S2 E5</episode-num><new/>
 </programme>
 <programme start="20261226193000 +0000" channel="two.uk"><title>News</title></programme>
</tv>"#;

    #[test]
    fn a_guide_is_channels_and_what_they_show() {
        let (mut channels, mut out) = (Vec::new(), Vec::new());
        let kept = read(
            GUIDE.as_bytes(),
            ALL,
            |c| {
                channels.push(c.clone());
                c.id == "one.uk"
            },
            |p| out.push(p),
        );
        assert_eq!(kept.unwrap(), 1);
        assert_eq!(channels.len(), 2);
        assert_eq!(channels[0].names, ["Channel One", "One & Only"]);
        assert_eq!(
            channels[0].icon.as_deref(),
            Some("https://img.example/1.png")
        );
        assert_eq!(
            out,
            [Programme {
                channel: "one.uk".into(),
                start: 1_798_308_000,
                stop: 1_798_313_400,
                title: "Night & Day".into(),
                subtitle: Some("The first – part".into()),
                about: Some("Two people meet.".into()),
                category: Some("Film".into()),
                year: Some(1946),
                season: Some(2),
                episode: Some(5),
                picture: Some("https://img.example/p.jpg".into()),
                new: true,
            }]
        );
    }

    #[test]
    fn a_gzipped_guide_is_the_same_guide() {
        use std::io::Write;
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(GUIDE.as_bytes()).unwrap();
        let packed = packed.finish().unwrap();
        assert_eq!(read(&packed[..], ALL, |_| true, |_| {}).unwrap(), 2);
    }

    #[test]
    fn only_days_worth_showing() {
        let at = |from, until| programmes(GUIDE, Days { from, until }).len();
        assert_eq!(at(1_798_308_000, i64::MAX), 2, "still on");
        assert_eq!(at(1_798_313_400, i64::MAX), 1, "over as the evening starts");
        assert_eq!(at(0, 1_798_313_400), 1, "starts after the last day");
        assert_eq!(
            at(1_798_313_401, i64::MAX),
            0,
            "began before, and does not say when it ends"
        );
    }

    #[test]
    fn a_guide_that_breaks_off_is_kept_as_far_as_it_goes() {
        let cut = &GUIDE[..GUIDE.find("News").unwrap()];
        assert_eq!(programmes(cut, ALL).len(), 1);
        // And one that is not well made goes on past the fault.
        let bad = GUIDE.replace("Two</display-name>", "Two & more</name>");
        assert_eq!(programmes(&bad, ALL).len(), 2);
    }

    #[test]
    fn a_programme_of_a_channel_never_listed_is_asked_about() {
        let xml =
            r#"<tv><programme start="20260101" channel="x"><title>A</title></programme></tv>"#;
        let mut asked = Vec::new();
        read(
            xml.as_bytes(),
            ALL,
            |c| {
                asked.push(c.id);
                false
            },
            |_| panic!("not wanted"),
        )
        .unwrap();
        assert_eq!(asked, ["x"]);
    }

    #[test]
    fn a_web_page_is_not_a_guide() {
        for page in [
            "<!DOCTYPE html><html><body>Sign in</body></html>",
            "",
            "Not found",
        ] {
            let read = read(page.as_bytes(), ALL, |_| true, |_| {});
            assert!(matches!(read, Err(GuideError::WebPage)), "{page}");
        }
    }

    #[test]
    fn moments_however_they_are_written() {
        assert_eq!(moment("19700101000000"), Some(0));
        assert_eq!(moment("19700101010000 +0100"), Some(0));
        assert_eq!(moment("19700101010000 +01:00"), Some(0));
        assert_eq!(moment("196912312030 -0330"), Some(0));
        assert_eq!(moment("20261226"), Some(1_798_243_200));
        assert_eq!(moment("20261226180000 GMT"), Some(1_798_308_000));
        for bad in [
            "",
            "2026",
            "20261326000000",
            "20261226250000",
            "20261226186000",
            "2026122618300",
            "2026122618300000",
            "tomorrow",
        ] {
            assert_eq!(moment(bad), None, "{bad}");
        }
    }

    #[test]
    fn seasons_and_episodes() {
        assert_eq!(numbers("1.4.0/1", "xmltv_ns"), (Some(2), Some(5)));
        assert_eq!(numbers(" . 11/24 . ", "xmltv_ns"), (None, Some(12)));
        assert_eq!(numbers("S02E05", "onscreen"), (Some(2), Some(5)));
        assert_eq!(numbers("Season 2 Ep. 5", "onscreen"), (Some(2), Some(5)));
        assert_eq!(numbers("2x05", ""), (Some(2), Some(5)));
        assert_eq!(numbers("E12", ""), (None, Some(12)));
        assert_eq!(numbers("EP012345670012", "dd_progid"), (None, None));
        assert_eq!(numbers("live", ""), (None, None));
    }

    #[test]
    fn a_long_description_ends_at_a_word() {
        let long = cut("word ".repeat(300).trim().to_owned());
        assert!(long.ends_with("word…"));
        assert!(long.chars().count() <= LONGEST_TEXT + 1);
    }
}
