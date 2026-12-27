//! MyAnimeList's XML export, which AniList also writes: one `<anime>` per title with
//! `series_animedb_id` (MAL's id: an exact match, 7,400 catalogue items carry one),
//! `series_title`, `series_type`, `my_score` (0 is unrated), `my_status` and
//! `my_finish_date` (0000-00-00 when unknown). "Completed" is a watch on the finish date;
//! "Plan to Watch" is the watchlist; watching, on hold and dropped carry only their score.
//!
//! Its manga are a file of their own, one `<manga>` per title with `manga_title`, `my_read_chapters` and
//! `my_read_volumes` (Phase 26): each is read here as far, whatever its status.

use quick_xml::events::Event;
use quick_xml::Reader;

use sinephile_works::elsewhere::Reached;

use crate::reading::Read;
use crate::{Entry, ImportError, Kind};

#[derive(Default)]
struct Listed {
    /// To be read, not watched.
    manga: bool,
    id: Option<i64>,
    title: String,
    score: Option<f64>,
    status: String,
    finished: Option<String>,
    /// Chapters and volumes read, and how many there are.
    chapter: i64,
    volume: i64,
    chapters: i64,
    volumes: i64,
}

fn entry(a: Listed) -> Option<Entry> {
    if a.title.is_empty() && a.id.is_none() {
        return None;
    }
    let status = a.status.to_ascii_lowercase();
    let rating = a.score.filter(|s| *s > 0.0);
    if a.manga {
        let all = status == "completed" || status == "2";
        let meant = status == "plan to read" || status == "6";
        let dropped = status == "dropped" || status == "4";
        let some = |n: i64| (n > 0).then_some(n);
        return Some(Entry {
            title: a.title,
            kind: Some(Kind::Reading),
            rating,
            watchlist: meant,
            read: (!meant).then(|| Read {
                to: Reached {
                    chapter: a.chapter,
                    volume: a.volume,
                    all,
                    reading: !dropped,
                },
                on: a.finished,
                chapters: some(a.chapters),
                volumes: some(a.volumes),
            }),
            ..Default::default()
        });
    }
    Some(Entry {
        title: a.title,
        mal: a.id,
        kind: Some(Kind::Anime),
        rating,
        watches: if status == "completed" || status == "2" {
            vec![a.finished]
        } else {
            Vec::new()
        },
        watchlist: status == "plan to watch" || status == "6",
        ..Default::default()
    })
}

pub fn read(xml: &str) -> Result<Vec<Entry>, ImportError> {
    let mut reader = Reader::from_str(xml);
    let mut out = Vec::new();
    let mut current: Option<Listed> = None;
    // A field's text arrives in pieces (text, CDATA, and each entity on its own), so it
    // is collected and read when the field closes.
    let mut text = String::new();
    loop {
        let event = reader
            .read_event()
            .map_err(|e| ImportError::Read("the XML".into(), e.to_string()))?;
        match event {
            Event::Start(e) => {
                text.clear();
                let name = e.name();
                if matches!(name.as_ref(), b"anime" | b"manga") {
                    current = Some(Listed {
                        manga: name.as_ref() == b"manga",
                        ..Listed::default()
                    });
                }
            }
            Event::Text(t) => text.push_str(&t.decode().unwrap_or_default()),
            Event::CData(c) => text.push_str(&String::from_utf8_lossy(&c.into_inner())),
            Event::GeneralRef(r) => {
                let name = String::from_utf8_lossy(r.as_ref()).into_owned();
                text.push_str(match name.as_str() {
                    "amp" => "&",
                    "lt" => "<",
                    "gt" => ">",
                    "quot" => "\"",
                    "apos" => "'",
                    _ => "",
                });
                if let Some(code) = name.strip_prefix('#') {
                    let n = match code.strip_prefix('x') {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => code.parse().ok(),
                    };
                    if let Some(c) = n.and_then(char::from_u32) {
                        text.push(c);
                    }
                }
            }
            Event::End(e) => {
                let name = e.name();
                if matches!(name.as_ref(), b"anime" | b"manga") {
                    if let Some(a) = current.take().and_then(entry) {
                        out.push(a);
                    }
                } else if let Some(a) = current.as_mut() {
                    let value = text.trim();
                    match name.as_ref() {
                        b"series_animedb_id" => a.id = value.parse().ok(),
                        b"series_title" | b"manga_title" => a.title = value.to_string(),
                        b"my_read_chapters" => a.chapter = value.parse().unwrap_or(0),
                        b"my_read_volumes" => a.volume = value.parse().unwrap_or(0),
                        b"manga_chapters" => a.chapters = value.parse().unwrap_or(0),
                        b"manga_volumes" => a.volumes = value.parse().unwrap_or(0),
                        b"my_score" => a.score = value.parse().ok(),
                        b"my_status" => a.status = value.to_string(),
                        b"my_finish_date" => {
                            a.finished = (value.len() == 10 && !value.starts_with("0000"))
                                .then(|| value.to_string())
                        }
                        _ => {}
                    }
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if out.is_empty() && !xml.contains("<myanimelist>") {
        return Err(ImportError::Unknown(
            "it lists no anime and no manga".into(),
        ));
    }
    Ok(out)
}

/// Text for XML: the five characters XML reserves, escaped.
fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// A profile's anime as MyAnimeList's XML (docs/specs/sync.md, section 5), which MyAnimeList and AniList both import:
/// each anime with a MAL id that was watched, rated or saved. Watched whole (or every episode the catalogue knows) is
/// *Completed*, some episodes *Watching*, on the Watchlist and not begun *Plan to Watch*; rated and nothing else is
/// *Completed* (MyAnimeList has no status for a score alone, and a score means it was seen). The score is the rating in
/// half stars, 1 to 10, which is already out of ten.
pub async fn export(
    db: &sinephile_persistence::Db,
    profile: i64,
) -> Result<String, sinephile_persistence::DbError> {
    use sinephile_persistence::model::IdSource;
    use sinephile_persistence::repositories::{
        ListRef, ListRepository, MediaRepository, ProfileRepository,
    };
    use std::collections::{BTreeMap, HashMap};

    let profiles = ProfileRepository::new(db);
    let media = MediaRepository::new(db);
    // (episodes watched, episodes known, watched whole), by title.
    let mut seen: BTreeMap<i64, (i64, i64, bool)> = profiles
        .anime_watched(profile)
        .await?
        .into_iter()
        .map(|(id, n, total, whole)| (id, (n, total, whole)))
        .collect();
    let rated: HashMap<i64, i64> = profiles
        .ratings_stored(profile)
        .await?
        .into_iter()
        .map(|(id, h, _)| (id, h))
        .collect();
    let saved: Vec<i64> = ListRepository::new(db)
        .entries(profile, ListRef::Watchlist)
        .await?
        .into_iter()
        .map(|e| e.media_item_id)
        .collect();
    let mut ids: Vec<i64> = seen.keys().copied().collect();
    ids.extend(rated.keys().copied());
    ids.extend(saved.iter().copied());
    ids.sort_unstable();
    ids.dedup();
    let mal = media.external_ids_of(IdSource::Mal, &ids).await?;
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<myanimelist>\n  <myinfo>\n    <user_export_type>1</user_export_type>\n  </myinfo>\n",
    );
    for id in ids {
        let Some(mal_id) = mal.get(&id) else { continue };
        let Some(item) = media.by_id(id).await? else {
            continue;
        };
        let (watched, total, whole) = seen.remove(&id).unwrap_or((0, 0, false));
        let score = rated.get(&id).copied().unwrap_or(0);
        let (status, episodes) = if whole || (total > 0 && watched >= total) {
            ("Completed", total.max(watched))
        } else if watched > 0 {
            ("Watching", watched)
        } else if saved.contains(&id) {
            ("Plan to Watch", 0)
        } else if score > 0 {
            ("Completed", total)
        } else {
            continue;
        };
        out.push_str(&format!(
            "  <anime>\n    <series_animedb_id>{}</series_animedb_id>\n    <series_title>{}</series_title>\n    <my_watched_episodes>{episodes}</my_watched_episodes>\n    <my_score>{score}</my_score>\n    <my_status>{status}</my_status>\n    <update_on_import>1</update_on_import>\n  </anime>\n",
            xml(mal_id),
            xml(&item.primary_title)
        ));
    }
    out.push_str("</myanimelist>\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<myanimelist>
  <myinfo><user_name>someone</user_name></myinfo>
  <anime>
    <series_animedb_id>19</series_animedb_id>
    <series_title><![CDATA[Monster]]></series_title>
    <series_type>TV</series_type>
    <my_finish_date>2021-06-30</my_finish_date>
    <my_score>10</my_score>
    <my_status>Completed</my_status>
  </anime>
  <anime>
    <series_animedb_id>164</series_animedb_id>
    <series_title>Mononoke Hime &amp; friends</series_title>
    <series_type>Movie</series_type>
    <my_finish_date>0000-00-00</my_finish_date>
    <my_score>0</my_score>
    <my_status>Plan to Watch</my_status>
  </anime>
</myanimelist>"#;

    #[test]
    fn completed_is_a_dated_watch_and_plan_to_watch_the_watchlist() {
        let e = read(XML).unwrap();
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].mal, e[0].title.as_str()), (Some(19), "Monster"));
        assert_eq!(e[0].rating, Some(10.0));
        assert_eq!(e[0].watches, vec![Some("2021-06-30".to_string())]);
        assert!(!e[0].watchlist);
        assert_eq!(e[1].title, "Mononoke Hime & friends");
        assert_eq!((e[1].rating, e[1].watchlist), (None, true));
        assert!(e[1].watches.is_empty());
    }
}
