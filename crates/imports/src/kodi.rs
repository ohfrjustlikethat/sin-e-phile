//! Kodi's exported library (Phase 20, Appendix F, I60): `videodb.xml`, written by Settings, Media, Library, Export
//! library as a single file. Each `<movie>` carries its title, year, IMDb id (`<uniqueid type="imdb">`, or `<id>` in
//! older files), `<playcount>`, `<lastplayed>` and `<userrating>` (1 to 10). A film played is a watch on its last day;
//! a film rated is a rating out of ten. Shows are left out: Kodi keeps watched state per episode, which the catalogue
//! matches by its own episode numbers, and an episode watched is not the show watched.

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::{Entry, ImportError, Kind};

#[derive(Default)]
struct Movie {
    title: String,
    year: Option<i64>,
    imdb: Option<String>,
    plays: i64,
    last: Option<String>,
    rating: Option<f64>,
}

pub fn read(xml: &str) -> Result<Vec<Entry>, ImportError> {
    let mut reader = Reader::from_str(xml);
    let mut out = Vec::new();
    let mut movie: Option<Movie> = None;
    // Only a movie's own fields: its cast and sets hold names and titles of their own.
    let mut depth = 0usize;
    let mut text = String::new();
    let mut imdb_id = false;
    loop {
        match reader
            .read_event()
            .map_err(|e| ImportError::Read("the XML".into(), e.to_string()))?
        {
            Event::Start(e) => {
                text.clear();
                if e.name().as_ref() == b"movie" {
                    movie = Some(Movie::default());
                    depth = 0;
                } else if movie.is_some() {
                    depth += 1;
                    imdb_id = e.name().as_ref() == b"uniqueid"
                        && e.attributes()
                            .flatten()
                            .any(|a| a.key.as_ref() == b"type" && a.value.as_ref() == b"imdb");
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
            }
            Event::End(e) => {
                let name = e.name();
                if name.as_ref() == b"movie" {
                    if let Some(m) = movie.take() {
                        if !m.title.is_empty() && (m.plays > 0 || m.rating.is_some()) {
                            out.push(Entry {
                                title: m.title,
                                year: m.year,
                                imdb: m.imdb,
                                kind: Some(Kind::Film),
                                rating: m.rating,
                                watches: if m.plays > 0 {
                                    vec![m.last]
                                } else {
                                    Vec::new()
                                },
                                ..Default::default()
                            });
                        }
                    }
                } else if let Some(m) = movie.as_mut() {
                    if depth == 1 {
                        let v = text.trim();
                        match name.as_ref() {
                            b"title" => m.title = v.to_string(),
                            b"year" => m.year = v.parse().ok().filter(|y| *y > 1800),
                            b"uniqueid" if imdb_id && v.starts_with("tt") => {
                                m.imdb = Some(v.to_string())
                            }
                            b"id" if v.starts_with("tt") && m.imdb.is_none() => {
                                m.imdb = Some(v.to_string())
                            }
                            b"playcount" => m.plays = v.parse().unwrap_or(0),
                            b"lastplayed" => m.last = (v.len() >= 10).then(|| v[..10].to_string()),
                            b"userrating" => m.rating = v.parse::<f64>().ok().filter(|r| *r > 0.0),
                            _ => {}
                        }
                    }
                    depth = depth.saturating_sub(1);
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}
