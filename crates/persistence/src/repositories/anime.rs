//! What is anime, and what AniList calls it (ADR-0072, migration 0053): the list Wikidata gives, put on the catalogue's
//! titles by their IMDb ids, and what AniList itself says of one that was opened.

use std::collections::{HashMap, HashSet};

use sqlx::{QueryBuilder, Sqlite, Transaction};

use crate::db::{Db, DbError};
use crate::model::TitleVariant;

/// One season of a show, as AniList numbers it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnimeEntry {
    pub anilist: i64,
    pub mal: Option<i64>,
    pub part: Option<i64>,
}

/// One anime of the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListedAnime {
    pub imdb_id: String,
    pub anilist: Option<i64>,
    pub mal: Option<i64>,
    /// ISO 639-1, the original soundtrack's.
    pub language: Option<String>,
    pub names: Vec<(TitleVariant, String)>,
    /// Its seasons in the order they were made. The show's own numbers are the first's, when it has none.
    pub seasons: Vec<AnimeEntry>,
}

/// What a list changed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MarkedAnime {
    /// Titles of the list the catalogue has.
    pub held: usize,
    /// Of those, with a number at AniList.
    pub numbered: usize,
    /// Titles that were not called anime before.
    pub gained: usize,
    /// Titles that were, and are not.
    pub lost: usize,
}

/// A title AniList might know, and the list says nothing of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmet {
    pub title: String,
    pub year: Option<i64>,
    pub kind: String,
    /// Every name it has here.
    pub names: Vec<String>,
}

pub struct AnimeRepository<'a> {
    db: &'a Db,
}

/// Titles written of in one go: a few hundredths of a second, which is what somebody else's write may wait for.
const AT_ONCE: usize = 200;

/// What can be anime. A manga has a number at AniList too, and is none of this one's business.
const KINDS: &str = "'film', 'series', 'anime_film', 'anime_series'";

/// Whether title `m` is drawn, by IMDb's genres.
const DRAWN: &str = "EXISTS (SELECT 1 FROM media_genres mg JOIN genres g ON g.id = mg.genre_id
                              WHERE mg.media_item_id = m.id AND g.name = 'Animation')";

struct Held {
    id: i64,
    kind: String,
    year: Option<i64>,
    votes: i64,
}

type Tx<'t> = Transaction<'t, Sqlite>;

async fn give_number(
    tx: &mut Tx<'_>,
    item: i64,
    source: &str,
    number: Option<i64>,
    taken: &mut HashSet<i64>,
) -> Result<bool, DbError> {
    // One title a number, which the schema holds to: the first to ask has it.
    let Some(number) = number.filter(|n| taken.insert(*n)) else {
        return Ok(false);
    };
    let number = number.to_string();
    sqlx::query(
        "DELETE FROM external_ids WHERE source = ?1 AND external_id = ?2 AND media_item_id <> ?3",
    )
    .bind(source)
    .bind(&number)
    .bind(item)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "INSERT INTO external_ids (media_item_id, source, external_id) VALUES (?1, ?2, ?3)
         ON CONFLICT (media_item_id, source) DO UPDATE
           SET external_id = excluded.external_id, confidence = 1.0
         WHERE external_id <> excluded.external_id OR confidence < 1.0",
    )
    .bind(item)
    .bind(source)
    .bind(&number)
    .execute(&mut **tx)
    .await?;
    Ok(true)
}

/// Its names, left for the catch-up to normalise, which is also what makes them searchable.
async fn give_names(
    tx: &mut Tx<'_>,
    item: i64,
    names: &[(TitleVariant, String)],
) -> Result<(), DbError> {
    let known: Vec<String> = sqlx::query_scalar("SELECT title FROM titles WHERE media_item_id = ?")
        .bind(item)
        .fetch_all(&mut **tx)
        .await?;
    for (variant, name) in names {
        // Under another heading it is still the same name, and is found by it already.
        if known.iter().any(|k| k.eq_ignore_ascii_case(name)) {
            continue;
        }
        sqlx::query(
            "INSERT OR IGNORE INTO titles (media_item_id, title, variant) VALUES (?, ?, ?)",
        )
        .bind(item)
        .bind(name)
        .bind(variant.as_str())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

fn anime_kind(kind: &str) -> &'static str {
    match kind {
        "film" | "anime_film" => "anime_film",
        _ => "anime_series",
    }
}

async fn call_it_anime(
    tx: &mut Tx<'_>,
    item: i64,
    kind: &str,
    language: Option<&str>,
) -> Result<(), DbError> {
    sqlx::query(
        "UPDATE media_items
            SET kind = ?2, original_language = COALESCE(?3, original_language), updated_at = datetime('now')
          WHERE id = ?1 AND (kind <> ?2 OR (?3 IS NOT NULL AND original_language IS NOT ?3))",
    )
    .bind(item)
    .bind(anime_kind(kind))
    .bind(language)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl<'a> AnimeRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    /// Put the whole list on the catalogue. A title is a film or a series by what IMDb calls it.
    ///
    /// `afresh` first forgets what was known before there was a list, when titles were matched by name: every number from
    /// AniList and MyAnimeList, and that a title is anime when the list has not got it and it is not even drawn. That is
    /// for the first list only: afterwards what AniList said of a title somebody opened ([`Self::meet`]) stands.
    pub async fn mark(&self, listed: &[ListedAnime], afresh: bool) -> Result<MarkedAnime, DbError> {
        // Whatever can be read before writing is: nobody else writes while this does.
        let mut held: HashMap<String, Held> = HashMap::new();
        for some in listed.chunks(500) {
            let mut ask: QueryBuilder<Sqlite> = QueryBuilder::new(format!(
                "SELECT x.external_id, m.id, m.kind, m.release_year, COALESCE(m.rating_votes, 0)
                   FROM external_ids x JOIN media_items m ON m.id = x.media_item_id
                  WHERE x.source = 'imdb' AND m.kind IN ({KINDS}) AND x.external_id IN ("
            ));
            let mut ids = ask.separated(", ");
            for one in some {
                ids.push_bind(&one.imdb_id);
            }
            ask.push(")");
            let rows: Vec<(String, i64, String, Option<i64>, i64)> =
                ask.build_query_as().fetch_all(self.db.pool()).await?;
            held.extend(rows.into_iter().map(|(imdb, id, kind, year, votes)| {
                (
                    imdb,
                    Held {
                        id,
                        kind,
                        year,
                        votes,
                    },
                )
            }));
        }
        let mut here: Vec<(&ListedAnime, &Held)> = listed
            .iter()
            .filter_map(|l| Some((l, held.get(&l.imdb_id)?)))
            .collect();
        // Two titles of one number are a show and what another country made of it: the number is the first's.
        here.sort_by_key(|(_, h)| (h.year.unwrap_or(i64::MAX), std::cmp::Reverse(h.votes), h.id));

        let mut did = MarkedAnime {
            held: here.len(),
            ..MarkedAnime::default()
        };
        // A list with nothing the catalogue has is no list: whatever is known stands.
        if here.is_empty() {
            return Ok(did);
        }
        if afresh {
            did.lost = self.forget(&here).await?;
        }

        // Some at a time. Stopped half way, the list is asked for again at the next launch, and puts it right.
        let (mut anilist, mut mal) = (HashSet::new(), HashSet::new());
        for some in here.chunks(AT_ONCE) {
            let since = std::time::Instant::now();
            let mut tx = self.db.write().await?;
            for (one, h) in some {
                if h.kind != anime_kind(&h.kind) {
                    did.gained += 1;
                }
                call_it_anime(&mut tx, h.id, &h.kind, one.language.as_deref()).await?;
                let first = one.seasons.first();
                let number = one.anilist.or(first.map(|s| s.anilist));
                let theirs = one.mal.or(first.and_then(|s| s.mal));
                did.numbered +=
                    usize::from(give_number(&mut tx, h.id, "anilist", number, &mut anilist).await?);
                give_number(&mut tx, h.id, "mal", theirs, &mut mal).await?;
                give_names(&mut tx, h.id, &one.names).await?;
            }
            tx.commit().await?;
            self.db.make_way(since).await;
        }

        let since = std::time::Instant::now();
        let mut tx = self.db.write().await?;
        sqlx::query("DELETE FROM anime_entries")
            .execute(&mut *tx)
            .await?;
        for (one, h) in &here {
            for season in &one.seasons {
                sqlx::query(
                    "INSERT OR IGNORE INTO anime_entries (anilist_id, series_id, mal_id, part) VALUES (?, ?, ?, ?)",
                )
                .bind(season.anilist)
                .bind(h.id)
                .bind(season.mal)
                .bind(season.part)
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        self.db.make_way(since).await;
        Ok(did)
    }

    /// Before the first list: every number names had given, and that a title is anime where the list has not got it and it
    /// is not drawn. How many stopped being anime.
    async fn forget(&self, here: &[(&ListedAnime, &Held)]) -> Result<usize, DbError> {
        let numbered: Vec<i64> = sqlx::query_scalar(crate::fixed(format!(
            "SELECT DISTINCT x.media_item_id FROM external_ids x JOIN media_items m ON m.id = x.media_item_id
              WHERE x.source IN ('anilist', 'mal') AND m.kind IN ({KINDS})"
        )))
        .fetch_all(self.db.pool())
        .await?;
        let listed: HashSet<i64> = here.iter().map(|(_, h)| h.id).collect();
        let not_drawn: Vec<i64> = sqlx::query_scalar(crate::fixed(format!(
            "SELECT m.id FROM media_items m
              WHERE m.kind IN ('anime_film', 'anime_series') AND NOT {DRAWN}"
        )))
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .filter(|id| !listed.contains(id))
        .collect();
        for some in numbered.chunks(AT_ONCE) {
            let since = std::time::Instant::now();
            let mut tx = self.db.write().await?;
            for id in some {
                sqlx::query(
                    "DELETE FROM external_ids WHERE media_item_id = ? AND source IN ('anilist', 'mal')",
                )
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            self.db.make_way(since).await;
        }
        for some in not_drawn.chunks(AT_ONCE) {
            let since = std::time::Instant::now();
            let mut tx = self.db.write().await?;
            for id in some {
                sqlx::query(
                    "UPDATE media_items
                        SET kind = CASE kind WHEN 'anime_film' THEN 'film' ELSE 'series' END,
                            sort_title = COALESCE((SELECT t.title FROM titles t
                                                    WHERE t.media_item_id = media_items.id AND t.variant = 'original'
                                                    LIMIT 1), primary_title),
                            updated_at = datetime('now')
                      WHERE id = ?",
                )
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            self.db.make_way(since).await;
        }
        Ok(not_drawn.len())
    }

    /// Every anime with an IMDb id: (IMDb id, title, film or series).
    pub async fn shapes(&self) -> Result<Vec<(String, i64, String)>, DbError> {
        Ok(sqlx::query_as(
            "SELECT x.external_id, m.id, m.kind FROM media_items m
               JOIN external_ids x ON x.media_item_id = m.id AND x.source = 'imdb'
              WHERE m.kind IN ('anime_film', 'anime_series')",
        )
        .fetch_all(self.db.pool())
        .await?)
    }

    /// Titles that are the other of a film and a series: (title, `anime_film` or `anime_series`).
    pub async fn reshape(&self, titles: &[(i64, &str)]) -> Result<(), DbError> {
        for some in titles.chunks(AT_ONCE) {
            let since = std::time::Instant::now();
            let mut tx = self.db.write().await?;
            for (item, kind) in some {
                sqlx::query(
                    "UPDATE media_items SET kind = ?, updated_at = datetime('now') WHERE id = ?",
                )
                .bind(anime_kind(kind))
                .bind(item)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            self.db.make_way(since).await;
        }
        Ok(())
    }

    /// What AniList calls each of `series`: (series, number there), a show's own and every season's.
    pub async fn numbers(&self, series: &[i64]) -> Result<Vec<(i64, i64)>, DbError> {
        let mut out = Vec::new();
        for some in series.chunks(400) {
            let marks = vec!["?"; some.len()].join(",");
            let sql = format!(
                "SELECT media_item_id, CAST(external_id AS INTEGER) FROM external_ids
                  WHERE source = 'anilist' AND media_item_id IN ({marks})
                 UNION
                 SELECT series_id, anilist_id FROM anime_entries WHERE series_id IN ({marks})
                 ORDER BY 1, 2"
            );
            let mut ask = sqlx::query_as::<_, (i64, i64)>(crate::fixed(&sql));
            for id in some.iter().chain(some) {
                ask = ask.bind(id);
            }
            out.extend(ask.fetch_all(self.db.pool()).await?);
        }
        Ok(out)
    }

    /// This title, if AniList might know it and nothing here says so: drawn, not made in another language, and with no
    /// number. `None` otherwise.
    pub async fn unmet(&self, item: i64) -> Result<Option<Unmet>, DbError> {
        let row: Option<(String, Option<i64>, String)> = sqlx::query_as(crate::fixed(format!(
            "SELECT m.primary_title, m.release_year, m.kind FROM media_items m
              WHERE m.id = ? AND m.kind IN ({KINDS}) AND {DRAWN}
                AND COALESCE(m.original_language, 'ja') IN ('ja', 'ko', 'zh')
                AND NOT EXISTS (SELECT 1 FROM external_ids x WHERE x.media_item_id = m.id AND x.source = 'anilist')
                AND NOT EXISTS (SELECT 1 FROM anime_entries a WHERE a.series_id = m.id)"
        )))
        .bind(item)
        .fetch_optional(self.db.pool())
        .await?;
        let Some((title, year, kind)) = row else {
            return Ok(None);
        };
        let names =
            sqlx::query_scalar("SELECT title FROM titles WHERE media_item_id = ? ORDER BY id")
                .bind(item)
                .fetch_all(self.db.pool())
                .await?;
        Ok(Some(Unmet {
            title,
            year,
            kind,
            names,
        }))
    }

    /// AniList knows this title: what it said of it, kept. Not if the number is another title's.
    pub async fn meet(&self, item: i64, said: &ListedAnime) -> Result<bool, DbError> {
        let mut tx = self.db.write().await?;
        let taken: Option<i64> = sqlx::query_scalar(
            "SELECT media_item_id FROM external_ids WHERE source = 'anilist' AND external_id = ?1
             UNION ALL SELECT series_id FROM anime_entries WHERE anilist_id = CAST(?1 AS INTEGER) LIMIT 1",
        )
        .bind(said.anilist.map(|n| n.to_string()))
        .fetch_optional(&mut *tx)
        .await?;
        let kind: Option<String> = sqlx::query_scalar("SELECT kind FROM media_items WHERE id = ?")
            .bind(item)
            .fetch_optional(&mut *tx)
            .await?;
        let (Some(kind), None, Some(_)) = (kind, taken, said.anilist) else {
            return Ok(false);
        };
        call_it_anime(&mut tx, item, &kind, said.language.as_deref()).await?;
        give_number(&mut tx, item, "anilist", said.anilist, &mut HashSet::new()).await?;
        give_number(&mut tx, item, "mal", said.mal, &mut HashSet::new()).await?;
        give_names(&mut tx, item, &said.names).await?;
        tx.commit().await?;
        Ok(true)
    }
}
