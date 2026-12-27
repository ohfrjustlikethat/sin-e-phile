//! Books, comics and manga as Wikidata lists them (Phase 26, ADR-0067): every manga, webtoon, light novel and comic with
//! an English article, and every other book a film or series was made from. Wikidata's facts are in the public domain,
//! so they may be asked for in bulk, which the catalogues of manga forbid.
//!
//! Three questions, each answered in seconds: which works there are and in how many languages each has an article
//! ([`Wikipedia::works`], about 18,400 in five answers), what is known of some of them ([`Wikipedia::about`]), and what
//! was made of them for the screen ([`Wikipedia::on_screen`], about 15,200 pairs).

use std::collections::HashMap;

use sinephile_persistence::model::Form;

use crate::transport::Request;
use crate::wikipedia::{
    encode, WikiError, Wikipedia, REGIONS_WAIT, USER_AGENT, WDQS_ENDPOINT, WDQS_HOST,
};

/// The most items one [`Wikipedia::about`] asks about: 200 answer in 1.5 s.
pub const ABOUT_PER_REQUEST: usize = 200;

/// Wikidata's classes for each form. A work of two is the first that lists it: a manga that began as a light novel is
/// two works there, each with an article of its own.
fn classes(form: Form) -> &'static [&'static str] {
    match form {
        // Manga series, manga, one-shot, yonkoma.
        Form::Manga => &["Q21198342", "Q8274", "Q21202185", "Q865484"],
        // Manhwa series, manhwa, webtoon, webcomic, manhua series.
        Form::Webtoon => &["Q74262765", "Q562214", "Q7978994", "Q213369", "Q137637896"],
        // Light novel series, light novel.
        Form::LightNovel => &["Q104213567", "Q747381"],
        // Comic book series, comic strip, limited series, comic, comic book, graphic novel, album, storyline.
        Form::Comic => &[
            "Q14406742",
            "Q838795",
            "Q3297186",
            "Q1004",
            "Q1760610",
            "Q725377",
            "Q2831984",
            "Q115378877",
        ],
        // Literary work, written work, novel series, book series, trilogy, children's book series.
        Form::Book => &[
            "Q7725634",
            "Q47461344",
            "Q1667921",
            "Q277759",
            "Q13593966",
            "Q47068459",
        ],
    }
}

/// A work in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Wikidata's own name for it: `Q` and digits.
    pub item: String,
    /// The title of its English article, which is how the catalogue knows it again.
    pub article: String,
    /// How many of Wikimedia's projects have a page on it: how widely it is known.
    pub known: i64,
}

/// Somebody who made a work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Maker {
    pub name: String,
    pub item: String,
    /// The number of their IMDb name, when Wikidata has it.
    pub imdb: Option<i64>,
    /// They drew it, and may not have written it.
    pub drew: bool,
}

/// What Wikidata knows of a work.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Work {
    pub item: String,
    /// Its name in English.
    pub title: Option<String>,
    /// Its own title, and its name in Japanese and Korean, each once.
    pub native: Vec<String>,
    /// What else it is called in English.
    pub also: Vec<String>,
    pub makers: Vec<Maker>,
    pub genres: Vec<String>,
    /// Whom it was drawn for: "shōnen", "seinen".
    pub audience: Option<String>,
    pub year: Option<i32>,
    /// The year it ended.
    pub ended: Option<i32>,
    pub volumes: Option<i64>,
    /// ISO 639-1.
    pub language: Option<String>,
    pub anilist: Option<i64>,
}

/// A work, by its article, and something made of it for the screen, by its IMDb id.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OnScreen {
    pub article: String,
    pub imdb_id: String,
}

const ENGLISH: &str = "schema:isPartOf <https://en.wikipedia.org/> ; schema:name ?article";

fn values(items: &[&str]) -> String {
    let items: Vec<String> = items
        .iter()
        .filter(|i| is_item(i))
        .map(|i| format!("wd:{i}"))
        .collect();
    items.join(" ")
}

/// `Q` and digits, and nothing that could end the query it goes into.
fn is_item(item: &str) -> bool {
    item.len() > 1
        && item.len() < 12
        && item.starts_with('Q')
        && item[1..].bytes().all(|b| b.is_ascii_digit())
}

fn works_query(form: Form) -> String {
    // Of books, only what the screen was made from: there are far more, and this is an app for films.
    let screen = if form == Form::Book {
        "?film wdt:P144 ?item ; wdt:P345 ?imdb . "
    } else {
        ""
    };
    format!(
        "SELECT DISTINCT ?item ?article ?known WHERE {{ VALUES ?class {{ {} }} \
         ?item wdt:P31 ?class ; wikibase:sitelinks ?known . {screen}\
         ?page schema:about ?item ; {ENGLISH} }}",
        values(classes(form))
    )
}

fn screen_query(form: Form) -> String {
    format!(
        "SELECT DISTINCT ?article ?imdb WHERE {{ VALUES ?class {{ {} }} \
         ?item wdt:P31 ?class . ?film wdt:P144 ?item ; wdt:P345 ?imdb . \
         ?page schema:about ?item ; {ENGLISH} }}",
        values(classes(form))
    )
}

/// Names in English. One that is the same in every language, as a person's mostly is, Wikidata now keeps once for all of
/// them ("mul") and no longer in English beside it: asked for in English alone, Jane Austen had no name.
const NAMED: &str = "FILTER(LANG(?value) IN (\"en\", \"mul\"))";

/// One answer a fact, each saying what it is: asked for together, two authors and three genres would come as six.
fn about_query(items: &str) -> String {
    format!(
        "SELECT ?item ?is ?value ?who ?imdb WHERE {{ VALUES ?item {{ {items} }} \
         {{ ?item rdfs:label ?value . {NAMED} BIND(\"title\" AS ?is) }} \
         UNION {{ ?item wdt:P1476 ?value . BIND(\"native\" AS ?is) }} \
         UNION {{ ?item rdfs:label ?value . FILTER(LANG(?value) IN (\"ja\", \"ko\")) BIND(\"native\" AS ?is) }} \
         UNION {{ ?item skos:altLabel ?value . {NAMED} BIND(\"also\" AS ?is) }} \
         UNION {{ ?item wdt:P50|wdt:P170|wdt:P58 ?who . ?who rdfs:label ?value . {NAMED} \
           OPTIONAL {{ ?who wdt:P345 ?imdb }} BIND(\"by\" AS ?is) }} \
         UNION {{ ?item wdt:P110|wdt:P10837 ?who . ?who rdfs:label ?value . {NAMED} \
           OPTIONAL {{ ?who wdt:P345 ?imdb }} BIND(\"drawn\" AS ?is) }} \
         UNION {{ ?item wdt:P136 ?g . ?g rdfs:label ?value . {NAMED} BIND(\"genre\" AS ?is) }} \
         UNION {{ ?item wdt:P2360 ?a . ?a rdfs:label ?value . {NAMED} BIND(\"for\" AS ?is) }} \
         UNION {{ ?item wdt:P577|wdt:P580 ?value . BIND(\"year\" AS ?is) }} \
         UNION {{ ?item wdt:P571 ?value . BIND(\"begun\" AS ?is) }} \
         UNION {{ ?item wdt:P582 ?value . BIND(\"ended\" AS ?is) }} \
         UNION {{ ?item wdt:P2635 ?value . BIND(\"volumes\" AS ?is) }} \
         UNION {{ ?item wdt:P407 ?l . ?l wdt:P218 ?value . BIND(\"language\" AS ?is) }} \
         UNION {{ ?item wdt:P8731 ?value . BIND(\"anilist\" AS ?is) }} }}"
    )
}

impl Wikipedia<'_> {
    pub(crate) async fn ask(&self, query: &str) -> Result<Vec<serde_json::Value>, WikiError> {
        let url = format!("{WDQS_ENDPOINT}?query={}", encode(query));
        let request = Request::get(url)
            .header("accept", "application/sparql-results+json")
            .header("user-agent", USER_AGENT)
            .wait(REGIONS_WAIT);
        let response = self.execute(WDQS_HOST, request).await?;
        rows(&response.body)
    }

    /// Every work of one form, the most widely known first.
    pub async fn works(&self, form: Form) -> Result<Vec<Listed>, WikiError> {
        Ok(listed(&self.ask(&works_query(form)).await?))
    }

    /// What is known of these works, by their items; at most [`ABOUT_PER_REQUEST`]. One Wikidata has nothing to say of
    /// is absent.
    pub async fn about(&self, items: &[&str]) -> Result<Vec<Work>, WikiError> {
        let items = values(&items[..items.len().min(ABOUT_PER_REQUEST)]);
        if items.is_empty() {
            return Ok(Vec::new());
        }
        Ok(described(&self.ask(&about_query(&items)).await?))
    }

    /// What was made for the screen of every work of one form.
    pub async fn on_screen(&self, form: Form) -> Result<Vec<OnScreen>, WikiError> {
        let rows = self.ask(&screen_query(form)).await?;
        Ok(rows
            .iter()
            .filter_map(|row| {
                let imdb_id = said(row, "imdb")?;
                // An episode's or a person's id is an id too: only a title's is wanted.
                imdb_id.starts_with("tt").then(|| OnScreen {
                    article: said(row, "article").unwrap_or_default().to_owned(),
                    imdb_id: imdb_id.to_owned(),
                })
            })
            .filter(|o| !o.article.is_empty())
            .collect())
    }
}

fn rows(body: &str) -> Result<Vec<serde_json::Value>, WikiError> {
    let shape = |detail: String| WikiError::Shape {
        host: WDQS_HOST.into(),
        detail,
    };
    let mut value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| shape(e.to_string()))?;
    match value["results"]["bindings"].take() {
        serde_json::Value::Array(rows) => Ok(rows),
        _ => Err(shape("results.bindings is not an array".into())),
    }
}

pub(crate) fn said<'a>(row: &'a serde_json::Value, name: &str) -> Option<&'a str> {
    let text = row[name]["value"].as_str()?.trim();
    (!text.is_empty()).then_some(text)
}

/// `http://www.wikidata.org/entity/Q42`, or the item alone.
fn item(row: &serde_json::Value, name: &str) -> Option<String> {
    let item = said(row, name)?.rsplit('/').next()?;
    is_item(item).then(|| item.to_owned())
}

fn listed(rows: &[serde_json::Value]) -> Vec<Listed> {
    let mut found: Vec<Listed> = rows
        .iter()
        .filter_map(|row| {
            Some(Listed {
                item: item(row, "item")?,
                article: said(row, "article")?.to_owned(),
                known: said(row, "known")?.parse().ok()?,
            })
        })
        .collect();
    found.sort_by(|a, b| {
        b.known
            .cmp(&a.known)
            .then_with(|| a.article.cmp(&b.article))
    });
    found.dedup_by(|a, b| a.article == b.article);
    found
}

/// Of "1998-01-01T00:00:00Z". One before our era ("-2100-01-01…") is none a card could say.
fn year(date: &str) -> Option<i32> {
    let year = date.split('-').next()?;
    (year.len() == 4).then(|| year.parse().ok())?
}

fn described(rows: &[serde_json::Value]) -> Vec<Work> {
    let mut order: Vec<String> = Vec::new();
    let mut works: HashMap<String, Work> = HashMap::new();
    // When the making of it began, for one that was never published, or not that Wikidata knows.
    let mut begun: HashMap<String, i32> = HashMap::new();
    for row in rows {
        let (Some(id), Some(is), Some(value)) =
            (item(row, "item"), said(row, "is"), said(row, "value"))
        else {
            continue;
        };
        let work = works.entry(id.clone()).or_insert_with(|| {
            order.push(id.clone());
            Work {
                item: id,
                ..Work::default()
            }
        });
        let once = |list: &mut Vec<String>| {
            if !list.iter().any(|v| v == value) {
                list.push(value.to_owned());
            }
        };
        // The English name, where there is one as well as the one for every language.
        let english = row["value"]["xml:lang"].as_str() != Some("mul");
        match is {
            "title" if english || work.title.is_none() => work.title = Some(value.to_owned()),
            "native" => once(&mut work.native),
            "also" => once(&mut work.also),
            "genre" => once(&mut work.genres),
            "for" => work.audience = work.audience.take().or_else(|| Some(value.to_owned())),
            // The first of several: when it began, or first came out. The last, for when it ended.
            "year" => work.year = year(value).into_iter().chain(work.year).min(),
            "begun" => {
                if let Some(year) = year(value) {
                    let first = begun.entry(work.item.clone()).or_insert(year);
                    *first = year.min(*first);
                }
            }
            "ended" => work.ended = year(value).max(work.ended),
            // Parts of all kinds are counted there; the fewest are the volumes.
            "volumes" => {
                let count = value.parse::<f64>().ok().map(|n| n as i64);
                work.volumes = count
                    .filter(|n| *n > 0)
                    .into_iter()
                    .chain(work.volumes)
                    .min();
            }
            "language" => work.language = work.language.take().or_else(|| Some(value.to_owned())),
            "anilist" => work.anilist = work.anilist.or_else(|| value.parse().ok()),
            "by" | "drawn" => {
                let Some(who) = item(row, "who") else {
                    continue;
                };
                let drew = is == "drawn";
                match work.makers.iter_mut().find(|m| m.item == who) {
                    // Writer and artist in one is the writer.
                    Some(known) => {
                        known.drew &= drew;
                        if english {
                            known.name = value.to_owned();
                        }
                    }
                    None => work.makers.push(Maker {
                        name: value.to_owned(),
                        item: who,
                        imdb: said(row, "imdb")
                            .and_then(|id| id.strip_prefix("nm"))
                            .and_then(|n| n.parse().ok()),
                        drew,
                    }),
                }
            }
            _ => {}
        }
    }
    // Answers come in no order; what is written down of a work is the same whenever it is asked for.
    order
        .into_iter()
        .filter_map(|id| works.remove(&id))
        .map(|mut w| {
            w.year = w.year.or_else(|| begun.get(&w.item).copied());
            w.also.sort_unstable();
            w.genres.sort_unstable();
            w.makers
                .sort_by(|a, b| a.drew.cmp(&b.drew).then_with(|| a.name.cmp(&b.name)));
            w
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pairs: &[(&str, &str)]) -> serde_json::Value {
        let mut row = serde_json::Map::new();
        for (k, v) in pairs {
            row.insert((*k).into(), serde_json::json!({ "value": v }));
        }
        serde_json::Value::Object(row)
    }

    #[test]
    fn the_list_is_the_best_known_first_and_each_article_once() {
        let rows = [
            row(&[
                ("item", "http://www.wikidata.org/entity/Q1"),
                ("article", "Little known"),
                ("known", "3"),
            ]),
            row(&[
                ("item", "http://www.wikidata.org/entity/Q2"),
                ("article", "Well known"),
                ("known", "80"),
            ]),
            row(&[
                ("item", "http://www.wikidata.org/entity/Q2"),
                ("article", "Well known"),
                ("known", "80"),
            ]),
            row(&[("item", "not an item"), ("article", "x"), ("known", "1")]),
        ];
        let list = listed(&rows);
        let names: Vec<_> = list.iter().map(|l| l.article.as_str()).collect();
        assert_eq!(names, ["Well known", "Little known"]);
    }

    #[test]
    fn a_name_for_every_language_is_a_name_in_english() {
        let e = |q: &str| format!("http://www.wikidata.org/entity/{q}");
        let fact = |lang: &str, is: &str, value: &str, who: &str| {
            serde_json::json!({
                "item": { "value": e("Q9") }, "is": { "value": is }, "who": { "value": e(who) },
                "value": { "value": value, "xml:lang": lang },
            })
        };
        let of = |rows: &[serde_json::Value]| described(rows).remove(0);
        let work = of(&[
            fact("mul", "title", "Harbour Lights", "Q9"),
            fact("mul", "by", "A. Writer", "Q10"),
            fact("mul", "by", "Zoë B.", "Q11"),
            fact("en", "by", "Zoe Bright", "Q11"),
        ]);
        assert_eq!(work.title.as_deref(), Some("Harbour Lights"));
        let makers: Vec<_> = work.makers.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(makers, ["A. Writer", "Zoe Bright"]);
        let work = of(&[
            fact("en", "title", "The Lamp", "Q9"),
            fact("mul", "title", "Lampe", "Q9"),
        ]);
        assert_eq!(work.title.as_deref(), Some("The Lamp"));
        assert!(about_query("wd:Q9").contains("IN (\"en\", \"mul\")"));
    }

    #[test]
    fn the_year_is_when_it_came_out_and_not_when_it_was_begun() {
        let of = |facts: &[(&str, &str)]| {
            let rows: Vec<_> = facts
                .iter()
                .map(|(is, value)| row(&[("item", "Q9"), ("is", is), ("value", value)]))
                .collect();
            described(&rows).remove(0).year
        };
        let begun = ("begun", "1800-01-01T00:00:00Z");
        assert_eq!(of(&[begun, ("year", "1813-01-28T00:00:00Z")]), Some(1813));
        assert_eq!(of(&[begun, ("begun", "1796-01-01T00:00:00Z")]), Some(1796));
        assert_eq!(of(&[("year", "-2100-01-01T00:00:00Z")]), None);
    }

    #[test]
    fn a_work_is_gathered_from_one_fact_an_answer() {
        let e = |q: &str| format!("http://www.wikidata.org/entity/{q}");
        let of = |is: &str, value: &str| row(&[("item", &e("Q9")), ("is", is), ("value", value)]);
        let by = |is: &str, name: &str, who: &str, imdb: Option<&str>| {
            let (item, who) = (e("Q9"), e(who));
            let mut pairs = vec![("item", item.as_str()), ("is", is), ("value", name)];
            pairs.push(("who", &who));
            pairs.extend(imdb.map(|i| ("imdb", i)));
            row(&pairs)
        };
        let work = described(&[
            of("title", "Harbour Lights"),
            of("native", "港の灯"),
            of("native", "港の灯"),
            of("also", "Minato no Akari"),
            of("year", "2003-12-01T00:00:00Z"),
            of("year", "1998-01-01T00:00:00Z"),
            of("ended", "2004-03-01T00:00:00Z"),
            of("volumes", "162"),
            of("volumes", "18"),
            of("for", "seinen"),
            of("language", "ja"),
            of("anilist", "30021"),
            of("genre", "mystery anime and manga"),
            by("drawn", "B. Artist", "Q11", None),
            by("drawn", "A. Writer", "Q10", Some("nm0000175")),
            by("by", "A. Writer", "Q10", Some("nm0000175")),
        ])
        .remove(0);
        assert_eq!(work.title.as_deref(), Some("Harbour Lights"));
        assert_eq!(work.native, ["港の灯"]);
        assert_eq!((work.year, work.anilist), (Some(1998), Some(30021)));
        assert_eq!((work.ended, work.volumes), (Some(2004), Some(18)));
        assert_eq!(work.audience.as_deref(), Some("seinen"));
        assert_eq!(work.language.as_deref(), Some("ja"));
        // The one who wrote and drew it wrote it; the other only drew.
        let makers: Vec<_> = work
            .makers
            .iter()
            .map(|m| (m.name.as_str(), m.imdb, m.drew))
            .collect();
        assert_eq!(
            makers,
            [("A. Writer", Some(175), false), ("B. Artist", None, true)]
        );
    }

    #[test]
    fn nothing_but_an_item_goes_into_a_query() {
        assert_eq!(values(&["Q1", "Q2 } DROP", "P31", "Q", "tt1"]), "wd:Q1");
        assert!(works_query(Form::Book).contains("P144"));
        assert!(!works_query(Form::Manga).contains("P144"));
        // Each class belongs to one form.
        let mut all: Vec<&str> = Form::ALL
            .iter()
            .flat_map(|f| classes(*f).iter().copied())
            .collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }
}
