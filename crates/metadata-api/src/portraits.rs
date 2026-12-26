//! What a film's cast look like, with no key (Phase 23, ADR-0064): each person's portrait on Wikimedia Commons, by
//! their IMDb id.
//!
//! The catalogue's `people.id` is IMDb's own number for a person, so Wikidata is asked by id (P345) and never by name:
//! two actors share a name often enough that a search would return the wrong face, which here means a confident wrong
//! name on screen. Its answer is the file named as their portrait (P18), which Commons serves at the width asked.

use crate::transport::Request;
use crate::wikipedia::{encode, WikiError, Wikipedia, USER_AGENT, WDQS_ENDPOINT, WDQS_HOST};

/// The most people one [`Wikipedia::portraits_for`] asks about. A cast is a few dozen.
pub const PORTRAITS_PER_REQUEST: usize = 100;

/// The width a portrait is asked for: one Commons already keeps, so nothing is drawn for this app, and several times
/// what the recogniser looks at.
pub const PORTRAIT_WIDTH: u32 = 500;

/// One portrait of one person. Someone with two has two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Portrait {
    /// The catalogue's person, which is IMDb's number.
    pub person: i64,
    /// The file's name on Commons.
    pub file: String,
    /// Where it is, best first: at [`PORTRAIT_WIDTH`], then as it was uploaded (one narrower than that has no copy at it).
    pub urls: Vec<String>,
}

/// IMDb's id for a person: at least seven digits, longer since they ran out.
fn imdb_id(person: i64) -> Option<String> {
    (person > 0).then(|| format!("nm{person:07}"))
}

fn query(people: &[i64]) -> Option<String> {
    let values: Vec<String> = people
        .iter()
        .filter_map(|p| imdb_id(*p))
        .map(|id| format!("\"{id}\""))
        .collect();
    if values.is_empty() {
        return None;
    }
    // Every portrait that is not marked wrong, not only the preferred one: an actor young and old is two faces.
    Some(format!(
        "SELECT ?imdb ?image WHERE {{ \
           VALUES ?imdb {{ {} }} \
           ?item wdt:P345 ?imdb ; p:P18 ?said . \
           ?said ps:P18 ?image ; wikibase:rank ?rank . \
           FILTER(?rank != wikibase:DeprecatedRank) \
         }}",
        values.join(" ")
    ))
}

/// A photograph, by its ending: P18 now and then names a video, a document or a scan no browser shows.
fn is_picture(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    [".jpg", ".jpeg", ".png"]
        .iter()
        .any(|end| lower.ends_with(end))
}

/// Where a Commons file is, on the servers that hold its pictures: at `width`, then as it was uploaded.
///
/// Commons files each picture under the first two digits of its name's MD5, so the address needs no question asked:
/// `Special:FilePath` answers with a redirect to the same place, which is one more request for every picture.
pub fn commons_urls(file: &str, width: u32) -> Vec<String> {
    use md5::{Digest, Md5};
    let name = file.replace(' ', "_");
    let digest = Md5::digest(name.as_bytes());
    let folder = format!("{:02x}", digest[0]);
    let at = format!("{}/{folder}/{}", &folder[..1], encode(&name));
    let base = "https://upload.wikimedia.org/wikipedia/commons";
    vec![
        format!("{base}/thumb/{at}/{width}px-{}", encode(&name)),
        format!("{base}/{at}"),
    ]
}

fn parse(body: &str) -> Result<Vec<Portrait>, WikiError> {
    let shape = |detail: String| WikiError::Shape {
        host: WDQS_HOST.into(),
        detail,
    };
    let value: serde_json::Value = serde_json::from_str(body).map_err(|e| shape(e.to_string()))?;
    let rows = value["results"]["bindings"]
        .as_array()
        .ok_or_else(|| shape("results.bindings is not an array".into()))?;
    let mut out: Vec<Portrait> = Vec::new();
    for row in rows {
        let person = row["imdb"]["value"]
            .as_str()
            .and_then(|id| id.strip_prefix("nm"))
            .and_then(|n| n.parse::<i64>().ok());
        let name = row["image"]["value"]
            .as_str()
            .and_then(|url| url.rsplit_once("/Special:FilePath/"))
            .map(|(_, name)| crate::wikipedia::percent_decode(name));
        let (Some(person), Some(file)) = (person, name) else {
            continue;
        };
        if !is_picture(&file) || out.iter().any(|p| p.person == person && p.file == file) {
            continue;
        }
        let urls = commons_urls(&file, PORTRAIT_WIDTH);
        out.push(Portrait { person, file, urls });
    }
    Ok(out)
}

impl Wikipedia<'_> {
    /// The portraits Commons has of these people (at most [`PORTRAITS_PER_REQUEST`]), by their IMDb numbers. Someone
    /// Wikidata does not know, or has no portrait of, is simply absent.
    pub async fn portraits_for(&self, people: &[i64]) -> Result<Vec<Portrait>, WikiError> {
        let Some(query) = query(&people[..people.len().min(PORTRAITS_PER_REQUEST)]) else {
            return Ok(Vec::new());
        };
        let request = Request::get(format!("{WDQS_ENDPOINT}?query={}", encode(&query)))
            .header("accept", "application/sparql-results+json")
            .header("user-agent", USER_AGENT);
        let response = self.execute(WDQS_HOST, request).await?;
        parse(&response.body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_asked_for_by_their_imdb_ids() {
        let q = query(&[30, 12_345_678]).expect("two people");
        assert!(
            q.contains(r#"VALUES ?imdb { "nm0000030" "nm12345678" }"#),
            "{q}"
        );
        assert_eq!(query(&[]), None);
        assert_eq!(
            query(&[-4]),
            None,
            "a person the catalogue made up is not on Wikidata"
        );
    }

    #[test]
    fn a_person_can_have_two_portraits_and_a_video_is_not_one() {
        let body = r#"{"results":{"bindings":[
            {"imdb":{"value":"nm0000030"},"image":{"value":"http://commons.wikimedia.org/wiki/Special:FilePath/A%20B%20%281953%29.jpg"}},
            {"imdb":{"value":"nm0000030"},"image":{"value":"http://commons.wikimedia.org/wiki/Special:FilePath/A%20B%20%281953%29.jpg"}},
            {"imdb":{"value":"nm0000030"},"image":{"value":"http://commons.wikimedia.org/wiki/Special:FilePath/Older.JPG"}},
            {"imdb":{"value":"nm0000030"},"image":{"value":"http://commons.wikimedia.org/wiki/Special:FilePath/Speaking.webm"}},
            {"imdb":{"value":"Q42"},"image":{"value":"http://commons.wikimedia.org/wiki/Special:FilePath/x.jpg"}},
            {"image":{"value":"http://commons.wikimedia.org/wiki/Special:FilePath/x.jpg"}}
        ]}}"#;
        let found = parse(body).expect("parse");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].file, "A B (1953).jpg");
        // The address Commons' own page gives for a file of this name.
        assert_eq!(
            commons_urls("Example.jpg", 500),
            [
                "https://upload.wikimedia.org/wikipedia/commons/thumb/a/a9/Example.jpg/500px-Example.jpg",
                "https://upload.wikimedia.org/wikipedia/commons/a/a9/Example.jpg"
            ]
        );
        assert!(
            found[0].urls[0].ends_with("/500px-A_B_%281953%29.jpg"),
            "{:?}",
            found[0].urls
        );
        assert!(found.iter().all(|p| p.person == 30));
        assert!(parse(r#"{"results":{}}"#).is_err());
    }
}
