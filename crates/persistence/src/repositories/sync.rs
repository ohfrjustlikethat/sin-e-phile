//! Two-way sync's own records (Phase 20, 20.4, migration 0040; docs/specs/sync.md): what has been synced item by item
//! (links), writes waiting for the service (the queue), ratings both sides changed (conflicts), what the service had
//! that the catalogue could not place (unmatched), and each profile's last run (state). One service today, Trakt;
//! every method names it.

use sqlx::Row;

use crate::db::{Db, DbError};

/// What a link or a queued write is about.
pub const KINDS: [&str; 4] = ["watch", "rating", "watchlist", "collection"];

/// One item synced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub media_item_id: i64,
    /// A watch's start; empty for the other kinds.
    pub local_at: String,
    pub remote_id: String,
    pub remote_at: Option<String>,
    pub synced_at: String,
}

/// A write waiting for the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued {
    pub id: i64,
    pub op: String,
    pub media_item_id: i64,
    pub at: String,
    pub value: Option<i64>,
    pub remote_id: Option<String>,
    pub attempts: i64,
    pub last_error: Option<String>,
}

/// A rating both sides changed: the one kept and the other, offered back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub id: i64,
    pub kind: String,
    pub media_item_id: i64,
    pub kept: String,
    pub other: String,
    pub other_at: String,
    /// "here" or "service": where the value not kept came from.
    pub other_side: String,
    pub found_at: String,
}

/// Something the service had that the catalogue could not place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unplaced {
    pub kind: String,
    pub remote_key: String,
    pub title: String,
    pub year: Option<i64>,
    pub payload: String,
    pub seen_at: String,
}

/// A profile's last sync.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncState {
    pub activities: Option<String>,
    pub synced_at: Option<String>,
    pub moved: Option<String>,
    pub last_error: Option<String>,
}

pub struct SyncRepository<'a> {
    db: &'a Db,
}

impl<'a> SyncRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    /// Every link of one kind for a profile.
    pub async fn links(
        &self,
        profile_id: i64,
        service: &str,
        kind: &str,
    ) -> Result<Vec<Link>, DbError> {
        let rows = sqlx::query(
            "SELECT media_item_id, local_at, remote_id, remote_at, synced_at FROM sync_links
             WHERE profile_id = ? AND service = ? AND kind = ? ORDER BY media_item_id, local_at",
        )
        .bind(profile_id)
        .bind(service)
        .bind(kind)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Link {
                media_item_id: r.get("media_item_id"),
                local_at: r.get("local_at"),
                remote_id: r.get("remote_id"),
                remote_at: r.get("remote_at"),
                synced_at: r.get("synced_at"),
            })
            .collect())
    }

    /// Record an item synced, or say it again (a later sync, a remote id learnt).
    #[allow(clippy::too_many_arguments)]
    pub async fn link(
        &self,
        profile_id: i64,
        service: &str,
        kind: &str,
        media_item_id: i64,
        local_at: &str,
        remote_id: &str,
        remote_at: Option<&str>,
        synced_at: &str,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO sync_links (profile_id, service, kind, media_item_id, local_at, remote_id, remote_at, synced_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (profile_id, service, kind, media_item_id, local_at) DO UPDATE SET
                 remote_id = CASE WHEN excluded.remote_id = '' THEN sync_links.remote_id ELSE excluded.remote_id END,
                 remote_at = COALESCE(excluded.remote_at, sync_links.remote_at),
                 synced_at = excluded.synced_at",
        )
        .bind(profile_id)
        .bind(service)
        .bind(kind)
        .bind(media_item_id)
        .bind(local_at)
        .bind(remote_id)
        .bind(remote_at)
        .bind(synced_at)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Forget an item synced (it was removed on both sides). Whether there was a link.
    pub async fn unlink(
        &self,
        profile_id: i64,
        service: &str,
        kind: &str,
        media_item_id: i64,
        local_at: &str,
    ) -> Result<bool, DbError> {
        let gone = sqlx::query(
            "DELETE FROM sync_links
             WHERE profile_id = ? AND service = ? AND kind = ? AND media_item_id = ? AND local_at = ?",
        )
        .bind(profile_id)
        .bind(service)
        .bind(kind)
        .bind(media_item_id)
        .bind(local_at)
        .execute(self.db.pool())
        .await?
        .rows_affected();
        Ok(gone == 1)
    }

    /// Queue a write for the service. The same write queued twice is one (rule 6). Whether it was new.
    #[allow(clippy::too_many_arguments)]
    pub async fn enqueue(
        &self,
        profile_id: i64,
        service: &str,
        op: &str,
        media_item_id: i64,
        at: &str,
        value: Option<i64>,
        remote_id: Option<&str>,
    ) -> Result<bool, DbError> {
        let added = sqlx::query(
            "INSERT INTO sync_queue (profile_id, service, op, media_item_id, at, value, remote_id)
             VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
        )
        .bind(profile_id)
        .bind(service)
        .bind(op)
        .bind(media_item_id)
        .bind(at)
        .bind(value)
        .bind(remote_id)
        .execute(self.db.pool())
        .await?
        .rows_affected();
        Ok(added == 1)
    }

    /// The writes waiting, oldest first.
    pub async fn queue(&self, profile_id: i64, service: &str) -> Result<Vec<Queued>, DbError> {
        let rows = sqlx::query(
            "SELECT id, op, media_item_id, at, value, remote_id, attempts, last_error FROM sync_queue
             WHERE profile_id = ? AND service = ? ORDER BY id",
        )
        .bind(profile_id)
        .bind(service)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Queued {
                id: r.get("id"),
                op: r.get("op"),
                media_item_id: r.get("media_item_id"),
                at: r.get("at"),
                value: r.get("value"),
                remote_id: r.get("remote_id"),
                attempts: r.get("attempts"),
                last_error: r.get("last_error"),
            })
            .collect())
    }

    /// A write the service accepted: off the queue.
    pub async fn dequeue(&self, id: i64) -> Result<(), DbError> {
        sqlx::query("DELETE FROM sync_queue WHERE id = ?")
            .bind(id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    /// A write that did not go: it stays, one attempt more, with why.
    pub async fn queue_failed(&self, id: i64, error: &str) -> Result<(), DbError> {
        sqlx::query("UPDATE sync_queue SET attempts = attempts + 1, last_error = ? WHERE id = ?")
            .bind(error)
            .bind(id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    /// Keep the value not kept when both sides changed a rating (rule 4).
    #[allow(clippy::too_many_arguments)]
    pub async fn add_conflict(
        &self,
        profile_id: i64,
        service: &str,
        kind: &str,
        media_item_id: i64,
        kept: &str,
        other: &str,
        other_at: &str,
        other_side: &str,
        found_at: &str,
    ) -> Result<i64, DbError> {
        Ok(sqlx::query(
            "INSERT INTO sync_conflicts (profile_id, service, kind, media_item_id, kept, other, other_at, other_side, found_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(profile_id)
        .bind(service)
        .bind(kind)
        .bind(media_item_id)
        .bind(kept)
        .bind(other)
        .bind(other_at)
        .bind(other_side)
        .bind(found_at)
        .execute(self.db.pool())
        .await?
        .last_insert_rowid())
    }

    /// The conflicts not yet settled, newest first.
    pub async fn conflicts(
        &self,
        profile_id: i64,
        service: &str,
    ) -> Result<Vec<Conflict>, DbError> {
        let rows = sqlx::query(
            "SELECT id, kind, media_item_id, kept, other, other_at, other_side, found_at FROM sync_conflicts
             WHERE profile_id = ? AND service = ? AND resolved = 0 ORDER BY found_at DESC, id DESC",
        )
        .bind(profile_id)
        .bind(service)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Conflict {
                id: r.get("id"),
                kind: r.get("kind"),
                media_item_id: r.get("media_item_id"),
                kept: r.get("kept"),
                other: r.get("other"),
                other_at: r.get("other_at"),
                other_side: r.get("other_side"),
                found_at: r.get("found_at"),
            })
            .collect())
    }

    /// One conflict, by id, for this profile; settled or not.
    pub async fn conflict(&self, profile_id: i64, id: i64) -> Result<Option<Conflict>, DbError> {
        let row = sqlx::query(
            "SELECT id, kind, media_item_id, kept, other, other_at, other_side, found_at FROM sync_conflicts
             WHERE profile_id = ? AND id = ?",
        )
        .bind(profile_id)
        .bind(id)
        .fetch_optional(self.db.pool())
        .await?;
        Ok(row.map(|r| Conflict {
            id: r.get("id"),
            kind: r.get("kind"),
            media_item_id: r.get("media_item_id"),
            kept: r.get("kept"),
            other: r.get("other"),
            other_at: r.get("other_at"),
            other_side: r.get("other_side"),
            found_at: r.get("found_at"),
        }))
    }

    /// Settle a conflict (the person chose, or the newer stands). Whether it was this profile's and open.
    pub async fn resolve_conflict(&self, profile_id: i64, id: i64) -> Result<bool, DbError> {
        let done = sqlx::query("UPDATE sync_conflicts SET resolved = 1 WHERE profile_id = ? AND id = ? AND resolved = 0")
            .bind(profile_id)
            .bind(id)
            .execute(self.db.pool())
            .await?
            .rows_affected();
        Ok(done == 1)
    }

    /// Keep something the service had that the catalogue could not place (rule 5); seen again, it is said again.
    #[allow(clippy::too_many_arguments)]
    pub async fn put_unplaced(
        &self,
        profile_id: i64,
        service: &str,
        kind: &str,
        remote_key: &str,
        title: &str,
        year: Option<i64>,
        payload: &str,
        seen_at: &str,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO sync_unmatched (profile_id, service, kind, remote_key, title, year, payload, seen_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (profile_id, service, kind, remote_key)
             DO UPDATE SET title = excluded.title, year = excluded.year, payload = excluded.payload,
                           seen_at = excluded.seen_at",
        )
        .bind(profile_id)
        .bind(service)
        .bind(kind)
        .bind(remote_key)
        .bind(title)
        .bind(year)
        .bind(payload)
        .bind(seen_at)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// What is waiting to be placed, by title.
    pub async fn unplaced(&self, profile_id: i64, service: &str) -> Result<Vec<Unplaced>, DbError> {
        let rows = sqlx::query(
            "SELECT kind, remote_key, title, year, payload, seen_at FROM sync_unmatched
             WHERE profile_id = ? AND service = ? ORDER BY title, year",
        )
        .bind(profile_id)
        .bind(service)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Unplaced {
                kind: r.get("kind"),
                remote_key: r.get("remote_key"),
                title: r.get("title"),
                year: r.get("year"),
                payload: r.get("payload"),
                seen_at: r.get("seen_at"),
            })
            .collect())
    }

    /// Something placed at last, or gone from the service: no longer waiting. Whether it was.
    pub async fn drop_unplaced(
        &self,
        profile_id: i64,
        service: &str,
        kind: &str,
        remote_key: &str,
    ) -> Result<bool, DbError> {
        let gone = sqlx::query(
            "DELETE FROM sync_unmatched WHERE profile_id = ? AND service = ? AND kind = ? AND remote_key = ?",
        )
        .bind(profile_id)
        .bind(service)
        .bind(kind)
        .bind(remote_key)
        .execute(self.db.pool())
        .await?
        .rows_affected();
        Ok(gone == 1)
    }

    /// A profile's last sync, if it ever ran.
    pub async fn state(&self, profile_id: i64, service: &str) -> Result<SyncState, DbError> {
        let row = sqlx::query(
            "SELECT activities, synced_at, moved, last_error FROM sync_state WHERE profile_id = ? AND service = ?",
        )
        .bind(profile_id)
        .bind(service)
        .fetch_optional(self.db.pool())
        .await?;
        Ok(row
            .map(|r| SyncState {
                activities: r.get("activities"),
                synced_at: r.get("synced_at"),
                moved: r.get("moved"),
                last_error: r.get("last_error"),
            })
            .unwrap_or_default())
    }

    /// Record a sync's end: the activity times it saw and what it moved, or why it stopped (which keeps the rest).
    pub async fn set_state(
        &self,
        profile_id: i64,
        service: &str,
        state: &SyncState,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO sync_state (profile_id, service, activities, synced_at, moved, last_error)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (profile_id, service) DO UPDATE SET
                 activities = COALESCE(excluded.activities, sync_state.activities),
                 synced_at = COALESCE(excluded.synced_at, sync_state.synced_at),
                 moved = COALESCE(excluded.moved, sync_state.moved),
                 last_error = excluded.last_error",
        )
        .bind(profile_id)
        .bind(service)
        .bind(&state.activities)
        .bind(&state.synced_at)
        .bind(&state.moved)
        .bind(&state.last_error)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Forget a profile's sync with a service (signed out and asked to): links, queue, conflicts, unplaced, state.
    pub async fn forget(&self, profile_id: i64, service: &str) -> Result<(), DbError> {
        let mut tx = self.db.pool().begin().await?;
        for table in [
            "sync_links",
            "sync_queue",
            "sync_conflicts",
            "sync_unmatched",
            "sync_state",
        ] {
            sqlx::query(crate::fixed(format!(
                "DELETE FROM {table} WHERE profile_id = ? AND service = ?"
            )))
            .bind(profile_id)
            .bind(service)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
