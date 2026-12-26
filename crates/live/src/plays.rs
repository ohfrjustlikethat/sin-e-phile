//! Where channels play from. A service writes the subscriber's name and password into every address, so the addresses
//! are kept apart from the channels, as one text the app wraps for this Windows account, and what is said of one in a
//! log is its host.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::m3u::{Catchup, Entry};

/// How one channel is asked for.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Play {
    #[serde(rename = "a")]
    pub address: String,
    #[serde(rename = "u", default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    #[serde(rename = "r", default, skip_serializing_if = "Option::is_none")]
    pub referrer: Option<String>,
    #[serde(rename = "c", default, skip_serializing_if = "Option::is_none")]
    pub catchup: Option<Catchup>,
}

/// Never the address, wherever it is printed.
impl std::fmt::Debug for Play {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Play({})", host(&self.address))
    }
}

/// Everything about a source that may give its sign-in away.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plays {
    /// The guides the list named for itself.
    #[serde(default)]
    pub guides: Vec<String>,
    /// By what each channel is known by (`known_by`).
    pub channels: HashMap<String, Play>,
}

impl Plays {
    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_text(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }
}

/// What each of a list's channels is recognised by from one reading to the next: a service's own id for it, or its name
/// as written, with its id in the guide. The second of two that are alike, a spare address for the same channel, is
/// "… 2".
pub fn known_by(channels: &[Entry], ids: Option<&[String]>) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    channels
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let name = match ids.and_then(|ids| ids.get(i)) {
                Some(id) => format!("#{id}"),
                None => format!("{}|{}", c.name, c.guide_id.as_deref().unwrap_or_default()),
            };
            let times = seen.entry(name.clone()).or_default();
            *times += 1;
            match *times {
                1 => name,
                n => format!("{name}|{n}"),
            }
        })
        .collect()
}

/// Whether an address may have somebody's name or password in it. Only a plain one may be kept as it is: no sign-in, no
/// query, and no long string of letters and digits in its path, which is how a service writes a person into one.
pub fn gives_away(address: &str) -> bool {
    let Ok(url) = Url::parse(address) else {
        return true;
    };
    let token = |part: &str| {
        let part = part.split('.').next().unwrap_or_default();
        let digits = part.bytes().filter(u8::is_ascii_digit).count();
        part.len() >= 8 && digits >= 3 && part.bytes().all(|b| b.is_ascii_alphanumeric())
    };
    !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url
            .path_segments()
            .is_some_and(|mut parts| parts.any(token))
}

/// An address as a log may say it.
pub fn host(address: &str) -> String {
    match Url::parse(address) {
        Ok(url) => url.host_str().unwrap_or("this PC").to_owned(),
        Err(_) => "somewhere".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, guide_id: Option<&str>, address: &str) -> Entry {
        Entry {
            name: name.into(),
            guide_id: guide_id.map(str::to_owned),
            address: address.into(),
            ..Entry::default()
        }
    }

    #[test]
    fn a_channel_is_known_by_its_name_and_a_services_by_its_id() {
        let list = [
            entry("UK: News HD", Some("news.uk"), "http://tv.example/1"),
            entry("UK: News HD", Some("news.uk"), "http://tv.example/2"),
            entry("UK: News HD", None, "http://tv.example/3"),
        ];
        assert_eq!(
            known_by(&list, None),
            [
                "UK: News HD|news.uk",
                "UK: News HD|news.uk|2",
                "UK: News HD|"
            ]
        );
        let service = [entry("News", None, "a"), entry("Renamed since", None, "b")];
        let ids = ["22".to_owned(), "23".to_owned()];
        assert_eq!(known_by(&service, Some(&ids)), ["#22", "#23"]);
    }

    #[test]
    fn addresses_come_back_as_they_were_and_are_never_printed() {
        let mut plays = Plays::default();
        let play = Play {
            address: "http://tv.example/live/ann/secret/22.ts".into(),
            user_agent: Some("A, B; \"C\"".into()),
            catchup: Some(Catchup {
                kind: "xc".into(),
                days: 3,
                source: None,
            }),
            ..Play::default()
        };
        plays.guides.push("http://tv.example/guide.xml".into());
        plays.channels.insert("#22".into(), play);
        assert_eq!(Plays::from_text(&plays.to_text()).as_ref(), Some(&plays));
        let printed = format!("{:?}", plays.channels["#22"]);
        assert_eq!(printed, "Play(tv.example)");
        assert_eq!(Plays::from_text("not it"), None);
    }

    #[test]
    fn only_a_plain_address_gives_nothing_away() {
        for plain in [
            "https://tv.example/news.m3u",
            "http://tv.example/lists/uk/channels.m3u8",
            "https://tv.example/2026/all.m3u",
        ] {
            assert!(!gives_away(plain), "{plain}");
        }
        for secret in [
            "http://ann:secret@tv.example/list.m3u",
            "http://tv.example/get.php?username=ann&password=secret",
            "http://tv.example/p/a8f3k2l9q0/list.m3u",
            "not an address",
        ] {
            assert!(gives_away(secret), "{secret}");
        }
    }
}
