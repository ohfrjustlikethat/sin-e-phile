//! Signing in to a service that speaks the Xtream Codes API: an address, a name and a password, and it says what it has.
//!
//! The API is what one long-gone server program answered, and every service since has answered a little differently:
//! numbers as text, text as numbers, `null`, `false` for an empty list. So everything is read as whatever it is.

use serde_json::Value;
use url::Url;

use crate::m3u::{Catchup, Entry};
use crate::names;

/// Who the person is to their service.
#[derive(Clone, PartialEq, Eq)]
pub struct Account {
    pub server: Url,
    pub user: String,
    pub password: String,
}

/// Never the password, wherever it is printed.
impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Account({})", self.server.host_str().unwrap_or("?"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("the service did not know that name and password")]
    SignIn,
    #[error("the subscription is not active: the service says \"{0}\"")]
    NotActive(String),
    #[error("that address does not answer like a television service")]
    NotAService,
    #[error("that is not a web address")]
    Address,
}

/// What the service says of the account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Standing {
    /// When the subscription ends, in seconds since 1970.
    pub ends: Option<i64>,
    /// How many streams it lets one account have at a time.
    pub at_once: Option<u32>,
}

impl Account {
    /// From what a person types: "tv.example:8080" will do, and so will the whole address of a playlist the service
    /// gave them (`…/get.php?username=…&password=…`), which has the name and the password in it.
    pub fn new(server: &str, user: &str, password: &str) -> Result<Self, Refused> {
        let server = server.trim();
        let whole = if server.contains("://") {
            server.to_owned()
        } else {
            format!("http://{server}")
        };
        let mut server = Url::parse(&whole).map_err(|_| Refused::Address)?;
        if !matches!(server.scheme(), "http" | "https") || server.host_str().is_none() {
            return Err(Refused::Address);
        }
        let given = |key: &str| {
            let mut pairs = server.query_pairs();
            pairs.find(|(k, _)| k == key).map(|(_, v)| v.into_owned())
        };
        let or = |typed: &str, key: &str| match typed.trim() {
            "" => given(key).unwrap_or_default(),
            typed => typed.to_owned(),
        };
        let (user, password) = (or(user, "username"), or(password, "password"));
        if user.is_empty() || password.is_empty() {
            return Err(Refused::SignIn);
        }
        server.set_query(None);
        server.set_fragment(None);
        server.set_path("/");
        Ok(Self {
            server,
            user,
            password,
        })
    }

    fn at(&self, path: &str, action: Option<&str>) -> String {
        let mut url = self.server.clone();
        url.set_path(path);
        {
            let mut query = url.query_pairs_mut();
            query.append_pair("username", &self.user);
            query.append_pair("password", &self.password);
            if let Some(action) = action {
                query.append_pair("action", action);
            }
        }
        url.to_string()
    }

    pub fn standing_address(&self) -> String {
        self.at("/player_api.php", None)
    }

    pub fn groups_address(&self) -> String {
        self.at("/player_api.php", Some("get_live_categories"))
    }

    pub fn channels_address(&self) -> String {
        self.at("/player_api.php", Some("get_live_streams"))
    }

    pub fn guide_address(&self) -> String {
        self.at("/xmltv.php", None)
    }

    /// Where a channel plays from. The transport stream starts sooner than the same channel cut into HLS pieces.
    pub fn stream_address(&self, id: &str) -> String {
        self.under(&["live", &self.user, &self.password, &format!("{id}.ts")])
    }

    /// Where what it showed from `start` for `minutes` plays from. `start` is by the service's own clock.
    pub fn archive_address(&self, id: &str, start: &str, minutes: i64) -> String {
        let minutes = minutes.to_string();
        let file = format!("{id}.ts");
        self.under(&[
            "timeshift",
            &self.user,
            &self.password,
            &minutes,
            start,
            &file,
        ])
    }

    fn under(&self, parts: &[&str]) -> String {
        let mut url = self.server.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.clear().extend(parts);
        }
        url.to_string()
    }
}

fn text(v: &Value) -> Option<String> {
    let text = match v {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    Some(text).filter(|t| !t.is_empty() && t != "null")
}

fn number(v: &Value) -> Option<i64> {
    text(v)?.parse().ok()
}

/// What the service answers to a name and a password.
pub fn standing(answer: &str) -> Result<Standing, Refused> {
    let answer: Value = serde_json::from_str(answer).map_err(|_| Refused::NotAService)?;
    let user = answer.get("user_info").ok_or(Refused::NotAService)?;
    if number(&user["auth"]) != Some(1) {
        return Err(Refused::SignIn);
    }
    match text(&user["status"]) {
        Some(status) if !status.eq_ignore_ascii_case("active") => Err(Refused::NotActive(status)),
        _ => Ok(Standing {
            ends: number(&user["exp_date"]).filter(|t| *t > 0),
            at_once: number(&user["max_connections"])
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n > 0),
        }),
    }
}

/// The channels, with the names of their groups. A channel's `address` is only its id: the address it plays from has
/// the password in it, so it is made when it is played and kept nowhere.
pub fn channels(groups: &str, streams: &str) -> Result<Vec<Entry>, Refused> {
    let list = |answer: &str| match serde_json::from_str(answer) {
        Ok(Value::Array(list)) => Ok(list),
        // An account with none is answered with `false`, or an empty object.
        Ok(Value::Bool(_) | Value::Null | Value::Object(_)) => Ok(Vec::new()),
        _ => Err(Refused::NotAService),
    };
    let groups: std::collections::HashMap<String, String> = list(groups)?
        .iter()
        .filter_map(|g| Some((text(&g["category_id"])?, text(&g["category_name"])?)))
        .collect();
    let streams = list(streams)?;
    let channels = streams.iter().filter_map(|s| {
        let name = text(&s["name"])?;
        let id = text(&s["stream_id"])?;
        if names::is_heading(&name) {
            return None;
        }
        let group = text(&s["category_id"]).and_then(|id| groups.get(&id).cloned());
        let guide_id = text(&s["epg_channel_id"]);
        let kept = number(&s["tv_archive"]) == Some(1);
        let days = number(&s["tv_archive_duration"]).unwrap_or(0);
        Some(Entry {
            country: names::country_of(&name, &group, &guide_id),
            name,
            number: number(&s["num"]).and_then(|n| u32::try_from(n).ok()),
            group,
            logo: text(&s["stream_icon"]).filter(|l| l.starts_with("http")),
            guide_id,
            address: id,
            catchup: (kept && days > 0).then(|| Catchup {
                kind: "xc".into(),
                days: days.min(30) as u32,
                source: None,
            }),
            ..Entry::default()
        })
    });
    Ok(channels.take(crate::m3u::MOST).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> Account {
        Account::new("tv.example:8080", "ann", "p@ss/1").unwrap()
    }

    #[test]
    fn an_address_however_it_is_typed() {
        assert_eq!(account().server.as_str(), "http://tv.example:8080/");
        let whole = "https://tv.example/get.php?username=ann&password=p%401&type=m3u_plus";
        let account = Account::new(whole, "", " ").unwrap();
        assert_eq!(
            (account.user.as_str(), account.password.as_str()),
            ("ann", "p@1")
        );
        assert_eq!(account.server.as_str(), "https://tv.example/");
        assert_eq!(Account::new("tv.example", "ann", ""), Err(Refused::SignIn));
        assert_eq!(
            Account::new("ftp://tv.example", "a", "b"),
            Err(Refused::Address)
        );
        assert_eq!(Account::new("", "a", "b"), Err(Refused::Address));
    }

    #[test]
    fn addresses_hold_whatever_is_in_a_password() {
        assert_eq!(
            account().stream_address("7"),
            "http://tv.example:8080/live/ann/p@ss%2F1/7.ts"
        );
        assert_eq!(
            account().channels_address(),
            "http://tv.example:8080/player_api.php?username=ann&password=p%40ss%2F1&action=get_live_streams"
        );
        assert_eq!(
            account().archive_address("7", "2026-12-26:20-00", 90),
            "http://tv.example:8080/timeshift/ann/p@ss%2F1/90/2026-12-26:20-00/7.ts"
        );
    }

    #[test]
    fn a_password_is_not_printed() {
        assert!(!format!("{:?}", account()).contains("p@ss"));
    }

    #[test]
    fn what_the_service_says_of_an_account() {
        let good = r#"{"user_info":{"auth":1,"status":"Active","exp_date":"1798761600","max_connections":"1"}}"#;
        assert_eq!(
            standing(good),
            Ok(Standing {
                ends: Some(1_798_761_600),
                at_once: Some(1)
            })
        );
        let numbers = r#"{"user_info":{"auth":"1","exp_date":null,"max_connections":0}}"#;
        assert_eq!(standing(numbers), Ok(Standing::default()));
        assert_eq!(
            standing(r#"{"user_info":{"auth":0}}"#),
            Err(Refused::SignIn)
        );
        assert_eq!(
            standing(r#"{"user_info":{"auth":1,"status":"Expired"}}"#),
            Err(Refused::NotActive("Expired".into()))
        );
        assert_eq!(standing("<html>"), Err(Refused::NotAService));
        assert_eq!(standing("[]"), Err(Refused::NotAService));
    }

    #[test]
    fn its_channels_whatever_the_numbers_are_written_as() {
        let groups = r#"[{"category_id":"3","category_name":"UK | News"},{"category_id":4,"category_name":"Sport"}]"#;
        let streams = r##"[
            {"num":1,"name":"--- NEWS ---","stream_id":1,"category_id":"3"},
            {"num":"2","name":"News HD","stream_id":"22","stream_icon":"https://img.example/n.png",
             "epg_channel_id":"news.uk","category_id":3,"tv_archive":1,"tv_archive_duration":"7"},
            {"num":3,"name":"Ball","stream_id":23,"stream_icon":"","epg_channel_id":null,"category_id":"4","tv_archive":0},
            {"num":4,"name":"Kept for no days","stream_id":25,"epg_channel_id":"null","tv_archive":1,"tv_archive_duration":0},
            {"num":5,"name":"Seven days of nothing","stream_id":26,"epg_channel_id":" ","tv_archive":0,"tv_archive_duration":7},
            {"name":null,"stream_id":24}]"##;
        let found = channels(groups, streams).unwrap();
        assert_eq!(found.len(), 4);
        assert!(found[2..]
            .iter()
            .all(|c| c.catchup.is_none() && c.guide_id.is_none()));
        assert_eq!(found[0].address, "22");
        assert_eq!(found[0].group.as_deref(), Some("UK | News"));
        assert_eq!(found[0].country.as_deref(), Some("GB"));
        assert_eq!(found[0].catchup.as_ref().map(|c| c.days), Some(7));
        assert_eq!(
            (found[1].logo.clone(), found[1].guide_id.clone()),
            (None, None)
        );
        assert_eq!(found[1].group.as_deref(), Some("Sport"));
        assert_eq!(channels("false", "false"), Ok(vec![]));
        assert_eq!(channels("[]", "<html>"), Err(Refused::NotAService));
    }
}
