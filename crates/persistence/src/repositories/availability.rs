//! What this install's sources offered for a title, and when (Phase 20, 20.2, migration 0039): the facts behind the
//! lists' Available now, Hard to find and Newly available (`docs/specs/smart-views.md`).

use std::collections::HashMap;

use sqlx::Row;

use crate::db::{Db, DbError};

/// The sources' last answer about one title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub streams: i64,
    pub checked_at: String,
    pub became_available_at: Option<String>,
}

pub struct AvailabilityRepository<'a> {
    db: &'a Db,
}

impl<'a> AvailabilityRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    /// Record an answer: `streams` copies offered at `checked_at`. A title found after a check that found none becomes
    /// newly available then; found none, it is no longer; found again, it keeps when it became so. A title's first
    /// answer is never "newly available": nothing says it was missing before.
    pub async fn record(
        &self,
        media_item_id: i64,
        streams: i64,
        checked_at: &str,
    ) -> Result<(), DbError> {
        // SQLite's SET reads the row as it was, so `title_availability.streams` is the previous answer.
        sqlx::query(
            "INSERT INTO title_availability (media_item_id, streams, checked_at, became_available_at)
             VALUES (?1, ?2, ?3, NULL)
             ON CONFLICT (media_item_id) DO UPDATE SET
                 became_available_at = CASE
                     WHEN excluded.streams = 0 THEN NULL
                     WHEN title_availability.streams = 0 THEN excluded.checked_at
                     ELSE title_availability.became_available_at END,
                 streams = excluded.streams,
                 checked_at = excluded.checked_at",
        )
        .bind(media_item_id)
        .bind(streams.max(0))
        .bind(checked_at)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// The last answers about these titles; a title never asked is absent.
    pub async fn of(&self, media_item_ids: &[i64]) -> Result<HashMap<i64, Answer>, DbError> {
        let mut out = HashMap::new();
        for chunk in media_item_ids.chunks(500) {
            let marks = vec!["?"; chunk.len()].join(",");
            let sql = format!(
                "SELECT media_item_id, streams, checked_at, became_available_at FROM title_availability
                 WHERE media_item_id IN ({marks})"
            );
            let mut q = sqlx::query(crate::fixed(&sql));
            for id in chunk {
                q = q.bind(id);
            }
            for r in q.fetch_all(self.db.pool()).await? {
                out.insert(
                    r.get("media_item_id"),
                    Answer {
                        streams: r.get("streams"),
                        checked_at: r.get("checked_at"),
                        became_available_at: r.get("became_available_at"),
                    },
                );
            }
        }
        Ok(out)
    }

    /// Up to `limit` titles on any profile's lists that were never asked, or not since `older_than`: the never asked
    /// first, then the oldest answer first. The daily check asks these.
    pub async fn due(&self, older_than: &str, limit: i64) -> Result<Vec<i64>, DbError> {
        let rows = sqlx::query(
            "SELECT l.id FROM (
                 SELECT media_item_id AS id FROM watchlist_items
                 UNION
                 SELECT i.media_item_id FROM collection_items i
                   JOIN collections c ON c.id = i.collection_id AND c.is_curated = 0
             ) l
             LEFT JOIN title_availability a ON a.media_item_id = l.id
             WHERE a.checked_at IS NULL OR a.checked_at < ?
             ORDER BY a.checked_at IS NOT NULL, a.checked_at, l.id
             LIMIT ?",
        )
        .bind(older_than)
        .bind(limit)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows.into_iter().map(|r| r.get("id")).collect())
    }

    /// Titles on this profile's lists (the Watchlist and its named lists) that became available at or after `since`,
    /// the newest first: Home's "Now available from your lists".
    pub async fn newly_listed(&self, profile_id: i64, since: &str) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT a.media_item_id FROM title_availability a
             WHERE a.became_available_at >= ?2
               AND (a.media_item_id IN (SELECT media_item_id FROM watchlist_items WHERE profile_id = ?1)
                 OR a.media_item_id IN (SELECT i.media_item_id FROM collection_items i
                                          JOIN collections c ON c.id = i.collection_id
                                         WHERE c.profile_id = ?1 AND c.is_curated = 0))
             ORDER BY a.became_available_at DESC, a.media_item_id",
        )
        .bind(profile_id)
        .bind(since)
        .fetch_all(self.db.pool())
        .await?)
    }
}
