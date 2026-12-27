//! What is anime, as Wikidata has it (ADR-0072): every anime with an IMDb id, its numbers at AniList and MyAnimeList, those
//! of its seasons, its names and its language. Wikidata's facts are in the public domain, so they may be asked for in bulk;
//! AniList's terms forbid that of its own list, which is asked about one show at a time ([`crate::AniList`]).
//!
//! AniList lists each season as a title of its own, and IMDb one show. Wikidata has both, joined, so nothing is matched by
//! its name.
//!
//! Five questions, a few seconds in all (measured 2026-12-27: 6,379 titles, 443 of them with their seasons).

use std::collections::BTreeMap;

use sinephile_persistence::repositories::{AnimeEntry, ListedAnime};
use sinephile_persistence::TitleVariant;

use crate::wikipedia::{WikiError, Wikipedia};
use crate::works::said;

/// Anime series, film, OVA and web series; anime, the older classes of OVA and web anime, and television and short films.
const ANIME: &str = "wd:Q63952888 wd:Q117467261 wd:Q20650540 wd:Q113687694 wd:Q113671041 wd:Q1107 wd:Q220898 wd:Q1047299 \
                     wd:Q104775758 wd:Q117209498 wd:Q11086742";

/// Seasons of an anime, of a web series, and of an animated and any other show. A film told between two of them is none.
const SEASON: &str = "wd:Q100269041 wd:Q61704031 wd:Q125354488 wd:Q3464665";

/// A title's other names are a few; an item can have fifty.
const NAMES: usize = 12;

const LANGUAGE: &str = "OPTIONAL { ?item wdt:P364 ?spoken . ?spoken wdt:P218 ?language }";

/// AniList lists nothing but anime, so whatever has a number there is one, whatever its class.
fn numbered() -> String {
    format!(
        "SELECT DISTINCT ?imdb ?anilist ?mal ?language WHERE {{ ?item wdt:P8729 ?anilist ; wdt:P345 ?imdb . \
         OPTIONAL {{ ?item wdt:P4086 ?mal }} {LANGUAGE} }}"
    )
}

fn classed() -> String {
    format!(
        "SELECT DISTINCT ?imdb ?language WHERE {{ VALUES ?class {{ {ANIME} }} \
         ?item wdt:P31 ?class ; wdt:P345 ?imdb . {LANGUAGE} }}"
    )
}

fn seasons() -> String {
    format!(
        "SELECT DISTINCT ?imdb ?anilist ?mal ?part WHERE {{ VALUES ?class {{ {SEASON} }} \
         ?season wdt:P31 ?class ; wdt:P8729 ?anilist ; (wdt:P179|wdt:P361) ?show . ?show wdt:P345 ?imdb . \
         OPTIONAL {{ ?season wdt:P4086 ?mal }} OPTIONAL {{ ?season p:P179/pq:P1545 ?part }} }}"
    )
}

/// `which` says of `?item` which titles are meant.
fn names(which: &str) -> String {
    format!(
        "SELECT DISTINCT ?imdb ?is ?value WHERE {{ {which} ?item wdt:P345 ?imdb . \
         {{ ?item wdt:P1476 ?value . BIND(\"native\" AS ?is) }} \
         UNION {{ ?item rdfs:label ?value . FILTER(LANG(?value) = \"ja\") BIND(\"native\" AS ?is) }} \
         UNION {{ ?item rdfs:label ?value . FILTER(LANG(?value) = \"en\") BIND(\"english\" AS ?is) }} \
         UNION {{ ?item skos:altLabel ?value . FILTER(LANG(?value) = \"en\") BIND(\"also\" AS ?is) }} }}"
    )
}

impl Wikipedia<'_> {
    /// Every anime with an IMDb id. All of it or an error: half of it would call the other half something else.
    pub async fn anime(&self) -> Result<Vec<ListedAnime>, WikiError> {
        let mut found = Found::default();
        found.numbered(&self.ask(&numbered()).await?);
        found.numbered(&self.ask(&classed()).await?);
        found.seasons(&self.ask(&seasons()).await?);
        found.names(&self.ask(&names("?item wdt:P8729 [] .")).await?);
        let rest = format!(
            "VALUES ?class {{ {ANIME} }} ?item wdt:P31 ?class . FILTER NOT EXISTS {{ ?item wdt:P8729 [] }}"
        );
        found.names(&self.ask(&names(&rest)).await?);
        Ok(found.0.into_values().collect())
    }
}

#[derive(Default)]
struct Found(BTreeMap<String, ListedAnime>);

/// A title's IMDb id, and not a person's or a company's.
fn title(row: &serde_json::Value) -> Option<&str> {
    said(row, "imdb").filter(|id| {
        id.strip_prefix("tt")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn number(row: &serde_json::Value, name: &str) -> Option<i64> {
    said(row, name)?.parse().ok().filter(|n| *n > 0)
}

/// The lowest of several: the first listed there, and so the first made.
fn lower(known: &mut Option<i64>, other: Option<i64>) {
    *known = known.iter().copied().chain(other).min();
}

impl Found {
    fn of(&mut self, imdb: &str) -> &mut ListedAnime {
        self.0
            .entry(imdb.to_owned())
            .or_insert_with(|| ListedAnime {
                imdb_id: imdb.to_owned(),
                ..ListedAnime::default()
            })
    }

    fn numbered(&mut self, rows: &[serde_json::Value]) {
        for row in rows {
            let Some(imdb) = title(row) else { continue };
            let one = self.of(imdb);
            lower(&mut one.anilist, number(row, "anilist"));
            lower(&mut one.mal, number(row, "mal"));
            // Of two, the one it was made in is Japanese: the other is what a dub is in.
            if let Some(language) = said(row, "language") {
                if one.language.is_none() || language == "ja" {
                    one.language = Some(language.to_owned());
                }
            }
        }
    }

    fn seasons(&mut self, rows: &[serde_json::Value]) {
        for row in rows {
            let (Some(imdb), Some(anilist)) = (title(row), number(row, "anilist")) else {
                continue;
            };
            // Only of what is anime by itself: a show of another kind can have one season drawn in Japan.
            let Some(show) = self.0.get_mut(imdb) else {
                continue;
            };
            let (part, mal) = (number(row, "part"), number(row, "mal"));
            match show.seasons.iter_mut().find(|s| s.anilist == anilist) {
                Some(season) => {
                    lower(&mut season.part, part);
                    lower(&mut season.mal, mal);
                }
                None => show.seasons.push(AnimeEntry { anilist, mal, part }),
            }
        }
        for show in self.0.values_mut() {
            // In the order they were made; one with no number of its own is after those that have one.
            show.seasons
                .sort_by_key(|s| (s.part.unwrap_or(i64::MAX), s.anilist));
        }
    }

    fn names(&mut self, rows: &[serde_json::Value]) {
        for row in rows {
            let (Some(imdb), Some(is), Some(name)) =
                (title(row), said(row, "is"), said(row, "value"))
            else {
                continue;
            };
            let Some(one) = self.0.get_mut(imdb) else {
                continue;
            };
            let variant = match is {
                "native" => TitleVariant::Native,
                "english" => TitleVariant::English,
                _ => TitleVariant::Alternative,
            };
            if one.names.len() < NAMES && !one.names.iter().any(|(_, n)| n == name) {
                one.names.push((variant, name.to_owned()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(said: &[(&str, &str)]) -> serde_json::Value {
        said.iter()
            .map(|(k, v)| ((*k).to_owned(), serde_json::json!({ "value": v })))
            .collect::<serde_json::Map<_, _>>()
            .into()
    }

    #[test]
    fn one_title_said_several_times_is_one_and_its_first_number_is_kept() {
        let mut found = Found::default();
        found.numbered(&[
            row(&[("imdb", "tt9000001"), ("anilist", "30"), ("language", "en")]),
            row(&[
                ("imdb", "tt9000001"),
                ("anilist", "20"),
                ("mal", "21"),
                ("language", "ja"),
            ]),
            row(&[("imdb", "tt9000001"), ("language", "en")]),
            // A person's id is one there too, and so is a number that is none.
            row(&[("imdb", "nm9000001"), ("anilist", "40")]),
            row(&[("imdb", "tt9000002"), ("anilist", "x"), ("language", "ko")]),
        ]);
        let all: Vec<_> = found.0.into_values().collect();
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].anilist, all[0].mal), (Some(20), Some(21)));
        assert_eq!(all[0].language.as_deref(), Some("ja"));
        assert_eq!(
            (all[1].anilist, all[1].language.as_deref()),
            (None, Some("ko"))
        );
    }

    #[test]
    fn seasons_come_in_the_order_they_were_made_and_only_to_an_anime() {
        let mut found = Found::default();
        found.numbered(&[row(&[("imdb", "tt9000001")])]);
        found.seasons(&[
            row(&[("imdb", "tt9000001"), ("anilist", "300"), ("part", "3")]),
            row(&[("imdb", "tt9000001"), ("anilist", "500")]),
            // Two halves of one season; and one said twice, once with less.
            row(&[("imdb", "tt9000001"), ("anilist", "210"), ("part", "2")]),
            row(&[
                ("imdb", "tt9000001"),
                ("anilist", "200"),
                ("part", "2"),
                ("mal", "7"),
            ]),
            row(&[("imdb", "tt9000001"), ("anilist", "200"), ("part", "2")]),
            row(&[("imdb", "tt9000001"), ("anilist", "900"), ("part", "1")]),
            row(&[("imdb", "tt9000009"), ("anilist", "10"), ("part", "1")]),
        ]);
        assert_eq!(found.0.len(), 1);
        let seasons = &found.0["tt9000001"].seasons;
        let order: Vec<i64> = seasons.iter().map(|s| s.anilist).collect();
        assert_eq!(order, [900, 200, 210, 300, 500]);
        assert_eq!(seasons[1].mal, Some(7));
    }

    #[test]
    fn a_name_is_kept_once_and_only_a_few_of_them() {
        let mut found = Found::default();
        found.numbered(&[row(&[("imdb", "tt9000001")])]);
        let mut said = vec![
            row(&[("imdb", "tt9000001"), ("is", "native"), ("value", "港の灯")]),
            row(&[("imdb", "tt9000001"), ("is", "native"), ("value", "港の灯")]),
            row(&[
                ("imdb", "tt9000001"),
                ("is", "english"),
                ("value", "Harbour Lights"),
            ]),
            row(&[
                ("imdb", "tt9000009"),
                ("is", "english"),
                ("value", "Nobody's"),
            ]),
        ];
        for n in 0..30 {
            let name = format!("Minato {n}");
            said.push(row(&[
                ("imdb", "tt9000001"),
                ("is", "also"),
                ("value", &name),
            ]));
        }
        found.names(&said);
        let names = &found.0["tt9000001"].names;
        assert_eq!(names.len(), NAMES);
        assert_eq!(names[0], (TitleVariant::Native, "港の灯".to_owned()));
        assert_eq!(
            names[1],
            (TitleVariant::English, "Harbour Lights".to_owned())
        );
        assert_eq!(names[2].0, TitleVariant::Alternative);
    }
}
