//! What somebody read, from their list elsewhere (Phase 26): put with the works there are to read, and read here as far.

use std::collections::HashSet;

use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::WorkRepository;
use sinephile_persistence::{Db, DbError};
use sinephile_works::elsewhere::{self, Reached};
use sinephile_works::{Guess, WorkIndex};

use crate::Entry;

/// How far somebody is in a work, and how long the list says it is, once it has ended.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    pub to: Reached,
    /// "YYYY-MM-DD", when the list says it was finished on a day.
    pub on: Option<String>,
    pub chapters: Option<i64>,
    pub volumes: Option<i64>,
}

/// Every work there is, by its names.
pub struct Shelf {
    index: WorkIndex,
}

impl Shelf {
    pub async fn new(db: &Db) -> Result<Self, DbError> {
        Ok(Self {
            index: WorkIndex::new(WorkRepository::new(db).names().await?),
        })
    }

    /// The work an entry is, or why not. A list of manga holds light novels too and does not say which is which, so where
    /// one of each has the name, only its length can tell.
    pub async fn place(&self, db: &Db, e: &Entry) -> Result<Result<i64, String>, DbError> {
        let of = |form: Form| {
            let id = self.index.the_one(&Guess {
                names: vec![e.title.clone()],
                year: e.year,
                prose: form.is_prose(),
                form: Some(form),
                ..Guess::default()
            })?;
            Some((id, self.index.get(id)?.form))
        };
        let (comic, mut prose) = (of(Form::Manga), of(Form::LightNovel));
        if let Some((id, Form::Book)) = prose {
            // A novel a film was made of is not what a list of manga means by a name, unless it is one of its own: a web
            // novel, which one article tells of together with the comic made from it.
            let told = WorkRepository::new(db).work(id).await?;
            let language = told.and_then(|w| w.language);
            prose = prose.filter(|_| matches!(language.as_deref(), Some("ja" | "ko" | "zh")));
        }
        let both = match (comic.map(|c| c.0), prose.map(|p| p.0)) {
            (None, None) => return Ok(Err("nothing to read by that name in the catalogue".into())),
            (Some(id), None) | (None, Some(id)) => return Ok(Ok(id)),
            (Some(a), Some(b)) => WorkRepository::new(db).works(&[a, b]).await?,
        };
        let length = e.read.as_ref().and_then(|r| r.volumes);
        let mut fits = both
            .iter()
            .filter(|w| length.is_some() && w.volumes == length);
        Ok(match (fits.next(), fits.next()) {
            (Some(one), None) => Ok(one.id),
            _ => Err("a manga and a light novel have that name".into()),
        })
    }
}

/// Read a work here as far as it was read there. Whether that was anything new.
pub async fn record(
    db: &Db,
    profile: i64,
    id: i64,
    read: &Read,
    now: &str,
) -> Result<bool, DbError> {
    let works = WorkRepository::new(db);
    let Some(work) = works.work(id).await? else {
        return Ok(false);
    };
    if work.chapters.is_none() && read.chapters.is_some() {
        works
            .set_length(id, read.chapters, work.status.as_deref())
            .await?;
    }
    let parts = works.parts(profile, id).await?;
    let at = match &read.on {
        Some(day) => format!("{day} 00:00:00"),
        None => now.to_owned(),
    };
    let leave = HashSet::new();
    let marked = elsewhere::read(db, profile, &work, &parts, read.to, &leave, &at).await?;
    Ok(!marked.is_empty())
}
