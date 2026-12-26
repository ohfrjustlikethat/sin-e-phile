//! Watching what a channel has already shown, where its service keeps it: the address of a moment gone by.
//!
//! There are five ways of asking, by the names playlists give them. Each is a template or a fixed change to the
//! channel's own address.

use url::Url;

use crate::m3u::Catchup;

/// When a programme was on, and when it is now, in seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct When {
    pub start: i64,
    pub stop: i64,
    pub now: i64,
}

/// Whether a programme can still be asked for: it has started, and the service keeps that many days.
pub fn kept(catchup: &Catchup, start: i64, now: i64) -> bool {
    start < now && start > now - i64::from(catchup.days) * 86_400
}

/// Where a programme that was on plays from, or nothing if its way of asking is not one of these.
pub fn address(channel: &str, catchup: &Catchup, when: When) -> Option<String> {
    let source = catchup.source.as_deref();
    let made = match catchup.kind.as_str() {
        "default" | "fs-default" => filled(source?, when),
        "append" => format!("{channel}{}", filled(source?, when)),
        "shift" | "timeshift" | "archive" => {
            let joint = if channel.contains('?') { '&' } else { '?' };
            filled(&format!("{channel}{joint}utc={{utc}}&lutc={{lutc}}"), when)
        }
        "flussonic" | "flussonic-hls" | "flussonic-ts" | "fs" => flussonic(channel, when)?,
        "xc" => xtream(channel, when)?,
        _ => return None,
    };
    let url = Url::parse(&made).ok()?;
    matches!(url.scheme(), "http" | "https" | "rtsp").then_some(made)
}

/// `…/news/index.m3u8?token=x` is `…/news/index-1798308000-3600.m3u8?token=x`.
fn flussonic(channel: &str, when: When) -> Option<String> {
    let mut url = Url::parse(channel).ok()?;
    let path = url.path().to_owned();
    let (dir, last) = path.rsplit_once('/')?;
    let stem = match last.rsplit_once('.') {
        Some((stem, "m3u8")) => stem,
        // The same stream, sent whole.
        _ => "index",
    };
    let long = when.stop - when.start;
    url.set_path(&format!("{dir}/{stem}-{}-{long}.m3u8", when.start));
    Some(url.to_string())
}

/// `…/live/ann/secret/22.ts` is `…/timeshift/ann/secret/90/2026-12-26:18-00/22.ts`.
fn xtream(channel: &str, when: When) -> Option<String> {
    let mut url = Url::parse(channel).ok()?;
    let parts: Vec<String> = url.path_segments()?.map(str::to_owned).collect();
    let parts = match parts.first().map(String::as_str) {
        Some("live") => &parts[1..],
        _ => &parts[..],
    };
    let [user, password, id] = parts else {
        return None;
    };
    let id = id.split('.').next()?;
    let template = format!(
        "/timeshift/{user}/{password}/{{duration:60}}/{{Y}}-{{m}}-{{d}}:{{H}}-{{M}}/{id}.ts"
    );
    url.set_path(&filled(&template, when));
    Some(url.to_string())
}

/// The template with its places filled: `{utc}`, `${start}`, `{duration:60}`, `{Y}`, `{utc:Ymd}` and the rest.
fn filled(template: &str, when: When) -> String {
    let mut out = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|i| open + i) else {
            break;
        };
        let place = &rest[open + 1..close];
        match value(place, when) {
            Some(value) => {
                out.push_str(rest[..open].strip_suffix('$').unwrap_or(&rest[..open]));
                out.push_str(&value);
            }
            None => out.push_str(&rest[..=close]),
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

fn value(place: &str, when: When) -> Option<String> {
    let (name, how) = place.split_once(':').unwrap_or((place, ""));
    let moment = |at: i64| match how {
        "" => Some(at.to_string()),
        how => dated(at, how),
    };
    let length = |seconds: i64| match how {
        "" => Some(seconds.to_string()),
        how => {
            let unit = how.parse::<i64>().ok().filter(|n| *n > 0)?;
            Some((seconds + unit - 1).div_euclid(unit).to_string())
        }
    };
    match name {
        "utc" | "start" => moment(when.start),
        "utcend" | "end" => moment(when.stop),
        "lutc" | "now" | "timestamp" => moment(when.now),
        "duration" => length(when.stop - when.start),
        "offset" => length(when.now - when.start),
        "Y" | "m" | "d" | "H" | "M" | "S" => dated(when.start, name),
        _ => None,
    }
}

/// `YmdHMS`, each letter its part of the date, anything else itself.
fn dated(at: i64, how: &str) -> Option<String> {
    let at = time::OffsetDateTime::from_unix_timestamp(at).ok()?;
    let mut out = String::new();
    for c in how.chars() {
        match c {
            'Y' => out.push_str(&at.year().to_string()),
            'm' => out.push_str(&format!("{:02}", u8::from(at.month()))),
            'd' => out.push_str(&format!("{:02}", at.day())),
            'H' => out.push_str(&format!("{:02}", at.hour())),
            'M' => out.push_str(&format!("{:02}", at.minute())),
            'S' => out.push_str(&format!("{:02}", at.second())),
            c => out.push(c),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 26 December 2026, 18:00 to 19:30, asked for at 20:00.
    const WHEN: When = When {
        start: 1_798_308_000,
        stop: 1_798_313_400,
        now: 1_798_315_200,
    };

    fn of(channel: &str, kind: &str, source: Option<&str>) -> Option<String> {
        let catchup = Catchup {
            kind: kind.into(),
            days: 7,
            source: source.map(str::to_owned),
        };
        address(channel, &catchup, WHEN)
    }

    #[test]
    fn every_way_of_asking() {
        let hls = "https://tv.example/news/index.m3u8?token=x";
        assert_eq!(
            of(
                hls,
                "default",
                Some("https://old.example/n?from=${start}&for={duration:60}&at={utc:Y-m-d}")
            )
            .unwrap(),
            "https://old.example/n?from=1798308000&for=90&at=2026-12-26"
        );
        assert_eq!(
            of(hls, "append", Some("&utc={utc}&back={offset}")).unwrap(),
            "https://tv.example/news/index.m3u8?token=x&utc=1798308000&back=7200"
        );
        assert_eq!(
            of(hls, "shift", None).unwrap(),
            "https://tv.example/news/index.m3u8?token=x&utc=1798308000&lutc=1798315200"
        );
        assert_eq!(
            of(hls, "flussonic", None).unwrap(),
            "https://tv.example/news/index-1798308000-5400.m3u8?token=x"
        );
        assert_eq!(
            of("http://tv.example:8080/live/ann/s/22.ts", "xc", None).unwrap(),
            "http://tv.example:8080/timeshift/ann/s/90/2026-12-26:18-00/22.ts"
        );
        assert_eq!(
            of("http://tv.example/ann/s/22", "xc", None).unwrap(),
            "http://tv.example/timeshift/ann/s/90/2026-12-26:18-00/22.ts"
        );
    }

    #[test]
    fn what_cannot_be_asked_for_is_not() {
        let hls = "https://tv.example/news/index.m3u8";
        assert_eq!(of(hls, "default", None), None);
        assert_eq!(of(hls, "by post", None), None);
        assert_eq!(of(hls, "xc", None), None);
        // A list may not send the player to a file here by this way either.
        assert_eq!(of(hls, "default", Some("file:///C:/x")), None);
        assert_eq!(filled("{what} {utc", WHEN), "{what} {utc");
    }

    #[test]
    fn kept_for_so_many_days() {
        let catchup = Catchup {
            kind: "shift".into(),
            days: 2,
            source: None,
        };
        let day = 86_400;
        assert!(kept(&catchup, 9 * day, 10 * day));
        assert!(!kept(&catchup, 7 * day, 10 * day));
        assert!(!kept(&catchup, 11 * day, 10 * day), "not on yet");
    }
}
