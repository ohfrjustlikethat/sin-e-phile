//! What is read (Phase 26, ADR-0067), in the tables Phase 3 made for what is watched.
//!
//! - A **work** is a series, a book or a comic, as a show is one: an item of a reading kind with a `series` row. Its
//!   [`Form`] is one of its keywords, and how widely it is known stands where a film's votes do.
//! - A **part** is a volume, a chapter or an issue that can be opened, as an episode is: an item with an `episodes` row
//!   under its work. Volumes and chapters are not always whole numbers, so its `sort_title` holds both exactly and in
//!   order, and the `episodes` row holds what is left of the point.
//! - A **place** in a part is a saved position: a page of so many, or a character of so many.
//!
//! No migration was needed. Two things have no table of their own: what the screen made of a work, which is one list
//! read and written whole ([`WorkRepository::on_screen`]), and Wikidata's name for a work, which is known again by its
//! article instead.

use std::collections::HashMap;

use sqlx::sqlite::SqliteRow;
use sqlx::{QueryBuilder, Row};

use crate::db::{Db, DbError};
use crate::model::{Form, TitleVariant};
use crate::repositories::search::normalise_query;
use crate::repositories::MediaRepository;

/// Both kinds, for SQL.
pub(crate) const READ: &str = "'manga_chapter', 'comic_issue'";

/// The keyword of a work beginning with a word: its form, or whom it is for.
pub(crate) fn keyword(word: &str) -> String {
    format!(
        "(SELECT k.name FROM media_keywords mk JOIN keywords k ON k.id = mk.keyword_id
           WHERE mk.media_item_id = m.id AND k.name LIKE '{word}: %' LIMIT 1)"
    )
}

/// Where the pairs of works and films are kept (settings).
const ON_SCREEN: &str = "works.on_screen";

/// Characters of story enough to be found by. A film's have to be more, because its first ones say who made it; what is
/// kept of a work is only what happens in it.
const STORY: usize = 80;
/// Days before an article with no story in it is read again.
const READ_AGAIN: i64 = 90;

/// People with no IMDb name are numbered from here on: a person's id is their IMDb number, which has eight digits.
pub const MAKERS_FROM: i64 = 1_900_000_000;
/// And those a file names and nobody else does, from here.
const NAMED_FROM: i64 = 1_800_000_000;

/// Somebody who made a work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Maker {
    /// `None` for one known only by name.
    pub person_id: Option<i64>,
    pub name: String,
    /// They drew it, and may not have written it.
    pub drew: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWork {
    pub form: Form,
    pub title: String,
    /// What else it is called.
    pub names: Vec<(TitleVariant, String)>,
    pub makers: Vec<Maker>,
    pub genres: Vec<String>,
    /// Whom it was drawn for: "shōnen", "seinen".
    pub audience: Option<String>,
    pub year: Option<i32>,
    /// The year it ended, for one that did.
    pub ended: Option<i32>,
    pub volumes: Option<i64>,
    pub language: Option<String>,
    /// How widely it is known: pages on it across Wikimedia's projects.
    pub known: Option<i64>,
    pub anilist: Option<i64>,
    /// Its English Wikipedia article, by which the catalogue knows it again. `None` for one only a file told of.
    pub article: Option<String>,
    pub synopsis: Option<String>,
    /// Pornography, which nothing here lists or suggests.
    pub adult: bool,
}

impl NewWork {
    /// One of which nothing is known but what it is called.
    pub fn named(form: Form, title: &str) -> Self {
        Self {
            form,
            title: title.to_owned(),
            names: Vec::new(),
            makers: Vec::new(),
            genres: Vec::new(),
            audience: None,
            year: None,
            ended: None,
            volumes: None,
            language: None,
            known: None,
            anilist: None,
            article: None,
            synopsis: None,
            adult: false,
        }
    }
}

/// A work as a card or its page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub id: i64,
    pub form: Form,
    pub title: String,
    pub year: Option<i64>,
    pub makers: Vec<Maker>,
    pub genres: Vec<String>,
    pub audience: Option<String>,
    pub known: Option<i64>,
    pub synopsis: Option<String>,
    pub language: Option<String>,
    pub anilist: Option<i64>,
    pub ended: Option<i64>,
    pub volumes: Option<i64>,
    /// Chapters in all, when AniList has said.
    pub chapters: Option<i64>,
    /// 'continuing', 'ended', 'cancelled' or 'upcoming'.
    pub status: Option<String>,
    pub article: Option<String>,
}

/// A work as search looks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkNames {
    pub id: i64,
    pub form: Form,
    pub title: String,
    pub year: Option<i64>,
    pub known: i64,
    /// Votes of the best known film or show made of it.
    pub seen: i64,
    pub names: Vec<String>,
    pub makers: Vec<String>,
    pub genres: Vec<String>,
    pub audience: Option<String>,
}

/// Which part of a work something is. Neither for a book that is its own only part, or an extra beside the numbering.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Numbers {
    pub volume: Option<f64>,
    pub chapter: Option<f64>,
}

impl Numbers {
    /// In order as text, and read back exactly. A volume by itself comes before its chapters, and what has no number
    /// after everything that has.
    pub fn key(self) -> String {
        let one = |n: Option<f64>, none: &str| n.map_or(none.to_owned(), |n| format!("{n:08.2}"));
        let whole = if self.volume.is_some() {
            "--------"
        } else {
            "~~~~~~~~"
        };
        format!(
            "{} {}",
            one(self.volume, "~~~~~~~~"),
            one(self.chapter, whole)
        )
    }

    pub(crate) fn of(key: &str) -> Self {
        let (volume, chapter) = key.split_once(' ').unwrap_or((key, ""));
        Self {
            volume: volume.parse().ok(),
            chapter: chapter.parse().ok(),
        }
    }
}

/// Put the parts of a work in the order they are read in. `told` gives a part's numbers, and the volume it is printed
/// in where somebody says so and its numbers do not.
///
/// Chapters go by their number, whether or not their files say a volume; a whole volume goes after the chapters of the
/// volumes before it, or first when nothing says where those end. Only where the numbers begin again in every volume,
/// as American issues do, is the volume what counts.
pub fn in_order<T>(parts: &mut [T], told: impl Fn(&T) -> (Numbers, Option<f64>)) {
    let all: Vec<(Numbers, Option<f64>)> = parts.iter().map(&told).collect();
    let mut volume_of: HashMap<u64, f64> = HashMap::new();
    let begins_again = all.iter().any(|(n, _)| match (n.chapter, n.volume) {
        (Some(chapter), Some(volume)) => {
            *volume_of.entry(chapter.to_bits()).or_insert(volume) != volume
        }
        _ => false,
    });
    if begins_again {
        parts.sort_by_cached_key(|p| told(p).0.key());
        return;
    }
    let printed: Vec<(f64, f64)> = all
        .iter()
        .filter_map(|(n, printed)| Some((n.volume.or(*printed)?, n.chapter?)))
        .collect();
    let place = |p: &T| match told(p).0 {
        Numbers {
            chapter: Some(chapter),
            ..
        } => (chapter, 0, 0.0),
        Numbers {
            volume: Some(volume),
            ..
        } => {
            let before = printed.iter().filter(|(of, _)| *of < volume);
            let after = before.map(|(_, chapter)| *chapter);
            (after.fold(f64::NEG_INFINITY, f64::max), 1, volume)
        }
        _ => (f64::INFINITY, 2, 0.0),
    };
    parts.sort_by(|a, b| {
        let (a, b) = (place(a), place(b));
        let first = a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
        first.then(a.2.total_cmp(&b.2))
    });
}

/// How far somebody is in a part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The page, or the character.
    pub at: i64,
    pub of: i64,
    pub read_at: String,
}

/// A part of a work, for one profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub id: i64,
    pub numbers: Numbers,
    pub name: String,
    /// Its file here, if there is one: its id, where it is, and how large.
    pub file: Option<PartFile>,
    pub place: Option<Place>,
    pub finished: bool,
}

/// The folder that files the app fetched itself are in, as the library counts folders: none of the person's, so it is
/// not listed among theirs, looked through or watched.
pub const FETCHED: i64 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartFile {
    pub id: i64,
    pub path: String,
    pub size: i64,
    /// Fetched to be read, and let go of again when room is wanted: not one of the person's own.
    pub fetched: bool,
}

fn own(id: i64, path: String, size: i64) -> PartFile {
    PartFile {
        id,
        path,
        size,
        fetched: false,
    }
}

/// The part of a work somebody read last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastRead {
    pub work: i64,
    pub part: i64,
    pub place: Place,
    pub finished: bool,
}

/// A work with files here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelved {
    pub work: i64,
    pub files: i64,
    pub added_at: String,
}

/// The kinds the pairs of [`WorkRepository::on_screen`] join: a work, and what was made of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pair {
    pub work: i64,
    pub title: i64,
}

pub struct WorkRepository<'a> {
    db: &'a Db,
}

fn marks(n: usize) -> String {
    vec!["?"; n].join(",")
}

impl<'a> WorkRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    // ---- the catalogue ----------------------------------------------------------

    /// Works that came from the catalogue, by their articles.
    pub async fn by_article(&self) -> Result<HashMap<String, i64>, DbError> {
        let rows: Vec<(String, i64)> = sqlx::query_as(crate::fixed(format!(
            "SELECT w.article, w.media_item_id FROM wikipedia_article w
               JOIN media_items m ON m.id = w.media_item_id
              WHERE m.kind IN ({READ})"
        )))
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// Put works in the catalogue. One whose AniList id another work already has goes without it.
    pub async fn add(&self, works: &[NewWork]) -> Result<Vec<i64>, DbError> {
        let mut ids = Vec::with_capacity(works.len());
        // Many short transactions: a film may be playing and saving its place meanwhile.
        for some in works.chunks(100) {
            let mut tx = self.db.write().await?;
            for work in some {
                ids.push(add_one(&mut tx, work).await?);
            }
            tx.commit().await?;
        }
        Ok(ids)
    }

    /// What is told of these works now, in the place of what was: names, makers, genres and how long each is. Its story
    /// stays.
    pub async fn tell_again(&self, works: &[(i64, NewWork)]) -> Result<(), DbError> {
        for some in works.chunks(100) {
            let mut tx = self.db.write().await?;
            for (id, work) in some {
                sqlx::query(
                    "UPDATE media_items SET primary_title = ?2, release_year = ?3, original_language = ?4, is_adult = ?5
                      WHERE id = ?1",
                )
                .bind(id)
                .bind(&work.title)
                .bind(work.year)
                .bind(&work.language)
                .bind(work.adult)
                .execute(&mut *tx)
                .await?;
                for of in [
                    "titles WHERE media_item_id",
                    "credits WHERE media_item_id",
                    "media_genres WHERE media_item_id",
                    "media_keywords WHERE media_item_id",
                    "seasons WHERE series_id",
                ] {
                    sqlx::query(crate::fixed(format!("DELETE FROM {of} = ?")))
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                }
                facts(&mut tx, *id, work).await?;
            }
            tx.commit().await?;
        }
        Ok(())
    }

    /// How widely works are known, as of now.
    pub async fn set_known(&self, known: &[(i64, i64)]) -> Result<(), DbError> {
        for some in known.chunks(500) {
            let mut tx = self.db.write().await?;
            for (id, known) in some {
                sqlx::query("UPDATE media_items SET rating_votes = ?2 WHERE id = ?1 AND rating_votes IS NOT ?2")
                    .bind(id)
                    .bind(known)
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
        }
        Ok(())
    }

    /// What AniList says of how long a work is and whether it goes on.
    pub async fn set_length(
        &self,
        work: i64,
        chapters: Option<i64>,
        status: Option<&str>,
    ) -> Result<(), DbError> {
        sqlx::query("UPDATE series SET total_episodes = ?2, status = ?3 WHERE media_item_id = ?1")
            .bind(work)
            .bind(chapters)
            .bind(status)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    /// Works with an article nobody has read, or none lately that had no story in it; the best known first.
    pub async fn unread_articles(&self, limit: i64) -> Result<Vec<(i64, String)>, DbError> {
        Ok(sqlx::query_as(crate::fixed(format!(
            "SELECT m.id, w.article FROM wikipedia_article w
               JOIN media_items m ON m.id = w.media_item_id
              WHERE m.kind IN ({READ}) AND m.is_adult = 0
                AND (w.fetched_at IS NULL
                     OR (m.synopsis IS NULL AND w.fetched_at < datetime('now', '-{READ_AGAIN} days')))
              ORDER BY m.rating_votes DESC NULLS LAST, m.id LIMIT ?"
        )))
        .bind(limit)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// These works' articles have been read now, and what each tells of its story.
    pub async fn describe(&self, read: &[(i64, Option<String>)]) -> Result<(), DbError> {
        for some in read.chunks(100) {
            let mut tx = self.db.write().await?;
            for (id, story) in some {
                sqlx::query("UPDATE wikipedia_article SET fetched_at = datetime('now') WHERE media_item_id = ?")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                if let Some(story) = story {
                    sqlx::query("UPDATE media_items SET synopsis = ? WHERE id = ?")
                        .bind(story)
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                }
            }
            tx.commit().await?;
        }
        Ok(())
    }

    /// Works with a story and no vector yet, the best known first.
    pub async fn without_meaning(&self, limit: i64) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(crate::fixed(format!(
            "SELECT m.id FROM media_items m
               JOIN series s ON s.media_item_id = m.id
               LEFT JOIN new_meaning n ON n.media_item_id = m.id
              WHERE m.kind IN ({READ}) AND n.embedded_at IS NULL AND m.is_adult = 0
                AND length(trim(COALESCE(m.synopsis, ''))) >= {STORY}
              ORDER BY m.rating_votes DESC NULLS LAST, m.id LIMIT ?"
        )))
        .bind(limit)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// The works' vectors are gone, and are all to be made again.
    pub async fn forget_meaning(&self) -> Result<u64, DbError> {
        Ok(sqlx::query(crate::fixed(format!(
            "UPDATE new_meaning SET embedded_at = NULL WHERE embedded_at IS NOT NULL
               AND media_item_id IN (SELECT id FROM media_items WHERE kind IN ({READ}))"
        )))
        .execute(self.db.pool())
        .await?
        .rows_affected())
    }

    /// Works in the catalogue, and of them how many are described and how many have a vector.
    pub async fn counts(&self) -> Result<(i64, i64, i64), DbError> {
        Ok(sqlx::query_as(crate::fixed(format!(
            "SELECT COUNT(*), COUNT(NULLIF(trim(m.synopsis), '')), COUNT(n.embedded_at)
               FROM media_items m JOIN series s ON s.media_item_id = m.id
               LEFT JOIN new_meaning n ON n.media_item_id = m.id
              WHERE m.kind IN ({READ})"
        )))
        .fetch_one(self.db.pool())
        .await?)
    }

    /// Every work, as search looks for them.
    pub async fn names(&self) -> Result<Vec<WorkNames>, DbError> {
        type Row = (
            i64,
            String,
            Option<i64>,
            Option<i64>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let rows: Vec<Row> = sqlx::query_as(crate::fixed(format!(
            "SELECT m.id, m.primary_title, m.release_year, m.rating_votes,
                    (SELECT group_concat(t.title, char(10)) FROM titles t WHERE t.media_item_id = m.id),
                    (SELECT group_concat(p.name, char(10)) FROM credits c JOIN people p ON p.id = c.person_id
                      WHERE c.media_item_id = m.id),
                    (SELECT group_concat(g.name, char(10)) FROM media_genres mg JOIN genres g ON g.id = mg.genre_id
                      WHERE mg.media_item_id = m.id),
                    {}, {}
               FROM media_items m JOIN series s ON s.media_item_id = m.id
              WHERE m.kind IN ({READ}) AND m.is_adult = 0",
            keyword("form"),
            keyword("for")
        )))
        .fetch_all(self.db.pool())
        .await?;
        let pairs = self.on_screen().await?;
        let titles: Vec<i64> = pairs.iter().map(|p| p.title).collect();
        let votes = MediaRepository::new(self.db).votes_of(&titles).await?;
        let mut seen: HashMap<i64, i64> = HashMap::new();
        for pair in &pairs {
            let most = seen.entry(pair.work).or_default();
            *most = votes.get(&pair.title).copied().unwrap_or(0).max(*most);
        }
        let lines = |text: Option<String>| -> Vec<String> {
            text.map(|t| t.split('\n').map(str::to_owned).collect())
                .unwrap_or_default()
        };
        Ok(rows
            .into_iter()
            .map(
                |(id, title, year, known, names, makers, genres, form, audience)| WorkNames {
                    id,
                    form: form_of(form.as_deref()),
                    title,
                    year,
                    known: known.unwrap_or(0),
                    seen: seen.get(&id).copied().unwrap_or(0),
                    names: lines(names),
                    makers: lines(makers),
                    genres: lines(genres),
                    audience: audience.and_then(|a| said_for(&a)),
                },
            )
            .collect())
    }

    /// These works, in no order. An id that is not a work's is left out.
    pub async fn works(&self, ids: &[i64]) -> Result<Vec<Work>, DbError> {
        let mut out = Vec::with_capacity(ids.len());
        for some in ids.chunks(400) {
            let marks = marks(some.len());
            let sql = format!(
                "SELECT m.id, m.primary_title, m.release_year, m.rating_votes, m.synopsis, m.original_language,
                        s.total_episodes, s.status, s.end_year, x.external_id AS anilist, w.article,
                        (SELECT MAX(season_number) FROM seasons WHERE series_id = m.id) AS volumes,
                        {} AS form, {} AS audience
                   FROM media_items m JOIN series s ON s.media_item_id = m.id
                   LEFT JOIN external_ids x ON x.media_item_id = m.id AND x.source = 'anilist'
                   LEFT JOIN wikipedia_article w ON w.media_item_id = m.id
                  WHERE m.kind IN ({READ}) AND m.id IN ({marks})",
                keyword("form"),
                keyword("for")
            );
            let mut query = sqlx::query(crate::fixed(sql));
            for id in some {
                query = query.bind(id);
            }
            for row in query.fetch_all(self.db.pool()).await? {
                out.push(work_of(&row)?);
            }
        }
        let at: HashMap<i64, usize> = out.iter().enumerate().map(|(i, w)| (w.id, i)).collect();
        let found: Vec<i64> = out.iter().map(|w| w.id).collect();
        for some in found.chunks(400) {
            let list = marks(some.len());
            let sql = format!(
                "SELECT c.media_item_id, p.id, p.name, c.role FROM credits c JOIN people p ON p.id = c.person_id
                  WHERE c.media_item_id IN ({list}) ORDER BY c.media_item_id, c.billing, p.name"
            );
            let mut query = sqlx::query_as::<_, (i64, i64, String, String)>(crate::fixed(sql));
            for id in some {
                query = query.bind(id);
            }
            for (work, person_id, name, role) in query.fetch_all(self.db.pool()).await? {
                out[at[&work]].makers.push(Maker {
                    person_id: Some(person_id),
                    name,
                    drew: role == "creator",
                });
            }
            let sql = format!(
                "SELECT mg.media_item_id, g.name FROM media_genres mg JOIN genres g ON g.id = mg.genre_id
                  WHERE mg.media_item_id IN ({list}) ORDER BY mg.media_item_id, g.name"
            );
            let mut query = sqlx::query_as::<_, (i64, String)>(crate::fixed(sql));
            for id in some {
                query = query.bind(id);
            }
            for (work, genre) in query.fetch_all(self.db.pool()).await? {
                out[at[&work]].genres.push(genre);
            }
        }
        Ok(out)
    }

    pub async fn work(&self, id: i64) -> Result<Option<Work>, DbError> {
        Ok(self.works(&[id]).await?.pop())
    }

    pub async fn is_work(&self, id: i64) -> Result<bool, DbError> {
        Ok(sqlx::query_scalar(crate::fixed(format!(
            "SELECT EXISTS (SELECT 1 FROM media_items m JOIN series s ON s.media_item_id = m.id
              WHERE m.id = ? AND m.kind IN ({READ}))"
        )))
        .bind(id)
        .fetch_one(self.db.pool())
        .await?)
    }

    // ---- the screen -------------------------------------------------------------

    /// Every work with what the screen made of it, the most seen of a work's first.
    pub async fn on_screen(&self) -> Result<Vec<Pair>, DbError> {
        let kept: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
            .bind(ON_SCREEN)
            .fetch_optional(self.db.pool())
            .await?;
        Ok(kept
            .unwrap_or_default()
            .split(' ')
            .filter_map(|pair| {
                let (work, title) = pair.split_once(':')?;
                Some(Pair {
                    work: work.parse().ok()?,
                    title: title.parse().ok()?,
                })
            })
            .collect())
    }

    /// Replace the pairs, from works by their ids and films by their IMDb ids. Those the catalogue does not have are
    /// left out. Returns how many were kept.
    pub async fn keep_on_screen(&self, pairs: &[(i64, String)]) -> Result<usize, DbError> {
        let mut titles: HashMap<&str, (i64, i64)> = HashMap::new();
        let mut wanted: Vec<&str> = pairs.iter().map(|(_, imdb)| imdb.as_str()).collect();
        wanted.sort_unstable();
        wanted.dedup();
        for some in wanted.chunks(500) {
            // An episode made from a story is not what somebody looks for beside the book.
            let sql = format!(
                "SELECT x.external_id, x.media_item_id, COALESCE(m.rating_votes, 0)
                   FROM external_ids x JOIN media_items m ON m.id = x.media_item_id
                  WHERE x.source = 'imdb' AND m.kind <> 'episode' AND x.external_id IN ({})",
                marks(some.len())
            );
            let mut query = sqlx::query_as::<_, (String, i64, i64)>(crate::fixed(sql));
            for id in some {
                query = query.bind(*id);
            }
            for (imdb, id, votes) in query.fetch_all(self.db.pool()).await? {
                if let Some(name) = some.iter().find(|n| **n == imdb) {
                    titles.insert(name, (id, votes));
                }
            }
        }
        let mut kept: Vec<(i64, std::cmp::Reverse<i64>, i64)> = pairs
            .iter()
            .filter_map(|(work, imdb)| {
                let (title, votes) = titles.get(imdb.as_str())?;
                Some((*work, std::cmp::Reverse(*votes), *title))
            })
            .collect();
        kept.sort_unstable();
        kept.dedup();
        let text: Vec<String> = kept
            .iter()
            .map(|(work, _, title)| format!("{work}:{title}"))
            .collect();
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES (?, ?)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')",
        )
        .bind(ON_SCREEN)
        .bind(text.join(" "))
        .execute(self.db.pool())
        .await?;
        Ok(kept.len())
    }

    // ---- parts ------------------------------------------------------------------

    /// The part of a work with these numbers and, when it has none, this name; made if there is none.
    pub async fn part(&self, work: i64, numbers: Numbers, name: &str) -> Result<i64, DbError> {
        let key = numbers.key();
        let mut tx = self.db.write().await?;
        let known: Option<i64> = sqlx::query_scalar(
            "SELECT m.id FROM episodes e JOIN media_items m ON m.id = e.media_item_id
              WHERE e.series_id = ?1 AND m.sort_title = ?2 AND (?3 OR m.primary_title = ?4 COLLATE NOCASE)
              ORDER BY m.id LIMIT 1",
        )
        .bind(work)
        .bind(&key)
        .bind(numbers != Numbers::default())
        .bind(name)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(id) = known {
            return Ok(id);
        }
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO media_items (kind, primary_title, sort_title)
             SELECT kind, ?2, ?3 FROM media_items WHERE id = ?1 RETURNING id",
        )
        .bind(work)
        .bind(name)
        .bind(&key)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO episodes (media_item_id, series_id, season_number, episode_number, is_special)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(work)
        .bind(numbers.volume.map(|n| n.floor() as i64))
        .bind(numbers.chapter.map(|n| n.floor() as i64))
        .bind(i64::from(numbers == Numbers::default()))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Every part of a work, in the order they are read in, and how far a profile is in each.
    pub async fn parts(&self, profile_id: i64, work: i64) -> Result<Vec<Part>, DbError> {
        let rows = sqlx::query(
            "SELECT m.id, m.primary_title, COALESCE(m.sort_title, '') AS key,
                    f.id AS file, f.path, f.size_bytes, f.folder_id = 0 AS fetched,
                    p.position_seconds, p.duration_seconds, p.updated_at,
                    EXISTS (SELECT 1 FROM watch_events w WHERE w.profile_id = ?1 AND w.media_item_id = m.id
                              AND w.completed = 1) AS finished
               FROM episodes e JOIN media_items m ON m.id = e.media_item_id
               LEFT JOIN playback_positions p ON p.profile_id = ?1 AND p.media_item_id = m.id
               LEFT JOIN local_files f ON f.id = (
                    SELECT l.id FROM local_file_matches lm JOIN local_files l ON l.id = lm.local_file_id
                     WHERE lm.media_item_id = m.id AND l.missing_since IS NULL AND l.ignored_at IS NULL
                     ORDER BY l.folder_id = 0, l.path LIMIT 1)
              WHERE e.series_id = ?2
              ORDER BY key, m.primary_title COLLATE NOCASE, m.id",
        )
        .bind(profile_id)
        .bind(work)
        .fetch_all(self.db.pool())
        .await?;
        let mut parts = rows
            .iter()
            .map(|r| {
                let file: Option<i64> = r.try_get("file")?;
                let at: Option<i64> = r.try_get("position_seconds")?;
                Ok(Part {
                    id: r.try_get("id")?,
                    numbers: Numbers::of(&r.try_get::<String, _>("key")?),
                    name: r.try_get("primary_title")?,
                    file: match file {
                        Some(id) => Some(PartFile {
                            id,
                            path: r.try_get("path")?,
                            size: r.try_get("size_bytes")?,
                            fetched: r.try_get("fetched")?,
                        }),
                        None => None,
                    },
                    place: match at {
                        Some(at) => Some(Place {
                            at,
                            of: r
                                .try_get::<Option<i64>, _>("duration_seconds")?
                                .unwrap_or(0),
                            read_at: r.try_get("updated_at")?,
                        }),
                        None => None,
                    },
                    finished: r.try_get("finished")?,
                })
            })
            .collect::<Result<Vec<Part>, DbError>>()?;
        in_order(&mut parts, |p| (p.numbers, None));
        Ok(parts)
    }

    /// Every file of the person's own that is read, with its work, in the order of the works' parts: the first of each
    /// work is the one whose cover the work wears. A chapter fetched to be read has a first page and no cover.
    pub async fn files(&self) -> Result<Vec<(i64, i64, PartFile)>, DbError> {
        let rows: Vec<(i64, i64, i64, String, i64)> = sqlx::query_as(crate::fixed(format!(
            "SELECT e.series_id, m.id, f.id, f.path, f.size_bytes
               FROM local_file_matches l
               JOIN local_files f ON f.id = l.local_file_id
               JOIN episodes e ON e.media_item_id = l.media_item_id
               JOIN media_items m ON m.id = e.media_item_id
              WHERE m.kind IN ({READ}) AND f.missing_since IS NULL AND f.ignored_at IS NULL
                AND f.folder_id <> {FETCHED}
              ORDER BY e.series_id, COALESCE(m.sort_title, ''), m.primary_title COLLATE NOCASE, f.path"
        )))
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(work, part, id, path, size)| (work, part, own(id, path, size)))
            .collect())
    }

    /// The files of one library folder, the least recently read first: each with the part it is of and its size. One
    /// never read counts from when it was made.
    pub async fn by_last_read(&self, folder_id: i64) -> Result<Vec<(i64, PartFile)>, DbError> {
        let rows: Vec<(Option<i64>, i64, String, i64)> = sqlx::query_as(
            "SELECT l.media_item_id, f.id, f.path, f.size_bytes
               FROM local_files f LEFT JOIN local_file_matches l ON l.local_file_id = f.id
              WHERE f.folder_id = ?
              ORDER BY MAX(CAST(COALESCE(f.modified_at, '0') AS INTEGER),
                           COALESCE((SELECT MAX(CAST(strftime('%s', p.updated_at) AS INTEGER))
                                       FROM playback_positions p WHERE p.media_item_id = l.media_item_id), 0)),
                       f.id",
        )
        .bind(folder_id)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(part, id, path, size)| {
                let fetched = folder_id == FETCHED;
                (
                    part.unwrap_or(0),
                    PartFile {
                        fetched,
                        ..own(id, path, size)
                    },
                )
            })
            .collect())
    }

    /// The files directly in a folder that somebody placed by hand, each with the work it is of.
    pub async fn by_hand_in(&self, folder: &str) -> Result<Vec<(String, i64)>, DbError> {
        // A drive's own folder ends in one already.
        let folder = folder.trim_end_matches('\\');
        // Everything under the folder is what sorts between it and the next character after its separator.
        Ok(sqlx::query_as::<_, (String, i64)>(crate::fixed(format!(
            "SELECT f.path, e.series_id FROM local_files f
               JOIN local_file_matches l ON l.local_file_id = f.id AND l.is_confirmed = 1
               JOIN episodes e ON e.media_item_id = l.media_item_id
               JOIN media_items m ON m.id = e.media_item_id
              WHERE f.path > ?1 || '\\' AND f.path < ?1 || ']' AND m.kind IN ({READ}) ORDER BY f.path"
        )))
        .bind(folder)
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .filter(|(path, _)| !path[folder.len() + 1..].contains('\\'))
        .collect())
    }

    /// The work a part belongs to.
    pub async fn work_of(&self, part: i64) -> Result<Option<i64>, DbError> {
        Ok(sqlx::query_scalar(crate::fixed(format!(
            "SELECT e.series_id FROM episodes e JOIN media_items m ON m.id = e.media_item_id
              WHERE e.media_item_id = ? AND m.kind IN ({READ})"
        )))
        .bind(part)
        .fetch_optional(self.db.pool())
        .await?)
    }

    /// The part a profile read last of each work, the most recently read work first.
    pub async fn last_read(&self, profile_id: i64, limit: i64) -> Result<Vec<LastRead>, DbError> {
        let rows: Vec<(i64, i64, i64, Option<i64>, String, bool)> = sqlx::query_as(crate::fixed(format!(
            "SELECT work, part, at, of, read_at, finished FROM (
                SELECT e.series_id AS work, p.media_item_id AS part, p.position_seconds AS at,
                       p.duration_seconds AS of, p.updated_at AS read_at,
                       EXISTS (SELECT 1 FROM watch_events w WHERE w.profile_id = p.profile_id
                                 AND w.media_item_id = p.media_item_id AND w.completed = 1) AS finished,
                       ROW_NUMBER() OVER (PARTITION BY e.series_id ORDER BY p.updated_at DESC, p.rowid DESC) AS n
                  FROM playback_positions p JOIN episodes e ON e.media_item_id = p.media_item_id
                  JOIN media_items m ON m.id = p.media_item_id
                 WHERE p.profile_id = ? AND m.kind IN ({READ}))
              WHERE n = 1 ORDER BY read_at DESC, work LIMIT ?"
        )))
        .bind(profile_id)
        .bind(limit)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(work, part, at, of, read_at, finished)| LastRead {
                work,
                part,
                place: Place {
                    at,
                    of: of.unwrap_or(0),
                    read_at,
                },
                finished,
            })
            .collect())
    }

    /// Every part a profile has read through: its work, itself, and when it last was.
    pub async fn read_through(&self, profile_id: i64) -> Result<Vec<(i64, i64, String)>, DbError> {
        Ok(sqlx::query_as(crate::fixed(format!(
            "SELECT e.series_id, w.media_item_id, MAX(COALESCE(w.ended_at, w.started_at))
               FROM watch_events w JOIN media_items m ON m.id = w.media_item_id
               JOIN episodes e ON e.media_item_id = m.id
              WHERE w.profile_id = ? AND w.completed = 1 AND m.kind IN ({READ})
              GROUP BY w.media_item_id ORDER BY e.series_id, w.media_item_id"
        )))
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// Parts read somewhere else, as a service tells of it: read here too, at the time it gives ("2026-12-27 10:00:00").
    /// `last` is the one they are at. A place kept here since then stands.
    pub async fn read_elsewhere(
        &self,
        profile_id: i64,
        parts: &[i64],
        last: Option<i64>,
        at: &str,
    ) -> Result<u64, DbError> {
        let mut tx = self.db.write().await?;
        let mut read = 0;
        for part in parts {
            read += sqlx::query(
                "INSERT INTO watch_events (profile_id, media_item_id, completed, started_at, ended_at)
                 SELECT ?1, ?2, 1, ?3, ?3 WHERE NOT EXISTS
                    (SELECT 1 FROM watch_events WHERE profile_id = ?1 AND media_item_id = ?2 AND completed = 1)",
            )
            .bind(profile_id)
            .bind(part)
            .bind(at)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            sqlx::query(
                "DELETE FROM playback_positions WHERE profile_id = ? AND media_item_id = ? AND updated_at <= ?",
            )
            .bind(profile_id)
            .bind(part)
            .bind(at)
            .execute(&mut *tx)
            .await?;
        }
        if let Some(last) = last {
            // The end of it: what "Keep reading" goes on from.
            sqlx::query(
                "INSERT INTO playback_positions (profile_id, media_item_id, position_seconds, duration_seconds, updated_at)
                 VALUES (?, ?, 1, 1, ?) ON CONFLICT DO NOTHING",
            )
            .bind(profile_id)
            .bind(last)
            .bind(at)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(read)
    }

    /// Works with files of the person's own here, the newest first.
    pub async fn shelf(&self) -> Result<Vec<Shelved>, DbError> {
        let rows: Vec<(i64, i64, String)> = sqlx::query_as(crate::fixed(format!(
            "SELECT e.series_id, COUNT(DISTINCT f.id), MAX(l.matched_at) AS at
               FROM local_file_matches l
               JOIN local_files f ON f.id = l.local_file_id
               JOIN episodes e ON e.media_item_id = l.media_item_id
               JOIN media_items m ON m.id = e.series_id
              WHERE m.kind IN ({READ}) AND f.missing_since IS NULL AND f.ignored_at IS NULL
                AND f.folder_id <> {FETCHED}
              GROUP BY e.series_id ORDER BY at DESC, e.series_id"
        )))
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(work, files, added_at)| Shelved {
                work,
                files,
                added_at,
            })
            .collect())
    }

    /// Works no catalogue told of, that have files here nobody has placed by hand.
    pub async fn untold(&self) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(crate::fixed(format!(
            "SELECT e.series_id FROM local_file_matches l
               JOIN episodes e ON e.media_item_id = l.media_item_id
               JOIN media_items m ON m.id = e.series_id
              WHERE m.kind IN ({READ})
                AND NOT EXISTS (SELECT 1 FROM wikipedia_article w WHERE w.media_item_id = e.series_id)
              GROUP BY e.series_id HAVING MAX(l.is_confirmed) = 0 ORDER BY e.series_id"
        )))
        .fetch_all(self.db.pool())
        .await?)
    }

    /// Forget parts and works that only a file told of, now that no file does and nobody has read, rated or saved them.
    pub async fn tidy(&self) -> Result<u64, DbError> {
        let kept =
            "AND NOT EXISTS (SELECT 1 FROM local_file_matches x WHERE x.media_item_id = m.id)
            AND NOT EXISTS (SELECT 1 FROM playback_positions x WHERE x.media_item_id = m.id)
            AND NOT EXISTS (SELECT 1 FROM watch_events x WHERE x.media_item_id = m.id)
            AND NOT EXISTS (SELECT 1 FROM ratings x WHERE x.media_item_id = m.id)
            AND NOT EXISTS (SELECT 1 FROM watchlist_items x WHERE x.media_item_id = m.id)";
        let mut gone = 0;
        for of in [
            "EXISTS (SELECT 1 FROM episodes e WHERE e.media_item_id = m.id)",
            "EXISTS (SELECT 1 FROM series s WHERE s.media_item_id = m.id)
             AND NOT EXISTS (SELECT 1 FROM wikipedia_article w WHERE w.media_item_id = m.id)
             AND NOT EXISTS (SELECT 1 FROM episodes e WHERE e.series_id = m.id)",
        ] {
            gone += sqlx::query(crate::fixed(format!(
                "DELETE FROM media_items WHERE id IN
                    (SELECT m.id FROM media_items m WHERE m.kind IN ({READ}) AND {of} {kept})"
            )))
            .execute(self.db.pool())
            .await?
            .rows_affected();
        }
        Ok(gone)
    }

    /// Give a work's parts to another work: a wrong match put right. Places and what was read go with them; a part the
    /// other work has already takes what this one had.
    pub async fn become_work(&self, from: i64, to: i64) -> Result<(), DbError> {
        let parts: Vec<(i64, String, String)> = sqlx::query_as(
            "SELECT m.id, COALESCE(m.sort_title, ''), m.primary_title FROM episodes e
               JOIN media_items m ON m.id = e.media_item_id WHERE e.series_id = ?",
        )
        .bind(from)
        .fetch_all(self.db.pool())
        .await?;
        let mut tx = self.db.write().await?;
        for (part, key, name) in parts {
            let there: Option<i64> = sqlx::query_scalar(
                "SELECT m.id FROM episodes e JOIN media_items m ON m.id = e.media_item_id
                  WHERE e.series_id = ?1 AND m.sort_title = ?2 AND (?3 OR m.primary_title = ?4 COLLATE NOCASE)
                  LIMIT 1",
            )
            .bind(to)
            .bind(&key)
            .bind(Numbers::of(&key) != Numbers::default())
            .bind(&name)
            .fetch_optional(&mut *tx)
            .await?;
            match there {
                None => {
                    sqlx::query("UPDATE episodes SET series_id = ?2, season_id = NULL WHERE media_item_id = ?1")
                        .bind(part)
                        .bind(to)
                        .execute(&mut *tx)
                        .await?;
                    sqlx::query(
                        "UPDATE media_items SET kind = (SELECT kind FROM media_items WHERE id = ?2) WHERE id = ?1",
                    )
                    .bind(part)
                    .bind(to)
                    .execute(&mut *tx)
                    .await?;
                }
                Some(there) => {
                    for sql in [
                        "UPDATE OR IGNORE local_file_matches SET media_item_id = ?2 WHERE media_item_id = ?1",
                        "UPDATE OR IGNORE watch_events SET media_item_id = ?2 WHERE media_item_id = ?1",
                        "UPDATE OR IGNORE playback_positions SET media_item_id = ?2 WHERE media_item_id = ?1",
                        "DELETE FROM media_items WHERE id = ?1",
                    ] {
                        let query = sqlx::query(sql).bind(part);
                        let query = if sql.contains("?2") {
                            query.bind(there)
                        } else {
                            query
                        };
                        query.execute(&mut *tx).await?;
                    }
                }
            }
        }
        // What was said of the work itself follows, unless the other has its own.
        for table in ["ratings", "watchlist_items"] {
            sqlx::query(crate::fixed(format!(
                "UPDATE OR IGNORE {table} SET media_item_id = ?2 WHERE media_item_id = ?1"
            )))
            .bind(from)
            .bind(to)
            .execute(&mut *tx)
            .await?;
        }
        // One only a file told of has nothing left to be.
        sqlx::query(
            "DELETE FROM media_items WHERE id = ?1
               AND NOT EXISTS (SELECT 1 FROM wikipedia_article WHERE media_item_id = ?1)",
        )
        .bind(from)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

fn said_for(keyword: &str) -> Option<String> {
    keyword.strip_prefix("for: ").map(str::to_owned)
}

fn form_of(keyword: Option<&str>) -> Form {
    keyword.and_then(Form::of).unwrap_or(Form::Comic)
}

fn work_of(r: &SqliteRow) -> Result<Work, sqlx::Error> {
    Ok(Work {
        id: r.try_get("id")?,
        form: form_of(r.try_get::<Option<String>, _>("form")?.as_deref()),
        title: r.try_get("primary_title")?,
        year: r.try_get("release_year")?,
        makers: Vec::new(),
        genres: Vec::new(),
        audience: r
            .try_get::<Option<String>, _>("audience")?
            .and_then(|a| said_for(&a)),
        known: r.try_get("rating_votes")?,
        synopsis: r
            .try_get::<Option<String>, _>("synopsis")?
            .filter(|s| !s.trim().is_empty()),
        language: r.try_get("original_language")?,
        anilist: r
            .try_get::<Option<String>, _>("anilist")?
            .and_then(|a| a.parse().ok()),
        ended: r.try_get("end_year")?,
        volumes: r.try_get("volumes")?,
        chapters: r.try_get("total_episodes")?,
        status: r.try_get("status")?,
        article: r.try_get("article")?,
    })
}

type Tx = sqlx::Transaction<'static, sqlx::Sqlite>;

async fn add_one(tx: &mut Tx, work: &NewWork) -> Result<i64, DbError> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO media_items (kind, primary_title, release_year, original_language, synopsis, rating_votes, is_adult)
         VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(work.form.kind().as_str())
    .bind(&work.title)
    .bind(work.year)
    .bind(&work.language)
    .bind(&work.synopsis)
    .bind(work.known)
    .bind(work.adult)
    .fetch_one(&mut **tx)
    .await?;
    sqlx::query("INSERT INTO series (media_item_id) VALUES (?)")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    facts(tx, id, work).await?;
    if let Some(article) = &work.article {
        sqlx::query("INSERT INTO wikipedia_article (media_item_id, article) VALUES (?, ?)")
            .bind(id)
            .bind(article)
            .execute(&mut **tx)
            .await?;
    }
    Ok(id)
}

/// What is told of a work beside its own row, for one that has none of it.
async fn facts(tx: &mut Tx, id: i64, work: &NewWork) -> Result<(), DbError> {
    sqlx::query("UPDATE series SET end_year = ? WHERE media_item_id = ?")
        .bind(work.ended)
        .bind(id)
        .execute(&mut **tx)
        .await?;
    if let Some(last) = work.volumes.filter(|v| *v > 0) {
        // The last there is, which says how many: a volume is a season.
        sqlx::query("INSERT INTO seasons (series_id, season_number) VALUES (?, ?)")
            .bind(id)
            .bind(last)
            .execute(&mut **tx)
            .await?;
    }

    // Names of one kind are told apart by a number where a film's have the country they are used in.
    let mut names: QueryBuilder<sqlx::Sqlite> = QueryBuilder::new(
        "INSERT OR IGNORE INTO titles (media_item_id, title, variant, region, normalised) ",
    );
    let first = (TitleVariant::Primary, work.title.clone());
    let all = std::iter::once(&first).chain(&work.names).enumerate();
    names.push_values(all, |mut row, (n, (variant, name))| {
        row.push_bind(id)
            .push_bind(name)
            .push_bind(variant.as_str())
            .push_bind((*variant == TitleVariant::Alternative).then(|| n.to_string()))
            .push_bind(normalise_query(name));
    });
    names.build().execute(&mut **tx).await?;

    for (n, maker) in work.makers.iter().enumerate() {
        let person = person(tx, maker).await?;
        sqlx::query(
            "INSERT OR IGNORE INTO credits (media_item_id, person_id, role, billing) VALUES (?, ?, ?, ?)",
        )
        .bind(id)
        .bind(person)
        // The schema has no artist. Whoever drew it is one of its creators.
        .bind(if maker.drew { "creator" } else { "writer" })
        .bind(n as i64)
        .execute(&mut **tx)
        .await?;
    }
    for genre in &work.genres {
        sqlx::query("INSERT OR IGNORE INTO genres (name) VALUES (?)")
            .bind(genre)
            .execute(&mut **tx)
            .await?;
        sqlx::query(
            "INSERT OR IGNORE INTO media_genres (media_item_id, genre_id) SELECT ?, id FROM genres WHERE name = ?",
        )
        .bind(id)
        .bind(genre)
        .execute(&mut **tx)
        .await?;
    }
    let audience = work.audience.as_ref().map(|a| format!("for: {a}"));
    for keyword in std::iter::once(work.form.keyword()).chain(audience.as_deref()) {
        sqlx::query("INSERT OR IGNORE INTO keywords (name) VALUES (?)")
            .bind(keyword)
            .execute(&mut **tx)
            .await?;
        sqlx::query(
            "INSERT INTO media_keywords (media_item_id, keyword_id) SELECT ?, id FROM keywords WHERE name = ?",
        )
        .bind(id)
        .bind(keyword)
        .execute(&mut **tx)
        .await?;
    }
    if let Some(anilist) = work.anilist {
        sqlx::query(
            "INSERT OR IGNORE INTO external_ids (media_item_id, source, external_id) VALUES (?, 'anilist', ?)",
        )
        .bind(id)
        .bind(anilist.to_string())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// The person's row. One known only by name is whoever of that name has made something to read, or a new person: a
/// name alone does not say it is the one in the films.
async fn person(tx: &mut Tx, maker: &Maker) -> Result<i64, DbError> {
    if let Some(id) = maker.person_id {
        // Somebody IMDb knows is called what it calls them; the rest, what Wikidata calls them now.
        sqlx::query(
            "INSERT INTO people (id, name) VALUES (?1, ?2) ON CONFLICT (id) DO UPDATE
                SET name = excluded.name WHERE people.id >= ?3 AND people.name <> excluded.name",
        )
        .bind(id)
        .bind(&maker.name)
        .bind(MAKERS_FROM)
        .execute(&mut **tx)
        .await?;
        return Ok(id);
    }
    let known: Option<i64> = sqlx::query_scalar(crate::fixed(format!(
        "SELECT p.id FROM people p JOIN credits c ON c.person_id = p.id
           JOIN media_items m ON m.id = c.media_item_id
          WHERE p.name = ? COLLATE NOCASE AND m.kind IN ({READ}) LIMIT 1"
    )))
    .bind(&maker.name)
    .fetch_optional(&mut **tx)
    .await?;
    if let Some(id) = known {
        return Ok(id);
    }
    Ok(sqlx::query_scalar(
        "INSERT INTO people (id, name) VALUES (
            (SELECT COALESCE(MAX(id), ?1) + 1 FROM people WHERE id >= ?1 AND id < ?2), ?3) RETURNING id",
    )
    .bind(NAMED_FROM)
    .bind(MAKERS_FROM)
    .bind(&maker.name)
    .fetch_one(&mut **tx)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_in_the_order_they_are_read_in() {
        let v = |volume: f64| (Some(volume), None, None);
        let c = |chapter: f64| (None, Some(chapter), None);
        let of = |volume: f64, chapter: f64| (Some(volume), Some(chapter), None);
        let printed = |volume: f64, chapter: f64| (None, Some(chapter), Some(volume));
        let extra = (None, None, None);
        for (why, right) in [
            (
                "some files say their volume and some do not",
                vec![of(1.0, 1.0), c(2.0), of(1.0, 3.0), c(4.0), of(2.0, 5.0)],
            ),
            (
                "a volume here among chapters an add-on has",
                vec![
                    printed(1.0, 1.0),
                    printed(1.0, 9.0),
                    v(2.0),
                    printed(3.0, 19.0),
                    c(30.0),
                    extra,
                ],
            ),
            (
                "a volume comes before what is printed in it",
                vec![
                    v(1.0),
                    printed(1.0, 1.0),
                    printed(1.0, 9.0),
                    v(2.0),
                    printed(2.0, 10.0),
                ],
            ),
            (
                "nothing says where a volume ends",
                vec![v(1.0), v(2.0), v(10.0), c(28.0), c(28.5), extra],
            ),
            (
                "issues that begin again in every volume",
                vec![
                    v(1.0),
                    of(1.0, 1.0),
                    of(1.0, 2.0),
                    of(2.0, 1.0),
                    of(2.0, 2.0),
                    c(7.0),
                    extra,
                ],
            ),
        ] {
            let mut parts: Vec<_> = right.iter().rev().copied().collect();
            in_order(&mut parts, |&(volume, chapter, printed)| {
                (Numbers { volume, chapter }, printed)
            });
            assert_eq!(parts, right, "{why}");
        }
    }

    #[test]
    fn numbers_are_in_order_as_text_and_come_back_exactly() {
        let n = |volume, chapter| Numbers { volume, chapter };
        let mut all = [
            n(None, None),
            n(None, Some(100.0)),
            n(None, Some(10.5)),
            n(None, Some(0.0)),
            n(Some(2.0), None),
            n(Some(1.0), Some(12.0)),
            n(Some(1.0), Some(0.0)),
            n(Some(1.0), None),
            n(Some(10.5), None),
        ];
        for one in all {
            assert_eq!(Numbers::of(&one.key()), one, "{}", one.key());
        }
        all.sort_by_key(|n| n.key());
        assert_eq!(
            all,
            [
                n(Some(1.0), None),
                n(Some(1.0), Some(0.0)),
                n(Some(1.0), Some(12.0)),
                n(Some(2.0), None),
                n(Some(10.5), None),
                n(None, Some(0.0)),
                n(None, Some(10.5)),
                n(None, Some(100.0)),
                n(None, None),
            ]
        );
    }
}
