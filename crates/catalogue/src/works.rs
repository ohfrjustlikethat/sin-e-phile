//! What there is to read (Phase 26, ADR-0067): manga, webtoons, light novels, comics, and the books films were made
//! from, listed by Wikidata, told by Wikipedia, and put in the tables made for films.
//!
//! In order, each run:
//!
//! 1. **The list** ([`list`]), once a week: which works there are, what is known of the new ones, and what the screen
//!    made of each. A quarter of those known already is asked about again each time, so nothing here is older than a
//!    month.
//! 2. **Their stories** ([`describe`]): the opening of each work's article without the facts of its publishing, and its
//!    plot where the opening tells none.
//! 3. **Their meaning** ([`give_meaning`]): a vector for each that has a story, from the model the films' came from, in
//!    a file of its own ([`sinephile_vector_index::flat`]).
//!
//! The best known come first throughout, so a run cut short leaves out what fewest people look for.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use sinephile_embedding::story;
use sinephile_metadata_api::wikipedia::{Extract, Wikipedia, EXTRACTS_PER_REQUEST};
use sinephile_metadata_api::wikitext::PLOTS_PER_REQUEST;
use sinephile_metadata_api::works::{Work, ABOUT_PER_REQUEST};
use sinephile_metadata_api::Transport;
use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::{
    Maker, MeaningRepository, NewWork, ProfileRepository, WorkRepository, MAKERS_FROM,
};
use sinephile_persistence::{Db, TitleVariant};
use sinephile_vector_index::flat::{reading_path, Flat};
use sinephile_works::genres::genres;

use crate::embed::DocumentEmbedder;
use crate::job::JobError;

/// Where a run records what it did (JSON, a [`Report`]).
pub const LAST_KEY: &str = "works.last";
/// When the list was last asked for: days since 1970.
const LISTED_KEY: &str = "works.listed";

/// Days between lists.
const LIST_EVERY: i64 = 7;
/// Works read about, and given a vector, by one run on a small computer. The rest take the whole catalogue.
pub const PER_RUN_MODEST: usize = 2_000;
/// A story shorter than this is told further by the article's plot.
const TOLD: usize = 300;
/// The most kept of a story: what the model reads, and more than a page shows.
const MOST: usize = 1_000;
/// Vectors made between saves.
const SAVE_EVERY: usize = 250;

/// What one run did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub added: usize,
    pub told_again: usize,
    pub described: usize,
    pub embedded: usize,
    /// Works joined to a film or show, by pairs. `None` when the list was not asked for.
    pub on_screen: Option<usize>,
}

fn step(e: impl std::fmt::Display) -> JobError {
    JobError::step("works", e.to_string())
}

// ---- the list ------------------------------------------------------------------

/// Ask for the list if it is a week old. `today` is in days since 1970.
pub async fn list(
    db: &Db,
    wiki: &Wikipedia<'_>,
    today: i64,
    report: &mut Report,
) -> Result<(), JobError> {
    let settings = ProfileRepository::new(db);
    let last: Option<i64> = settings
        .setting(LISTED_KEY)
        .await
        .map_err(step)?
        .and_then(|v| v.parse().ok());
    if last.is_some_and(|last| (last..last + LIST_EVERY).contains(&today)) {
        return Ok(());
    }
    let repo = WorkRepository::new(db);
    let mut known = repo.by_article().await.map_err(step)?;

    let mut widely: Vec<(i64, i64)> = Vec::new();
    let mut ask: Vec<(Form, String, String, i64)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let round = today / LIST_EVERY % 4;
    for form in Form::ALL {
        for work in wiki.works(form).await.map_err(step)? {
            // One item may be of two kinds; and an article that lists works is not one.
            if work.article.starts_with("List of ") || !seen.insert(work.article.clone()) {
                continue;
            }
            let id = known.get(&work.article);
            if let Some(id) = id {
                widely.push((*id, work.known));
            }
            if id.is_none_or(|id| id % 4 == round) {
                ask.push((form, work.item, work.article, work.known));
            }
        }
    }
    repo.set_known(&widely).await.map_err(step)?;

    // The best known of all forms first.
    ask.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.2.cmp(&b.2)));
    for some in ask.chunks(ABOUT_PER_REQUEST) {
        let items: Vec<&str> = some.iter().map(|(_, item, ..)| item.as_str()).collect();
        let about: HashMap<String, Work> = wiki
            .about(&items)
            .await
            .map_err(step)?
            .into_iter()
            .map(|w| (w.item.clone(), w))
            .collect();
        let (mut new, mut again) = (Vec::new(), Vec::new());
        for (form, item, article, widely) in some {
            let Some(about) = about.get(item) else {
                continue;
            };
            let work = work_of(*form, article, *widely, about);
            match known.get(article) {
                Some(id) => again.push((*id, work)),
                None => new.push(work),
            }
        }
        report.told_again += again.len();
        repo.tell_again(&again).await.map_err(step)?;
        report.added += new.len();
        let ids = repo.add(&new).await.map_err(step)?;
        for (id, work) in ids.into_iter().zip(new) {
            known.extend(work.article.map(|article| (article, id)));
        }
    }

    let mut pairs: Vec<(i64, String)> = Vec::new();
    for form in Form::ALL {
        for made in wiki.on_screen(form).await.map_err(step)? {
            if let Some(id) = known.get(&made.article) {
                pairs.push((*id, made.imdb_id));
            }
        }
    }
    report.on_screen = Some(repo.keep_on_screen(&pairs).await.map_err(step)?);
    // Only now: a list cut short is asked for again, and what it had already is not.
    settings
        .set_setting(LISTED_KEY, &today.to_string())
        .await
        .map_err(step)
}

/// The brackets at the end of an article's title, which tell it from others of its name: "(manga)".
fn bracket(article: &str) -> (&str, Option<&str>) {
    match article.strip_suffix(')').and_then(|a| a.rsplit_once(" (")) {
        Some((name, inside)) if !name.is_empty() => (name, Some(inside)),
        _ => (article, None),
    }
}

fn work_of(form: Form, article: &str, known: i64, about: &Work) -> NewWork {
    let (title, inside) = bracket(article);
    // An article begins with a capital whatever it is about: "Xkcd" calls itself xkcd.
    let title = about
        .title
        .as_deref()
        .filter(|own| own.to_lowercase() == title.to_lowercase())
        .unwrap_or(title);
    let mut names: Vec<(TitleVariant, String)> = Vec::new();
    let mut name = |variant: TitleVariant, text: &str| {
        let text = text.trim();
        let there = |t: &str| t.to_lowercase() == text.to_lowercase();
        if !text.is_empty() && !there(title) && !names.iter().any(|(_, n)| there(n)) {
            names.push((variant, text.to_owned()));
        }
    };
    for native in &about.native {
        name(TitleVariant::Native, native);
    }
    for also in about.title.iter().chain(&about.also).take(12) {
        name(TitleVariant::Alternative, bracket(also).0);
    }
    NewWork {
        form: form_of(form, inside),
        title: title.to_owned(),
        names,
        makers: about
            .makers
            .iter()
            .map(|m| Maker {
                person_id: m.imdb.or_else(|| {
                    let number: i64 = m.item.strip_prefix('Q')?.parse().ok()?;
                    // An id has to fit where the interface can hold it.
                    i32::try_from(MAKERS_FROM + number).ok().map(i64::from)
                }),
                name: m.name.clone(),
                drew: m.drew,
            })
            .collect(),
        genres: genres(&about.genres),
        audience: about.audience.as_deref().and_then(audience),
        year: about.year,
        ended: about.ended,
        volumes: about.volumes,
        language: about.language.clone(),
        known: Some(known),
        anilist: about.anilist,
        article: Some(article.to_owned()),
        synopsis: None,
        adult: about
            .genres
            .iter()
            .any(|g| g.contains("hentai") || g.contains("pornograph")),
    }
}

/// Wikidata calls some novels comics and some comics books. What the article calls itself is nearer.
fn form_of(listed: Form, inside: Option<&str>) -> Form {
    let Some(inside) = inside.map(str::to_lowercase) else {
        return listed;
    };
    let says = |words: &[&str]| words.iter().any(|w| inside.contains(w));
    if says(&["light novel"]) {
        Form::LightNovel
    } else if says(&["graphic novel", "comic"]) {
        // A webcomic is one too, and is listed as what it is.
        if listed == Form::Webtoon {
            listed
        } else {
            Form::Comic
        }
    } else if says(&["novel", "short story", "book", "play", "poem", "novella"]) {
        if listed == Form::LightNovel {
            listed
        } else {
            Form::Book
        }
    } else if says(&["manhwa", "webtoon", "manhua"]) {
        Form::Webtoon
    } else if says(&["manga"]) {
        Form::Manga
    } else {
        listed
    }
}

fn audience(said: &str) -> Option<String> {
    let said = said.to_lowercase();
    ["shōnen", "seinen", "shōjo", "josei"]
        .iter()
        .find(|a| said.starts_with(**a))
        .map(|a| (*a).to_owned())
        .or_else(|| said.contains("children").then(|| "children".to_owned()))
}

// ---- stories -------------------------------------------------------------------

/// Read the articles of up to `limit` works nobody has read, and keep what each tells of its story.
pub async fn describe(
    db: &Db,
    wiki: &Wikipedia<'_>,
    limit: usize,
    report: &mut Report,
) -> Result<(), JobError> {
    let repo = WorkRepository::new(db);
    let waiting = repo.unread_articles(limit as i64).await.map_err(step)?;
    for some in waiting.chunks(PLOTS_PER_REQUEST) {
        let articles: Vec<String> = some.iter().map(|(_, article)| article.clone()).collect();
        let mut told: HashMap<&str, String> = HashMap::new();
        for group in articles.chunks(EXTRACTS_PER_REQUEST) {
            let leads = wiki.extracts(group).await.map_err(step)?;
            for article in group {
                if let Some(lead) = answer(&leads, article) {
                    told.insert(article, story::story(lead).told());
                }
            }
        }
        let short: Vec<String> = articles
            .iter()
            .filter(|a| {
                told.get(a.as_str())
                    .is_none_or(|t| t.chars().count() < TOLD)
            })
            .cloned()
            .collect();
        let plots = wiki.plots(&short).await.map_err(step)?;
        for article in &short {
            if let Some(plot) = answer(&plots, article) {
                let all = told.entry(article).or_default();
                *all = format!("{all} {plot}").trim().to_owned();
            }
        }
        let read: Vec<(i64, Option<String>)> = some
            .iter()
            .map(|(id, article)| {
                let text = told
                    .get(article.as_str())
                    .map(|t| story::beginning(t, MOST));
                (*id, text.filter(|t| !t.is_empty()))
            })
            .collect();
        report.described += read.iter().filter(|(_, t)| t.is_some()).count();
        repo.describe(&read).await.map_err(step)?;
    }
    Ok(())
}

/// What was answered of one article. One that has become a paragraph of something larger is told of there with all the
/// rest of it, which is not its story.
fn answer<'a>(answers: &'a [Extract], article: &str) -> Option<&'a str> {
    let found = answers
        .iter()
        .find(|e| e.answers().eq_ignore_ascii_case(article))?;
    let plain = |a: &str| bracket(a).0.to_lowercase();
    let (asked, given) = (plain(article), plain(&found.article));
    (asked.contains(&given) || given.contains(&asked)).then_some(found.text.as_str())
}

// ---- meaning -------------------------------------------------------------------

/// The sentence a work's vector is made from.
pub fn document(work: &sinephile_persistence::repositories::Work) -> String {
    let genres: Vec<&str> = work.genres.iter().map(String::as_str).collect();
    let makers: Vec<&str> = work.makers.iter().map(|m| m.name.as_str()).collect();
    sinephile_embedding::document::build(&sinephile_embedding::document::Document {
        title: &work.title,
        alternative_titles: &[],
        year: work.year,
        kind: work.form.kind().as_str(),
        genres: &genres,
        people: &makers,
        synopsis: work.synopsis.as_deref(),
    })
}

/// A vector for up to `limit` works that have a story and none yet, saved as it goes.
pub async fn give_meaning(
    db: &Db,
    embedder: &mut (dyn DocumentEmbedder + Send),
    path: &Path,
    limit: usize,
    report: &mut Report,
) -> Result<(), JobError> {
    let repo = WorkRepository::new(db);
    let mut flat = Flat::open(path, embedder.dimension() as usize);
    // The file is gone, or is another model's: what the database says it holds, it does not.
    if flat.is_empty() {
        repo.forget_meaning().await.map_err(step)?;
    }
    let waiting = repo.without_meaning(limit as i64).await.map_err(step)?;
    for some in waiting.chunks(SAVE_EVERY) {
        for work in repo.works(some).await.map_err(step)? {
            let sentence = document(&work);
            let vector = crate::meaning::heavy(|| embedder.embed(&sentence))?;
            flat.insert(work.id, &sinephile_embedding::quantise(&vector).values)
                .map_err(step)?;
            tokio::task::yield_now().await;
        }
        flat.save(path).map_err(step)?;
        MeaningRepository::new(db)
            .embedded(some)
            .await
            .map_err(step)?;
        report.embedded += some.len();
    }
    Ok(())
}

/// What the app runs in the background after its catalogue is ready: the list if it is a week old, then stories and
/// vectors for up to `limit` works. What was done before something stopped answering is kept, and recorded.
pub async fn at_launch(
    db: &Db,
    data_dir: &Path,
    transport: Arc<dyn Transport>,
    today: i64,
    limit: usize,
) -> Result<Report, JobError> {
    let mut report = Report::default();
    let wiki = Wikipedia::new(transport.as_ref()).await;
    let mut asked = list(db, &wiki, today, &mut report).await;
    if asked.is_ok() {
        asked = describe(db, &wiki, limit, &mut report).await;
    }
    // What has a story already needs nobody's answer.
    let files = crate::assets::MeaningFiles::find(data_dir);
    let waiting = WorkRepository::new(db)
        .without_meaning(1)
        .await
        .map_err(step)?;
    if files.model.is_file() && files.tokenizer.is_file() && !waiting.is_empty() {
        let mut embedder =
            sinephile_embedder::Embedder::pinned(&files.model, &files.tokenizer).map_err(step)?;
        let path = reading_path(data_dir);
        give_meaning(db, &mut embedder, &path, limit, &mut report).await?;
    }
    if report != Report::default() {
        let record = serde_json::json!({
            "added": report.added,
            "told_again": report.told_again,
            "described": report.described,
            "embedded": report.embedded,
            "on_screen": report.on_screen,
        });
        ProfileRepository::new(db)
            .set_setting(LAST_KEY, &record.to_string())
            .await
            .map_err(step)?;
    }
    asked.map(|()| report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_article_calls_itself_is_what_it_is() {
        assert_eq!(form_of(Form::Comic, Some("novel")), Form::Book);
        assert_eq!(form_of(Form::Book, Some("graphic novel")), Form::Comic);
        assert_eq!(form_of(Form::Manga, Some("light novel")), Form::LightNovel);
        assert_eq!(
            form_of(Form::LightNovel, Some("novel series")),
            Form::LightNovel
        );
        assert_eq!(form_of(Form::Webtoon, Some("webcomic")), Form::Webtoon);
        assert_eq!(form_of(Form::Comic, Some("manhwa")), Form::Webtoon);
        assert_eq!(form_of(Form::Manga, Some("1998")), Form::Manga);
        assert_eq!(form_of(Form::Manga, None), Form::Manga);
    }

    #[test]
    fn a_work_is_named_by_its_article_and_found_by_the_rest() {
        let about = Work {
            item: "Q9".into(),
            title: Some("Minato no Akari".into()),
            native: vec!["港の灯".into()],
            also: vec!["harbour lights".into(), "The Harbour (manga)".into()],
            genres: vec!["hentai".into()],
            audience: Some("shōnen manga".into()),
            makers: vec![sinephile_metadata_api::works::Maker {
                name: "Someone".into(),
                item: "Q999999999".into(),
                imdb: None,
                drew: true,
            }],
            ..Work::default()
        };
        let work = work_of(Form::Manga, "Harbour Lights (manga)", 12, &about);
        assert_eq!(work.title, "Harbour Lights");
        let names: Vec<&str> = work.names.iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(names, ["港の灯", "Minato no Akari", "The Harbour"]);
        assert!(work.adult);
        assert_eq!(work.audience.as_deref(), Some("shōnen"));
        assert_eq!(
            work.makers[0].person_id, None,
            "too large a number for an id"
        );
        let small = Work {
            title: Some("harbour".into()),
            ..Work::default()
        };
        assert_eq!(
            work_of(Form::Webtoon, "Harbour", 1, &small).title,
            "harbour"
        );
        assert_eq!(bracket("(500) Days"), ("(500) Days", None));
        assert_eq!(bracket("X (a) (b)"), ("X (a)", Some("b")));
    }

    #[test]
    fn an_article_that_became_part_of_another_is_not_its_story() {
        let e = |article: &str, requested: Option<&str>| Extract {
            article: article.into(),
            requested: requested.map(str::to_owned),
            text: "t".into(),
        };
        let answers = [
            e("Harbour Lights", Some("Harbour Lights (manga)")),
            e("Somebody Famous", Some("Fluff (comic)")),
            e("Plain", None),
        ];
        assert_eq!(answer(&answers, "Harbour Lights (manga)"), Some("t"));
        assert_eq!(answer(&answers, "Fluff (comic)"), None);
        assert_eq!(answer(&answers, "Plain"), Some("t"));
        assert_eq!(answer(&answers, "Nothing"), None);
    }
}
