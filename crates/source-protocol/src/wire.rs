//! What an addon's two endpoints receive and return — the protocol's wire format.
//!
//! - `POST <endpoints.find>` with a [`MediaQuery`] as the JSON body answers
//!   `{"candidates": [SourceCandidate, …]}`.
//! - `POST <endpoints.resolve>` with `{"key": "<a key it returned>"}` answers
//!   `{"stream": PlayableStream}`.
//!
//! An addon is a remote service the user chose to trust with a QUERY, not with the
//! app. So its answers are parsed as hostile, exactly as its manifest is: bounded in
//! size, every string bounded in length, display text free of control and bidi
//! characters, and links checked. A single bad candidate is dropped, not allowed to
//! cost the good ones; a stream that would make the app open a LOCAL FILE is refused
//! outright, because a remote service has no business naming a path on this machine.

use serde::{Deserialize, Serialize};

use crate::manifest::{bounded_json, check_text, check_url, malformed, ManifestError};
use crate::types::{MediaKind, PartNumbers, PlayableStream, SourceCandidate};

pub const MAX_FIND_RESPONSE_BYTES: usize = 1024 * 1024;
pub const MAX_RESOLVE_RESPONSE_BYTES: usize = 16 * 1024;
pub const MAX_CANDIDATES: usize = 200;
/// A long manga has more than a thousand chapters, each in several languages, and all are asked for at once.
pub const MAX_PARTS: usize = 5_000;
pub const MAX_PARTS_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
/// A volume read page by page, each an address.
pub const MAX_PAGES: usize = 1_000;
pub const MAX_PAGES_RESPONSE_BYTES: usize = 1024 * 1024;
/// Nothing is numbered higher, and nothing below nought.
pub const MAX_PART_NUMBER: f64 = 99_999.0;
pub const MAX_KEY_CHARS: usize = 2048;
pub const MAX_TITLE_CHARS: usize = 300;
pub const MAX_LANGUAGES: usize = 16;
pub const MAX_TRACKERS: usize = 32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FindResponse {
    pub candidates: Vec<SourceCandidate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveRequest {
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveResponse {
    pub stream: PlayableStream,
}

/// Parse a find response. Returns the candidates that passed, and how many did not —
/// the count is for the health line ("3 results ignored as malformed"), not an error.
pub fn parse_find(
    bytes: &[u8],
    kind: MediaKind,
) -> Result<(Vec<SourceCandidate>, usize), ManifestError> {
    let text = bounded_json(bytes, max_find_bytes(kind))?;
    let r: FindResponse = serde_json::from_str(text).map_err(malformed)?;
    let total = r.candidates.len();
    let kept: Vec<SourceCandidate> = r
        .candidates
        .into_iter()
        .take(max_candidates(kind))
        .filter_map(clean)
        .collect();
    let dropped = total - kept.len();
    Ok((kept, dropped))
}

/// How many answers one addon may give to one question.
pub fn max_candidates(kind: MediaKind) -> usize {
    match kind {
        MediaKind::Chapter => MAX_PARTS,
        _ => MAX_CANDIDATES,
    }
}

/// And how long they may be together.
pub fn max_find_bytes(kind: MediaKind) -> usize {
    match kind {
        MediaKind::Chapter => MAX_PARTS_RESPONSE_BYTES,
        _ => MAX_FIND_RESPONSE_BYTES,
    }
}

pub fn parse_resolve(bytes: &[u8]) -> Result<PlayableStream, ManifestError> {
    let text = bounded_json(bytes, MAX_PAGES_RESPONSE_BYTES)?;
    let r: ResolveResponse = serde_json::from_str(text).map_err(malformed)?;
    // Only a list of pages has any reason to be long.
    if !matches!(r.stream, PlayableStream::Pages { .. }) {
        bounded_json(bytes, MAX_RESOLVE_RESPONSE_BYTES)?;
    }
    check_stream(&r.stream)?;
    Ok(r.stream)
}

fn refuse(problem: &str) -> ManifestError {
    ManifestError::Field {
        field: "stream",
        problem: problem.into(),
    }
}

/// An address on the web, with nobody's password in it.
fn check_web(url: &str) -> Result<(), ManifestError> {
    let parsed = url::Url::parse(url).map_err(|_| refuse("is not a valid web address"))?;
    if !matches!(parsed.scheme(), "https" | "http") || parsed.host().is_none() {
        return Err(refuse("must be an http or https address"));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(refuse("contains a user name or password"));
    }
    Ok(())
}

/// A remote stream may be HTTP(S), pages there, or a torrent; never a file on this machine.
pub fn check_stream(stream: &PlayableStream) -> Result<(), ManifestError> {
    match stream {
        PlayableStream::Http { url, .. } => check_web(url),
        PlayableStream::Pages { urls } => {
            if urls.is_empty() || urls.len() > MAX_PAGES {
                return Err(refuse("must have between one page and a thousand"));
            }
            urls.iter().try_for_each(|url| check_web(url))
        }
        PlayableStream::Torrent {
            info_hash,
            trackers,
            ..
        } => {
            if info_hash.len() != 40 || !info_hash.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(refuse("names a torrent with a malformed info hash"));
            }
            if trackers.len() > MAX_TRACKERS {
                return Err(refuse("lists too many trackers"));
            }
            for t in trackers {
                let ok = t.len() <= 512
                    && url::Url::parse(t).is_ok_and(|u| {
                        matches!(u.scheme(), "http" | "https" | "udp") && u.host().is_some()
                    });
                if !ok {
                    return Err(refuse(
                        "lists a tracker that is not an http, https or udp address",
                    ));
                }
            }
            Ok(())
        }
        PlayableStream::File { .. } => Err(refuse(
            "names a file on this computer, which an addon may not do",
        )),
    }
}

/// Keep a candidate only if every field is within bounds; repair what can be repaired
/// harmlessly (an unsafe page link is dropped, not the whole candidate).
fn clean(mut c: SourceCandidate) -> Option<SourceCandidate> {
    if c.key.is_empty() || c.key.chars().count() > MAX_KEY_CHARS {
        return None;
    }
    // Many a chapter has a number and no name.
    let numbered = c.part != PartNumbers::default();
    check_text("title", &c.title, usize::from(!numbered), MAX_TITLE_CHARS).ok()?;
    if c.languages.len() > MAX_LANGUAGES || c.subtitles.len() > MAX_LANGUAGES {
        return None;
    }
    if !c
        .languages
        .iter()
        .chain(&c.subtitles)
        .all(|l| is_language_tag(l))
    {
        return None;
    }
    let numbers = [c.part.volume, c.part.chapter];
    if numbers
        .iter()
        .flatten()
        .any(|n| !(0.0..=MAX_PART_NUMBER).contains(n))
    {
        return None;
    }
    if let Some(locator) = &c.locator {
        if locator.chars().count() > MAX_KEY_CHARS {
            return None;
        }
    }
    // The resolver stamps these; nothing an addon says about them survives.
    c.provenance.backend.clear();
    c.provenance.also_from.clear();
    if let Some(page) = &c.provenance.page {
        if check_url(page).is_err() {
            c.provenance.page = None;
        }
    }
    if let Some(licence) = &c.provenance.licence {
        if check_text("licence", licence, 1, 100).is_err() {
            c.provenance.licence = None;
        }
    }
    Some(c)
}

/// BCP 47 in shape — letters, digits and hyphens, 2–35 characters. Not validated
/// against the registry: shape is what keeps it safe to display and compare.
fn is_language_tag(tag: &str) -> bool {
    (2..=35).contains(&tag.len())
        && tag.starts_with(|c: char| c.is_ascii_alphabetic())
        && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(json: &str) -> (Vec<SourceCandidate>, usize) {
        parse_find(json.as_bytes(), MediaKind::Film).unwrap()
    }

    #[test]
    fn a_works_parts_come_numbered_and_all_at_once() {
        let parts = |json: &str| parse_find(json.as_bytes(), MediaKind::Chapter).unwrap();
        let (kept, dropped) = parts(
            r#"{"candidates":[
                {"key":"a","title":"The Ferry","transport":"http","volume":2,"chapter":10.5,"languages":["en"]},
                {"key":"b","transport":"http","volume":1},
                {"key":"n","title":"","transport":"http"},
                {"key":"c","title":"Below nought","transport":"http","chapter":-1},
                {"key":"d","title":"Beyond counting","transport":"http","chapter":1e12}
            ]}"#,
        );
        let of = |volume, chapter| PartNumbers { volume, chapter };
        let numbers: Vec<PartNumbers> = kept.iter().map(|c| c.part).collect();
        assert_eq!(
            (numbers, dropped),
            (vec![of(Some(2.0), Some(10.5)), of(Some(1.0), None)], 3)
        );
        // Of a film no more than two hundred are looked at; of a manga, every chapter.
        let one = r#"{"key":"k","title":"T","transport":"http","chapter":1}"#;
        let body = format!(r#"{{"candidates":[{}]}}"#, vec![one; 1_200].join(","));
        assert_eq!(parts(&body).0.len(), 1_200);
        assert_eq!(find(&body).0.len(), MAX_CANDIDATES);
        // And what is sent back says nothing of numbers for a film.
        assert!(!serde_json::to_string(
            &find(r#"{"candidates":[{"key":"k","title":"T","transport":"http"}]}"#).0
        )
        .unwrap()
        .contains("chapter"));
    }

    #[test]
    fn a_chapter_may_be_its_pages_and_each_is_an_address_on_the_web() {
        let pages = |urls: &[&str]| {
            let stream = PlayableStream::Pages {
                urls: urls.iter().map(|u| (*u).to_owned()).collect(),
            };
            parse_resolve(
                serde_json::json!({ "stream": stream })
                    .to_string()
                    .as_bytes(),
            )
        };
        assert!(pages(&["https://cdn.example/1.jpg", "https://cdn.example/2.jpg"]).is_ok());
        for bad in ["file:///C:/x.jpg", "https://a:b@cdn.example/1.jpg", "1.jpg"] {
            assert!(pages(&["https://cdn.example/1.jpg", bad]).is_err(), "{bad}");
        }
        assert!(pages(&[]).is_err());
        assert!(pages(&vec!["https://cdn.example/1.jpg"; MAX_PAGES + 1]).is_err());
        // A long answer is for a long list of pages, and for nothing else.
        let long = "x".repeat(MAX_RESOLVE_RESPONSE_BYTES);
        assert!(pages(&[&format!("https://cdn.example/{long}.jpg")]).is_ok());
        let film =
            format!(r#"{{"stream":{{"kind":"http","url":"https://cdn.example/{long}.mp4"}}}}"#);
        assert!(parse_resolve(film.as_bytes()).is_err());
    }

    #[test]
    fn one_bad_candidate_is_dropped_and_the_good_ones_kept() {
        let (kept, dropped) = find(
            r#"{"candidates":[
                {"key":"a","title":"Good","transport":"http","languages":["en","pt-BR"]},
                {"key":"b","title":"Bad \u202e name","transport":"http"},
                {"key":"","title":"No key","transport":"http"},
                {"key":"c","title":"Bad lang","transport":"http","languages":["<script>"]}
            ]}"#,
        );
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].key, "a");
        assert_eq!(dropped, 3);
    }

    #[test]
    fn an_addon_cannot_claim_provenance_or_link_somewhere_unsafe() {
        let (kept, _) = find(
            r#"{"candidates":[{"key":"a","title":"T","transport":"http",
                "provenance":{"backend":"internet-archive","also_from":["local"],
                              "page":"javascript:alert(1)","licence":"public domain"}}]}"#,
        );
        let p = &kept[0].provenance;
        assert!(p.backend.is_empty() && p.also_from.is_empty());
        assert_eq!(p.page, None);
        assert_eq!(p.licence.as_deref(), Some("public domain"));
    }

    #[test]
    fn a_remote_stream_may_never_name_a_local_file() {
        let err = parse_resolve(br#"{"stream":{"kind":"file","path":"C:\\Windows\\win.ini"}}"#)
            .unwrap_err();
        assert!(err.to_string().contains("file on this computer"), "{err}");
        assert!(parse_resolve(br#"{"stream":{"kind":"http","url":"file:///C:/x"}}"#).is_err());
        assert!(parse_resolve(br#"{"stream":{"kind":"torrent","info_hash":"zz"}}"#).is_err());
        // As long as one and not one, and one cut short.
        for hash in ["z".repeat(40), "a".repeat(39)] {
            let body = format!(r#"{{"stream":{{"kind":"torrent","info_hash":"{hash}"}}}}"#);
            assert!(parse_resolve(body.as_bytes()).is_err(), "{hash}");
        }
        // Nobody's name or password goes along with an address.
        for who in ["me", ":secret", "me:secret"] {
            let body = format!(
                r#"{{"stream":{{"kind":"http","url":"https://{who}@cdn.example/film.mp4"}}}}"#
            );
            assert!(parse_resolve(body.as_bytes()).is_err(), "{who}");
        }
        assert!(parse_resolve(
            br#"{"stream":{"kind":"http","url":"https://cdn.example/film.mp4"}}"#
        )
        .is_ok());
    }

    #[test]
    fn a_torrent_may_bring_trackers_but_only_tracker_shaped_ones() {
        let hash = "a".repeat(40);
        let ok = format!(
            r#"{{"stream":{{"kind":"torrent","info_hash":"{hash}","trackers":["udp://t.example:6969","https://t.example/tracker"]}}}}"#
        );
        assert!(parse_resolve(ok.as_bytes()).is_ok());
        for bad in ["file:///C:/x", "javascript:alert(1)", "udp:nohost"] {
            let body = format!(
                r#"{{"stream":{{"kind":"torrent","info_hash":"{hash}","trackers":["{bad}"]}}}}"#
            );
            assert!(
                parse_resolve(body.as_bytes()).is_err(),
                "{bad} was accepted"
            );
        }
    }

    #[test]
    fn more_than_the_cap_is_truncated_not_refused() {
        let one = r#"{"key":"k","title":"T","transport":"http"}"#;
        let body = format!(r#"{{"candidates":[{}]}}"#, vec![one; 300].join(","));
        let (kept, dropped) = find(&body);
        assert_eq!((kept.len(), dropped), (MAX_CANDIDATES, 100));
    }
}
