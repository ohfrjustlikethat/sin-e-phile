//! What a person reads, in their archive (Phase 26).
//!
//! A work has no id that every installation shares, as a film has IMDb's. Its article is one: the list of works is
//! keyed by it. One that only its owner's own files tell of is known by its title and form, which is how their files
//! would find it again. A part of either is known by its number.
//!
//! A new installation may be given this before it has a list of works, or the files. Then the work is made here, and
//! both find it: nothing read is lost for having been brought early.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::db::{Db, DbError};
use crate::model::Form;
use crate::repositories::works::{keyword, Numbers, READ};
use crate::repositories::{NewWork, WorkRepository};

/// How a profile keeps the way one work is shown: this, and the work's number here.
const LOOK: &str = "reading.look.";
/// And how far a list kept elsewhere said it is in one.
const REACHED: &str = "reading.reached.";

/// A work, and what one profile did with it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadingRecord {
    pub title: String,
    /// [`Form::keyword`].
    pub form: String,
    pub article: Option<String>,
    /// Saved to read: when, and what was noted.
    pub saved: Option<(String, Option<String>)>,
    /// Half stars, and when they were given.
    pub rating: Option<(i64, String)>,
    pub lists: Vec<String>,
    pub tags: Vec<String>,
    /// How its pages are shown.
    pub look: Option<String>,
    pub reached: Option<String>,
    pub parts: Vec<PartRecord>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartRecord {
    pub key: String,
    pub name: String,
    pub place: Option<PlaceRecord>,
    pub read: Vec<ReadRecord>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlaceRecord {
    pub at: i64,
    pub of: Option<i64>,
    pub read_at: String,
}

/// One time it was read.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadRecord {
    pub started_at: String,
    pub seconds: i64,
    pub finished: bool,
}

/// Every work a profile read, rated, saved, listed or tagged.
pub async fn export(db: &Db, profile: i64) -> Result<Vec<ReadingRecord>, DbError> {
    let met = |of: &str| {
        format!(
            "EXISTS (SELECT 1 FROM ratings x WHERE x.profile_id = ?1 AND x.media_item_id = {of})
             OR EXISTS (SELECT 1 FROM watchlist_items x WHERE x.profile_id = ?1 AND x.media_item_id = {of})
             OR EXISTS (SELECT 1 FROM title_tags x WHERE x.profile_id = ?1 AND x.media_item_id = {of})
             OR EXISTS (SELECT 1 FROM collection_items x JOIN collections c ON c.id = x.collection_id
                         WHERE c.profile_id = ?1 AND c.is_curated = 0 AND x.media_item_id = {of})
             OR EXISTS (SELECT 1 FROM watch_events x WHERE x.profile_id = ?1 AND x.media_item_id = {of})
             OR EXISTS (SELECT 1 FROM playback_positions x WHERE x.profile_id = ?1 AND x.media_item_id = {of})"
        )
    };
    let works: Vec<(i64, String, Option<String>, Option<String>)> =
        sqlx::query_as(crate::fixed(format!(
            "SELECT m.id, m.primary_title, {}, w.article
               FROM media_items m JOIN series s ON s.media_item_id = m.id
               LEFT JOIN wikipedia_article w ON w.media_item_id = m.id
              WHERE m.kind IN ({READ}) AND ({} OR EXISTS (
                    SELECT 1 FROM episodes e WHERE e.series_id = m.id AND ({})))
              ORDER BY m.primary_title, m.id",
            keyword("form"),
            met("m.id"),
            met("e.media_item_id"),
        )))
        .bind(profile)
        .fetch_all(db.pool())
        .await?;
    let mut out = Vec::with_capacity(works.len());
    for (id, title, form, article) in works {
        out.push(ReadingRecord {
            title,
            form: form.unwrap_or_default(),
            article,
            saved: sqlx::query_as(
                "SELECT added_at, note FROM watchlist_items WHERE profile_id = ? AND media_item_id = ?",
            )
            .bind(profile)
            .bind(id)
            .fetch_optional(db.pool())
            .await?,
            rating: sqlx::query_as(
                "SELECT halves, rated_at FROM ratings WHERE profile_id = ? AND media_item_id = ?",
            )
            .bind(profile)
            .bind(id)
            .fetch_optional(db.pool())
            .await?,
            lists: sqlx::query_scalar(
                "SELECT c.name FROM collections c JOIN collection_items i ON i.collection_id = c.id
                  WHERE c.profile_id = ? AND c.is_curated = 0 AND i.media_item_id = ? ORDER BY c.name",
            )
            .bind(profile)
            .bind(id)
            .fetch_all(db.pool())
            .await?,
            tags: sqlx::query_scalar(
                "SELECT tag FROM title_tags WHERE profile_id = ? AND media_item_id = ? ORDER BY tag",
            )
            .bind(profile)
            .bind(id)
            .fetch_all(db.pool())
            .await?,
            look: kept(db, profile, format!("{LOOK}{id}")).await?,
            reached: kept(db, profile, format!("{REACHED}{id}")).await?,
            parts: parts(db, profile, id).await?,
        });
    }
    Ok(out)
}

/// What a profile keeps under a key.
async fn kept(db: &Db, profile: i64, key: String) -> Result<Option<String>, DbError> {
    let sql = "SELECT CAST(value AS TEXT) FROM profile_settings WHERE profile_id = ? AND key = ?";
    let query = sqlx::query_scalar(sql).bind(profile).bind(key);
    Ok(query.fetch_optional(db.pool()).await?)
}

/// The parts of a work a profile was in.
async fn parts(db: &Db, profile: i64, work: i64) -> Result<Vec<PartRecord>, DbError> {
    let mut read: HashMap<i64, Vec<ReadRecord>> = HashMap::new();
    let events: Vec<(i64, String, i64, bool)> = sqlx::query_as(
        "SELECT w.media_item_id, w.started_at, w.watched_seconds, w.completed
           FROM watch_events w JOIN episodes e ON e.media_item_id = w.media_item_id
          WHERE w.profile_id = ? AND e.series_id = ? ORDER BY w.started_at",
    )
    .bind(profile)
    .bind(work)
    .fetch_all(db.pool())
    .await?;
    for (part, started_at, seconds, finished) in events {
        read.entry(part).or_default().push(ReadRecord {
            started_at,
            seconds,
            finished,
        });
    }
    type Row = (
        i64,
        String,
        String,
        Option<i64>,
        Option<i64>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT m.id, COALESCE(m.sort_title, ''), m.primary_title,
                p.position_seconds, p.duration_seconds, p.updated_at
           FROM episodes e JOIN media_items m ON m.id = e.media_item_id
           LEFT JOIN playback_positions p ON p.profile_id = ? AND p.media_item_id = m.id
          WHERE e.series_id = ? ORDER BY m.sort_title, m.id",
    )
    .bind(profile)
    .bind(work)
    .fetch_all(db.pool())
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, key, name, at, of, read_at)| PartRecord {
            key,
            name,
            place: at.map(|at| PlaceRecord {
                at,
                of,
                read_at: read_at.unwrap_or_default(),
            }),
            read: read.remove(&id).unwrap_or_default(),
        })
        .filter(|p| p.place.is_some() || !p.read.is_empty())
        .collect())
}

/// The work a record is of, made if it is not here.
async fn work_here(db: &Db, record: &ReadingRecord) -> Result<i64, DbError> {
    let form = Form::of(&record.form).unwrap_or(Form::Book);
    let found: Option<i64> = match &record.article {
        Some(article) => {
            sqlx::query_scalar(crate::fixed(format!(
                "SELECT m.id FROM wikipedia_article w JOIN media_items m ON m.id = w.media_item_id
                  WHERE w.article = ? AND m.kind IN ({READ}) LIMIT 1"
            )))
            .bind(article)
            .fetch_optional(db.pool())
            .await?
        }
        None => {
            sqlx::query_scalar(crate::fixed(format!(
                "SELECT m.id FROM media_items m JOIN series s ON s.media_item_id = m.id
                  WHERE m.kind IN ({READ}) AND m.primary_title = ?1 COLLATE NOCASE AND {} = ?2
                    AND NOT EXISTS (SELECT 1 FROM wikipedia_article w WHERE w.media_item_id = m.id)
                  ORDER BY m.id LIMIT 1",
                keyword("form")
            )))
            .bind(&record.title)
            .bind(form.keyword())
            .fetch_optional(db.pool())
            .await?
        }
    };
    if let Some(id) = found {
        return Ok(id);
    }
    let new = NewWork {
        article: record.article.clone(),
        ..NewWork::named(form, &record.title)
    };
    let made = WorkRepository::new(db).add(&[new]).await?;
    made.first()
        .copied()
        .ok_or_else(|| DbError::Invalid(format!("{} could not be added", record.title)))
}

/// Put one work's reading back. What was read since is kept: the further place, the newer rating.
pub async fn import(db: &Db, profile: i64, record: &ReadingRecord) -> Result<(), DbError> {
    let work = work_here(db, record).await?;
    let mut parts = Vec::with_capacity(record.parts.len());
    for part in &record.parts {
        let id = WorkRepository::new(db)
            .part(work, Numbers::of(&part.key), &part.name)
            .await?;
        parts.push((id, part));
    }
    let mut tx = db.write().await?;
    for (id, part) in parts {
        for read in &part.read {
            sqlx::query(
                "INSERT INTO watch_events (profile_id, media_item_id, watched_seconds, completed, started_at)
                 SELECT ?1, ?2, ?3, ?4, ?5 WHERE NOT EXISTS (SELECT 1 FROM watch_events
                    WHERE profile_id = ?1 AND media_item_id = ?2 AND started_at = ?5)",
            )
            .bind(profile)
            .bind(id)
            .bind(read.seconds)
            .bind(i64::from(read.finished))
            .bind(&read.started_at)
            .execute(&mut *tx)
            .await?;
        }
        if let Some(place) = &part.place {
            sqlx::query(
                "INSERT INTO playback_positions
                     (profile_id, media_item_id, position_seconds, duration_seconds, updated_at)
                 VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT (profile_id, media_item_id) DO UPDATE
                     SET position_seconds = MAX(position_seconds, excluded.position_seconds)",
            )
            .bind(profile)
            .bind(id)
            .bind(place.at)
            .bind(place.of)
            .bind(&place.read_at)
            .execute(&mut *tx)
            .await?;
        }
    }
    if let Some((halves, rated_at)) = &record.rating {
        sqlx::query(
            "INSERT INTO ratings (profile_id, media_item_id, halves, rated_at) VALUES (?, ?, ?, ?)
             ON CONFLICT (profile_id, media_item_id) DO UPDATE
               SET halves = excluded.halves, rated_at = excluded.rated_at
               WHERE excluded.rated_at > ratings.rated_at",
        )
        .bind(profile)
        .bind(work)
        .bind((*halves).clamp(1, 10))
        .bind(rated_at)
        .execute(&mut *tx)
        .await?;
    }
    if let Some((added_at, note)) = &record.saved {
        sqlx::query(
            "INSERT INTO watchlist_items (profile_id, media_item_id, added_at, note)
             VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING",
        )
        .bind(profile)
        .bind(work)
        .bind(added_at)
        .bind(note)
        .execute(&mut *tx)
        .await?;
    }
    // The lists themselves are there already: those of the archive are made before this.
    for list in &record.lists {
        sqlx::query(
            "INSERT INTO collection_items (collection_id, media_item_id)
             SELECT id, ?3 FROM collections WHERE profile_id = ?1 AND is_curated = 0 AND name = ?2 COLLATE NOCASE
             LIMIT 1 ON CONFLICT DO NOTHING",
        )
        .bind(profile)
        .bind(list)
        .bind(work)
        .execute(&mut *tx)
        .await?;
    }
    for tag in &record.tags {
        sqlx::query("INSERT INTO title_tags (profile_id, media_item_id, tag) VALUES (?, ?, ?) ON CONFLICT DO NOTHING")
            .bind(profile)
            .bind(work)
            .bind(tag)
            .execute(&mut *tx)
            .await?;
    }
    for (key, value) in [(LOOK, &record.look), (REACHED, &record.reached)] {
        let Some(value) = value else { continue };
        sqlx::query(
            "INSERT INTO profile_settings (profile_id, key, value, is_secret, updated_at)
             VALUES (?, ?, ?, 0, datetime('now')) ON CONFLICT (profile_id, key) DO NOTHING",
        )
        .bind(profile)
        .bind(format!("{key}{work}"))
        .bind(value)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
