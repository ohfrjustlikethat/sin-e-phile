//! Export and import a whole profile as a portable archive (`SPEC.md` Phase 3).
//!
//! WHAT IS IN IT, AND WHY THAT LIST.
//!
//! Only the data that cannot be rebuilt. The catalogue — media items, titles,
//! people, genres — is re-ingestible from public datasets by `tools/ingest`, so
//! putting it in the archive would turn a small file into a several-hundred-
//! megabyte one that goes stale. A user's viewing history exists nowhere else.
//!
//! Items are referenced by their EXTERNAL ids, never by internal row ids. Internal
//! ids are assigned in ingestion order, so the same film is a different number in
//! two installations; an archive keyed on them would restore a history pointing at
//! the wrong films, silently. That is the single most important decision in this
//! module.
//!
//! JSON rather than a binary format or a SQLite file: it is inspectable, it
//! diffs, and a user can see exactly what they are carrying between machines —
//! which matters for §2.4's no-telemetry posture, where "your data is yours" has
//! to be verifiable rather than promised.

use std::path::Path;

use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::archive_reading::{self, ReadingRecord};
use crate::db::{Db, DbError};
use crate::model::IdSource;

/// Bumped when the shape changes. An importer refusing an unknown version is
/// better than one silently dropping fields it does not recognise.
pub const ARCHIVE_VERSION: u32 = 2;

/// Settings that say how this copy's catalogue stands, some of them by its own row numbers. In another installation
/// they are not true: brought there, they had it believe its lists were fetched already.
const OF_THIS_COPY: &[&str] = &[
    "catalogue.",
    "db.",
    "library.reading_folders",
    "meaning.",
    "neighbours.",
    "regions.",
    "works.",
];
/// And of a profile's own: kept by a work's number, and carried with the work instead.
const OF_ITS_WORKS: [&str; 2] = ["reading.look.", "reading.reached."];

fn travels(key: &str) -> bool {
    !OF_THIS_COPY.iter().any(|of| key.starts_with(of))
}

#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("archive: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("archive io: {0}")]
    Io(#[from] std::io::Error),
    #[error("archive json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("archive version {found} is newer than this build understands ({ARCHIVE_VERSION})")]
    UnknownVersion { found: u32 },
    #[error("no profile named {0}")]
    NoSuchProfile(String),
}

/// How an item is named across installations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemRef {
    pub source: String,
    pub external_id: String,
    /// Carried for diagnostics and for a human reading the file. Never used to
    /// match on import — a title match would be a guess.
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WatchRecord {
    pub item: ItemRef,
    pub watched_seconds: i64,
    pub completed: bool,
    pub started_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionRecord {
    pub item: ItemRef,
    pub position_seconds: i64,
    pub duration_seconds: Option<i64>,
    pub audio_language: Option<String>,
    pub subtitle_language: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WatchlistRecord {
    pub item: ItemRef,
    pub reason: Option<String>,
    pub added_at: String,
    /// Version 2 (Phase 20): the person's order, priority and note.
    #[serde(default)]
    pub position: Option<i64>,
    #[serde(default)]
    pub priority: i64,
    #[serde(default)]
    pub note: Option<String>,
}

/// A rating in half stars, with when it was given (version 2: ADR-0056's ratings postdate version 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RatingRecord {
    pub item: ItemRef,
    pub halves: i64,
    pub rated_at: String,
    /// When this app learnt of it, if after it was given (an import or a sync; migration 0042).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learnt_at: Option<String>,
}

/// A show's season rated (ADR-0056).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeasonRatingRecord {
    pub item: ItemRef,
    pub season: i64,
    pub halves: i64,
    pub rated_at: String,
}

/// One title on a named list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListEntryRecord {
    pub item: ItemRef,
    pub position: Option<i64>,
    pub priority: i64,
    pub note: Option<String>,
    pub added_at: Option<String>,
}

/// A named list (Phase 20), by its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListRecord {
    pub name: String,
    pub description: Option<String>,
    pub entries: Vec<ListEntryRecord>,
}

/// A tag on a title.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TagRecord {
    pub item: ItemRef,
    pub tag: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileArchive {
    pub version: u32,
    pub profile_name: String,
    pub exported_at: String,
    pub watch_events: Vec<WatchRecord>,
    pub positions: Vec<PositionRecord>,
    pub watchlist: Vec<WatchlistRecord>,
    pub settings: Vec<(String, String)>,
    /// Version 2 (Phase 20, I58): ratings, season ratings, named lists, tags, and the profile's own settings (never a
    /// secret: keys and PINs are wrapped for this machine alone).
    #[serde(default)]
    pub ratings: Vec<RatingRecord>,
    #[serde(default)]
    pub season_ratings: Vec<SeasonRatingRecord>,
    #[serde(default)]
    pub lists: Vec<ListRecord>,
    #[serde(default)]
    pub tags: Vec<TagRecord>,
    #[serde(default)]
    pub profile_settings: Vec<(String, String)>,
    /// What was read, saved to read and rated of what there is to read (Phase 26).
    #[serde(default)]
    pub reading: Vec<ReadingRecord>,
    /// Items in the source installation that carried no external id at all, and so
    /// could not be referenced portably. Reported rather than dropped in silence —
    /// the user is entitled to know their archive is incomplete and by how much.
    pub unreferenceable_items: Vec<String>,
}

/// What an import did. Returned rather than logged so a UI can show it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportSummary {
    pub watch_events: usize,
    pub positions: usize,
    pub watchlist: usize,
    pub settings: usize,
    pub ratings: usize,
    pub lists: usize,
    pub tags: usize,
    /// Works to read.
    pub reading: usize,
    /// Referenced items this installation's catalogue does not contain. Expected
    /// and harmless — a smaller catalogue, or one ingested at a different date.
    pub unmatched: Vec<ItemRef>,
}

/// What a profile watched, saved or began that has no name outside this copy. It starts from what was touched, which is
/// little: started from the catalogue, it read all 2.7 million titles, in 31 seconds, twice for each daily copy.
const NOT_CARRIED: &str = "SELECT DISTINCT m.primary_title
     FROM (SELECT media_item_id AS id FROM watch_events WHERE profile_id = ?1
           UNION SELECT media_item_id FROM watchlist_items WHERE profile_id = ?1
           UNION SELECT media_item_id FROM playback_positions WHERE profile_id = ?1) touched
     JOIN media_items m ON m.id = touched.id
     WHERE NOT EXISTS (SELECT 1 FROM external_ids e WHERE e.media_item_id = m.id)
       AND m.kind NOT IN ('manga_chapter', 'comic_issue')
     ORDER BY m.primary_title";

pub struct Archiver<'a> {
    db: &'a Db,
}

impl<'a> Archiver<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    pub async fn export(&self, profile_name: &str) -> Result<ProfileArchive, ArchiveError> {
        let profile_id: Option<i64> = sqlx::query_scalar("SELECT id FROM profiles WHERE name = ?")
            .bind(profile_name)
            .fetch_optional(self.db.pool())
            .await?;
        let profile_id =
            profile_id.ok_or_else(|| ArchiveError::NoSuchProfile(profile_name.to_string()))?;

        // Preferred id source in order. IMDb first because it is the only one
        // guaranteed present in the offline catalogue (ADR-0013 made TMDB
        // optional), so an archive stays portable with no API key ever used.
        //
        // Takes its table alias, because the same expression is used in the outer
        // query and inside the correlated subquery. Hard-coding `e.source` made
        // the subquery read the OUTER row inside MIN(), which SQLite rejects
        // outright as "misuse of aggregate".
        fn preference(alias: &str) -> String {
            format!(
                "CASE {alias}.source WHEN 'imdb' THEN 0 WHEN 'tmdb' THEN 1
                      WHEN 'anilist' THEN 2 WHEN 'tvdb' THEN 3 WHEN 'mal' THEN 4
                      ELSE 5 END"
            )
        }
        let outer = preference("e");
        let inner = preference("e2");
        // One external id per item: the most portable one available.
        let best = format!(
            "{outer} = (SELECT MIN({inner}) FROM external_ids e2
                        WHERE e2.media_item_id = m.id)"
        );

        let watch_events = sqlx::query(crate::fixed(format!(
            "SELECT e.source, e.external_id, m.primary_title,
                    w.watched_seconds, w.completed, w.started_at
             FROM watch_events w
             JOIN media_items m ON m.id = w.media_item_id
             JOIN external_ids e ON e.media_item_id = m.id
             WHERE w.profile_id = ?
               AND {best}
             ORDER BY w.started_at"
        )))
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|row| {
            Ok(WatchRecord {
                item: item_ref(&row)?,
                watched_seconds: row.try_get("watched_seconds")?,
                completed: row.try_get::<i64, _>("completed")? != 0,
                started_at: row.try_get("started_at")?,
            })
        })
        .collect::<Result<Vec<_>, ArchiveError>>()?;

        let positions = sqlx::query(crate::fixed(format!(
            "SELECT e.source, e.external_id, m.primary_title,
                    p.position_seconds, p.duration_seconds,
                    p.audio_language, p.subtitle_language
             FROM playback_positions p
             JOIN media_items m ON m.id = p.media_item_id
             JOIN external_ids e ON e.media_item_id = m.id
             WHERE p.profile_id = ?
               AND {best}"
        )))
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|row| {
            Ok(PositionRecord {
                item: item_ref(&row)?,
                position_seconds: row.try_get("position_seconds")?,
                duration_seconds: row.try_get("duration_seconds")?,
                audio_language: row.try_get("audio_language")?,
                subtitle_language: row.try_get("subtitle_language")?,
            })
        })
        .collect::<Result<Vec<_>, ArchiveError>>()?;

        let watchlist = sqlx::query(crate::fixed(format!(
            "SELECT e.source, e.external_id, m.primary_title, w.reason, w.added_at,
                    w.position, w.priority, w.note
             FROM watchlist_items w
             JOIN media_items m ON m.id = w.media_item_id
             JOIN external_ids e ON e.media_item_id = m.id
             WHERE w.profile_id = ?
               AND {best}"
        )))
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|row| {
            Ok(WatchlistRecord {
                item: item_ref(&row)?,
                reason: row.try_get("reason")?,
                added_at: row.try_get("added_at")?,
                position: row.try_get("position")?,
                priority: row.try_get("priority")?,
                note: row.try_get("note")?,
            })
        })
        .collect::<Result<Vec<_>, ArchiveError>>()?;

        let settings: Vec<(String, String)> =
            sqlx::query_as("SELECT key, value FROM settings ORDER BY key")
                .fetch_all(self.db.pool())
                .await?
                .into_iter()
                .filter(|(key, _): &(String, String)| travels(key))
                .collect();

        let ratings = sqlx::query(crate::fixed(format!(
            "SELECT e.source, e.external_id, m.primary_title, r.halves, r.rated_at, r.learnt_at
             FROM ratings r JOIN media_items m ON m.id = r.media_item_id
             JOIN external_ids e ON e.media_item_id = m.id
             WHERE r.profile_id = ? AND {best} ORDER BY r.rated_at"
        )))
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|row| {
            Ok(RatingRecord {
                item: item_ref(&row)?,
                halves: row.try_get("halves")?,
                rated_at: row.try_get("rated_at")?,
                learnt_at: row.try_get("learnt_at")?,
            })
        })
        .collect::<Result<Vec<_>, ArchiveError>>()?;

        let season_ratings = sqlx::query(crate::fixed(format!(
            "SELECT e.source, e.external_id, m.primary_title, r.season, r.halves, r.rated_at
             FROM season_ratings r JOIN media_items m ON m.id = r.series_id
             JOIN external_ids e ON e.media_item_id = m.id
             WHERE r.profile_id = ? AND {best} ORDER BY r.rated_at"
        )))
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|row| {
            Ok(SeasonRatingRecord {
                item: item_ref(&row)?,
                season: row.try_get("season")?,
                halves: row.try_get("halves")?,
                rated_at: row.try_get("rated_at")?,
            })
        })
        .collect::<Result<Vec<_>, ArchiveError>>()?;

        let mut lists = Vec::new();
        let named: Vec<(i64, String, Option<String>)> = sqlx::query_as(
            "SELECT id, name, description FROM collections
             WHERE profile_id = ? AND is_curated = 0 ORDER BY created_at, id",
        )
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?;
        for (list_id, name, description) in named {
            let entries = sqlx::query(crate::fixed(format!(
                "SELECT e.source, e.external_id, m.primary_title, i.position, i.priority, i.note, i.added_at
                 FROM collection_items i JOIN media_items m ON m.id = i.media_item_id
                 JOIN external_ids e ON e.media_item_id = m.id
                 WHERE i.collection_id = ? AND {best} ORDER BY i.position, i.added_at"
            )))
            .bind(list_id)
            .fetch_all(self.db.pool())
            .await?
            .into_iter()
            .map(|row| {
                Ok(ListEntryRecord {
                    item: item_ref(&row)?,
                    position: row.try_get("position")?,
                    priority: row.try_get("priority")?,
                    note: row.try_get("note")?,
                    added_at: row.try_get("added_at")?,
                })
            })
            .collect::<Result<Vec<_>, ArchiveError>>()?;
            lists.push(ListRecord {
                name,
                description,
                entries,
            });
        }

        let tags = sqlx::query(crate::fixed(format!(
            "SELECT e.source, e.external_id, m.primary_title, t.tag
             FROM title_tags t JOIN media_items m ON m.id = t.media_item_id
             JOIN external_ids e ON e.media_item_id = m.id
             WHERE t.profile_id = ? AND {best} ORDER BY t.tag"
        )))
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|row| {
            Ok(TagRecord {
                item: item_ref(&row)?,
                tag: row.try_get("tag")?,
            })
        })
        .collect::<Result<Vec<_>, ArchiveError>>()?;

        let profile_settings: Vec<(String, String)> = sqlx::query_as(
            "SELECT key, CAST(value AS TEXT) FROM profile_settings
             WHERE profile_id = ? AND is_secret = 0 ORDER BY key",
        )
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .filter(|(key, _): &(String, String)| !OF_ITS_WORKS.iter().any(|of| key.starts_with(of)))
        .collect();

        // Anything the user cared about that cannot be carried. Honest reporting
        // rather than a silently short file.
        let unreferenceable_items: Vec<String> = sqlx::query_scalar(NOT_CARRIED)
            .bind(profile_id)
            .fetch_all(self.db.pool())
            .await?;

        Ok(ProfileArchive {
            version: ARCHIVE_VERSION,
            profile_name: profile_name.to_string(),
            exported_at: now(),
            watch_events,
            positions,
            watchlist,
            settings,
            ratings,
            season_ratings,
            lists,
            tags,
            profile_settings,
            reading: archive_reading::export(self.db, profile_id).await?,
            unreferenceable_items,
        })
    }

    pub async fn export_to_file(
        &self,
        profile_name: &str,
        path: &Path,
    ) -> Result<ProfileArchive, ArchiveError> {
        let archive = self.export(profile_name).await?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(&archive)?)?;
        Ok(archive)
    }

    /// Restore into `profile_id`, matching items by external id.
    ///
    /// Idempotent: importing the same archive twice does not double a watch
    /// history, because a re-import is a normal thing for a user to do after a
    /// failed one and losing the difference is worse than skipping a duplicate.
    pub async fn import(
        &self,
        profile_id: i64,
        archive: &ProfileArchive,
    ) -> Result<ImportSummary, ArchiveError> {
        if archive.version > ARCHIVE_VERSION {
            return Err(ArchiveError::UnknownVersion {
                found: archive.version,
            });
        }

        let mut summary = ImportSummary::default();
        let mut tx = self.db.write().await?;

        for record in &archive.watch_events {
            let Some(id) = resolve(&mut tx, &record.item).await? else {
                summary.unmatched.push(record.item.clone());
                continue;
            };
            // Keyed on (profile, item, started_at): the same event re-imported is
            // the same row, a genuinely repeated viewing is a different timestamp.
            let existing: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM watch_events
                 WHERE profile_id = ? AND media_item_id = ? AND started_at = ?",
            )
            .bind(profile_id)
            .bind(id)
            .bind(&record.started_at)
            .fetch_optional(&mut *tx)
            .await?;
            if existing.is_some() {
                continue;
            }

            sqlx::query(
                "INSERT INTO watch_events
                     (profile_id, media_item_id, watched_seconds, completed, started_at)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(profile_id)
            .bind(id)
            .bind(record.watched_seconds)
            .bind(i64::from(record.completed))
            .bind(&record.started_at)
            .execute(&mut *tx)
            .await?;
            summary.watch_events += 1;
        }

        for record in &archive.positions {
            let Some(id) = resolve(&mut tx, &record.item).await? else {
                summary.unmatched.push(record.item.clone());
                continue;
            };
            sqlx::query(
                "INSERT INTO playback_positions
                     (profile_id, media_item_id, position_seconds, duration_seconds,
                      audio_language, subtitle_language)
                 VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (profile_id, media_item_id) DO UPDATE
                     SET position_seconds = MAX(position_seconds, excluded.position_seconds)",
            )
            .bind(profile_id)
            .bind(id)
            .bind(record.position_seconds)
            .bind(record.duration_seconds)
            .bind(&record.audio_language)
            .bind(&record.subtitle_language)
            .execute(&mut *tx)
            .await?;
            summary.positions += 1;
        }

        for record in &archive.watchlist {
            let Some(id) = resolve(&mut tx, &record.item).await? else {
                summary.unmatched.push(record.item.clone());
                continue;
            };
            sqlx::query(
                "INSERT INTO watchlist_items (profile_id, media_item_id, reason, added_at, position, priority, note)
                 VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
            )
            .bind(profile_id)
            .bind(id)
            .bind(&record.reason)
            .bind(&record.added_at)
            .bind(record.position)
            .bind(record.priority.clamp(0, 3))
            .bind(&record.note)
            .execute(&mut *tx)
            .await?;
            summary.watchlist += 1;
        }

        for (key, value) in archive.settings.iter().filter(|(key, _)| travels(key)) {
            sqlx::query(
                "INSERT INTO settings (key, value) VALUES (?, ?)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            )
            .bind(key)
            .bind(value)
            .execute(&mut *tx)
            .await?;
            summary.settings += 1;
        }

        // Version 2: ratings (the newer of two kept), season ratings, named lists by name, tags, profile settings
        // (what the profile already has is kept: a restore adds, it never overwrites a choice made since).
        for record in &archive.ratings {
            let Some(id) = resolve(&mut tx, &record.item).await? else {
                summary.unmatched.push(record.item.clone());
                continue;
            };
            sqlx::query(
                "INSERT INTO ratings (profile_id, media_item_id, halves, rated_at, learnt_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (profile_id, media_item_id) DO UPDATE
                   SET halves = excluded.halves, rated_at = excluded.rated_at, learnt_at = excluded.learnt_at
                   WHERE excluded.rated_at > ratings.rated_at",
            )
            .bind(profile_id)
            .bind(id)
            .bind(record.halves.clamp(1, 10))
            .bind(&record.rated_at)
            .bind(&record.learnt_at)
            .execute(&mut *tx)
            .await?;
            summary.ratings += 1;
        }
        for record in &archive.season_ratings {
            let Some(id) = resolve(&mut tx, &record.item).await? else {
                summary.unmatched.push(record.item.clone());
                continue;
            };
            sqlx::query(
                "INSERT INTO season_ratings (profile_id, series_id, season, halves, rated_at) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (profile_id, series_id, season) DO UPDATE
                   SET halves = excluded.halves, rated_at = excluded.rated_at
                   WHERE excluded.rated_at > season_ratings.rated_at",
            )
            .bind(profile_id)
            .bind(id)
            .bind(record.season)
            .bind(record.halves.clamp(1, 10))
            .bind(&record.rated_at)
            .execute(&mut *tx)
            .await?;
            summary.ratings += 1;
        }
        for list in &archive.lists {
            let existing: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM collections WHERE profile_id = ? AND is_curated = 0 AND name = ? COLLATE NOCASE LIMIT 1",
            )
            .bind(profile_id)
            .bind(&list.name)
            .fetch_optional(&mut *tx)
            .await?;
            let list_id = match existing {
                Some(id) => id,
                None => sqlx::query(
                    "INSERT INTO collections (profile_id, name, description, is_curated) VALUES (?, ?, ?, 0)",
                )
                .bind(profile_id)
                .bind(&list.name)
                .bind(&list.description)
                .execute(&mut *tx)
                .await?
                .last_insert_rowid(),
            };
            for entry in &list.entries {
                let Some(id) = resolve(&mut tx, &entry.item).await? else {
                    summary.unmatched.push(entry.item.clone());
                    continue;
                };
                sqlx::query(
                    "INSERT INTO collection_items (collection_id, media_item_id, position, priority, note, added_at)
                     VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
                )
                .bind(list_id)
                .bind(id)
                .bind(entry.position)
                .bind(entry.priority.clamp(0, 3))
                .bind(&entry.note)
                .bind(&entry.added_at)
                .execute(&mut *tx)
                .await?;
            }
            summary.lists += 1;
        }
        for record in &archive.tags {
            let Some(id) = resolve(&mut tx, &record.item).await? else {
                summary.unmatched.push(record.item.clone());
                continue;
            };
            sqlx::query("INSERT INTO title_tags (profile_id, media_item_id, tag) VALUES (?, ?, ?) ON CONFLICT DO NOTHING")
                .bind(profile_id)
                .bind(id)
                .bind(&record.tag)
                .execute(&mut *tx)
                .await?;
            summary.tags += 1;
        }
        for (key, value) in &archive.profile_settings {
            sqlx::query(
                "INSERT INTO profile_settings (profile_id, key, value, is_secret, updated_at)
                 VALUES (?, ?, ?, 0, datetime('now')) ON CONFLICT (profile_id, key) DO NOTHING",
            )
            .bind(profile_id)
            .bind(key)
            .bind(value)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        for record in &archive.reading {
            archive_reading::import(self.db, profile_id, record).await?;
            summary.reading += 1;
        }
        Ok(summary)
    }

    pub async fn import_from_file(
        &self,
        profile_id: i64,
        path: &Path,
    ) -> Result<ImportSummary, ArchiveError> {
        let archive: ProfileArchive = serde_json::from_slice(&std::fs::read(path)?)?;
        self.import(profile_id, &archive).await
    }
}

/// External id to internal id, in THIS installation. Returns `None` when the
/// catalogue does not have the item — never a guess.
async fn resolve(
    tx: &mut sqlx::SqliteConnection,
    item: &ItemRef,
) -> Result<Option<i64>, ArchiveError> {
    Ok(sqlx::query_scalar(
        "SELECT media_item_id FROM external_ids WHERE source = ? AND external_id = ?",
    )
    .bind(&item.source)
    .bind(&item.external_id)
    .fetch_optional(&mut *tx)
    .await?)
}

fn item_ref(row: &sqlx::sqlite::SqliteRow) -> Result<ItemRef, ArchiveError> {
    Ok(ItemRef {
        source: row.try_get("source")?,
        external_id: row.try_get("external_id")?,
        title: row.try_get("primary_title")?,
    })
}

fn now() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| String::from("unknown"))
}

/// Convenience: the sources an archive prefers, in order.
pub fn preferred_sources() -> [IdSource; 5] {
    [
        IdSource::Imdb,
        IdSource::Tmdb,
        IdSource::Anilist,
        IdSource::Tvdb,
        IdSource::Mal,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn what_cannot_be_carried_is_found_without_reading_the_catalogue() {
        let db = Db::in_memory().await.unwrap();
        let plan: Vec<(i64, i64, i64, String)> =
            sqlx::query_as(crate::fixed(format!("EXPLAIN QUERY PLAN {NOT_CARRIED}")))
                .bind(1_i64)
                .fetch_all(db.pool())
                .await
                .unwrap();
        let steps: Vec<&str> = plan.iter().map(|(.., step)| step.as_str()).collect();
        assert!(
            steps
                .iter()
                .any(|s| s.starts_with("SEARCH m USING INTEGER PRIMARY KEY")),
            "{steps:?}"
        );
        assert!(!steps.iter().any(|s| s.starts_with("SCAN m")), "{steps:?}");
    }
}
