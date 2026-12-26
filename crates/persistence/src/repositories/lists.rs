//! A profile's lists (SPEC.md Phase 20, 20.1, migration 0038): the Watchlist and named lists, each in the order its
//! person makes, every entry with a priority (0 none to 3 most) and a note; and tags, which belong to a title for a
//! profile rather than to one list.
//!
//! The Watchlist stays `watchlist_items` (every reader of it keeps working); named lists are `collections` with
//! `is_curated = 0`. Every query that names a list also names the profile, so one profile can never read or change
//! another's list by its id.

use std::collections::HashMap;

use sqlx::Row;

use crate::db::{Db, DbError};

/// Which list: the Watchlist, or a named one by its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListRef {
    Watchlist,
    Named(i64),
}

/// A named list, as its index shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ListSummary {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub count: i64,
}

/// One title on a list, in the list's order.
#[derive(Debug, Clone, PartialEq)]
pub struct ListEntry {
    pub media_item_id: i64,
    pub priority: i64,
    pub note: Option<String>,
    pub added_at: Option<String>,
    pub tags: Vec<String>,
}

/// The highest priority; 0 is none.
pub const TOP_PRIORITY: i64 = 3;

pub struct ListRepository<'a> {
    db: &'a Db,
}

impl<'a> ListRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    /// This profile's named lists, in the order they were made.
    pub async fn lists(&self, profile_id: i64) -> Result<Vec<ListSummary>, DbError> {
        let rows = sqlx::query(
            "SELECT c.id, c.name, c.description,
                    (SELECT COUNT(*) FROM collection_items i WHERE i.collection_id = c.id) AS count
             FROM collections c
             WHERE c.profile_id = ? AND c.is_curated = 0
             ORDER BY c.created_at, c.id",
        )
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| ListSummary {
                id: r.get("id"),
                name: r.get("name"),
                description: r.get("description"),
                count: r.get("count"),
            })
            .collect())
    }

    /// This profile's named list called `name` (any case), if it has one.
    pub async fn list_named(&self, profile_id: i64, name: &str) -> Result<Option<i64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM collections WHERE profile_id = ? AND is_curated = 0 AND name = ? COLLATE NOCASE
             ORDER BY id LIMIT 1",
        )
        .bind(profile_id)
        .bind(name.trim())
        .fetch_optional(self.db.pool())
        .await?)
    }

    /// Make a named list; its id.
    pub async fn create_list(
        &self,
        profile_id: i64,
        name: &str,
        description: Option<&str>,
    ) -> Result<i64, DbError> {
        let id = sqlx::query(
            "INSERT INTO collections (profile_id, name, description, is_curated) VALUES (?, ?, ?, 0)",
        )
        .bind(profile_id)
        .bind(name.trim())
        .bind(description.map(str::trim).filter(|d| !d.is_empty()))
        .execute(self.db.pool())
        .await?
        .last_insert_rowid();
        Ok(id)
    }

    /// Rename a named list, or change what it says it is. Whether it was this profile's to change.
    pub async fn rename_list(
        &self,
        profile_id: i64,
        list_id: i64,
        name: &str,
        description: Option<&str>,
    ) -> Result<bool, DbError> {
        let changed = sqlx::query(
            "UPDATE collections SET name = ?, description = ?
             WHERE id = ? AND profile_id = ? AND is_curated = 0",
        )
        .bind(name.trim())
        .bind(description.map(str::trim).filter(|d| !d.is_empty()))
        .bind(list_id)
        .bind(profile_id)
        .execute(self.db.pool())
        .await?
        .rows_affected();
        Ok(changed == 1)
    }

    /// Delete a named list and its entries (the titles stay in the catalogue and on other lists).
    pub async fn delete_list(&self, profile_id: i64, list_id: i64) -> Result<bool, DbError> {
        let gone = sqlx::query(
            "DELETE FROM collections WHERE id = ? AND profile_id = ? AND is_curated = 0",
        )
        .bind(list_id)
        .bind(profile_id)
        .execute(self.db.pool())
        .await?
        .rows_affected();
        Ok(gone == 1)
    }

    /// A list's titles in its order, each with its priority, note and the profile's tags for it. A named list that
    /// is not this profile's reads as empty.
    pub async fn entries(&self, profile_id: i64, list: ListRef) -> Result<Vec<ListEntry>, DbError> {
        let rows = match list {
            ListRef::Watchlist => {
                sqlx::query(
                    "SELECT w.media_item_id, w.priority, w.note, w.added_at
                       FROM watchlist_items w JOIN media_items m ON m.id = w.media_item_id
                      WHERE w.profile_id = ? AND m.kind NOT IN ('manga_chapter', 'comic_issue')
                      ORDER BY w.position, w.added_at DESC, w.media_item_id",
                )
                .bind(profile_id)
                .fetch_all(self.db.pool())
                .await?
            }
            ListRef::Named(id) => {
                sqlx::query(
                    "SELECT i.media_item_id, i.priority, i.note, i.added_at
                     FROM collection_items i JOIN collections c ON c.id = i.collection_id
                     WHERE c.id = ? AND c.profile_id = ? AND c.is_curated = 0
                     ORDER BY i.position, i.added_at, i.media_item_id",
                )
                .bind(id)
                .bind(profile_id)
                .fetch_all(self.db.pool())
                .await?
            }
        };
        let ids: Vec<i64> = rows.iter().map(|r| r.get("media_item_id")).collect();
        let mut tags = self.tags_of(profile_id, &ids).await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let id: i64 = r.get("media_item_id");
                ListEntry {
                    media_item_id: id,
                    priority: r.get("priority"),
                    note: r.get("note"),
                    added_at: r.get("added_at"),
                    tags: tags.remove(&id).unwrap_or_default(),
                }
            })
            .collect())
    }

    /// Put a title on a named list (at its end). Whether it was added: false when it was already there, or the list
    /// is not this profile's.
    pub async fn add_to_list(
        &self,
        profile_id: i64,
        list_id: i64,
        media_item_id: i64,
    ) -> Result<bool, DbError> {
        let added = sqlx::query(
            "INSERT INTO collection_items (collection_id, media_item_id)
             SELECT id, ? FROM collections WHERE id = ? AND profile_id = ? AND is_curated = 0
             ON CONFLICT DO NOTHING",
        )
        .bind(media_item_id)
        .bind(list_id)
        .bind(profile_id)
        .execute(self.db.pool())
        .await?
        .rows_affected();
        Ok(added == 1)
    }

    /// Take a title off a named list. Whether it was on it.
    pub async fn remove_from_list(
        &self,
        profile_id: i64,
        list_id: i64,
        media_item_id: i64,
    ) -> Result<bool, DbError> {
        let gone = sqlx::query(
            "DELETE FROM collection_items
             WHERE collection_id = (SELECT id FROM collections WHERE id = ? AND profile_id = ? AND is_curated = 0)
               AND media_item_id = ?",
        )
        .bind(list_id)
        .bind(profile_id)
        .bind(media_item_id)
        .execute(self.db.pool())
        .await?
        .rows_affected();
        Ok(gone == 1)
    }

    /// The named lists a title is on, by id (the title page's "On your lists").
    pub async fn lists_with(
        &self,
        profile_id: i64,
        media_item_id: i64,
    ) -> Result<Vec<i64>, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT c.id FROM collections c JOIN collection_items i ON i.collection_id = c.id
             WHERE c.profile_id = ? AND c.is_curated = 0 AND i.media_item_id = ?
             ORDER BY c.created_at, c.id",
        )
        .bind(profile_id)
        .bind(media_item_id)
        .fetch_all(self.db.pool())
        .await?)
    }

    /// Move a title to `to` (0 is the top; past the end is the end), the others closing up around it. The whole
    /// list is renumbered in one transaction, so an order is never half written. Whether the title was on the list.
    pub async fn move_entry(
        &self,
        profile_id: i64,
        list: ListRef,
        media_item_id: i64,
        to: usize,
    ) -> Result<bool, DbError> {
        let mut ids: Vec<i64> = self
            .entries(profile_id, list)
            .await?
            .into_iter()
            .map(|e| e.media_item_id)
            .collect();
        let Some(from) = ids.iter().position(|&id| id == media_item_id) else {
            return Ok(false);
        };
        let moved = ids.remove(from);
        ids.insert(to.min(ids.len()), moved);
        let mut tx = self.db.write().await?;
        for (place, id) in ids.iter().enumerate() {
            let q = match list {
                ListRef::Watchlist => sqlx::query(
                    "UPDATE watchlist_items SET position = ? WHERE profile_id = ? AND media_item_id = ?",
                )
                .bind(place as i64)
                .bind(profile_id),
                ListRef::Named(list_id) => sqlx::query(
                    "UPDATE collection_items SET position = ? WHERE collection_id = ? AND media_item_id = ?",
                )
                .bind(place as i64)
                .bind(list_id),
            };
            q.bind(id).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Set a title's priority (clamped to 0..=3) and note on a list; an empty note is none. Whether it was on it.
    pub async fn set_entry(
        &self,
        profile_id: i64,
        list: ListRef,
        media_item_id: i64,
        priority: i64,
        note: Option<&str>,
    ) -> Result<bool, DbError> {
        let priority = priority.clamp(0, TOP_PRIORITY);
        let note = note.map(str::trim).filter(|n| !n.is_empty());
        let changed = match list {
            ListRef::Watchlist => sqlx::query(
                "UPDATE watchlist_items SET priority = ?, note = ? WHERE profile_id = ? AND media_item_id = ?",
            )
            .bind(priority)
            .bind(note)
            .bind(profile_id)
            .bind(media_item_id),
            ListRef::Named(list_id) => sqlx::query(
                "UPDATE collection_items SET priority = ?, note = ?
                 WHERE media_item_id = ?
                   AND collection_id = (SELECT id FROM collections WHERE id = ? AND profile_id = ? AND is_curated = 0)",
            )
            .bind(priority)
            .bind(note)
            .bind(media_item_id)
            .bind(list_id)
            .bind(profile_id),
        }
        .execute(self.db.pool())
        .await?
        .rows_affected();
        Ok(changed == 1)
    }

    /// Replace a title's tags for this profile. Tags are trimmed, blank ones dropped, and kept once regardless of
    /// case ("Noir" and "noir" are one tag).
    pub async fn set_tags(
        &self,
        profile_id: i64,
        media_item_id: i64,
        tags: &[String],
    ) -> Result<(), DbError> {
        let mut tx = self.db.write().await?;
        sqlx::query("DELETE FROM title_tags WHERE profile_id = ? AND media_item_id = ?")
            .bind(profile_id)
            .bind(media_item_id)
            .execute(&mut *tx)
            .await?;
        for tag in tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
            sqlx::query(
                "INSERT INTO title_tags (profile_id, media_item_id, tag) VALUES (?, ?, ?)
                 ON CONFLICT DO NOTHING",
            )
            .bind(profile_id)
            .bind(media_item_id)
            .bind(tag.chars().take(40).collect::<String>())
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// The profile's tags for these titles, each title's in alphabetical order.
    pub async fn tags_of(
        &self,
        profile_id: i64,
        media_item_ids: &[i64],
    ) -> Result<HashMap<i64, Vec<String>>, DbError> {
        let mut out: HashMap<i64, Vec<String>> = HashMap::new();
        for chunk in media_item_ids.chunks(500) {
            let marks = vec!["?"; chunk.len()].join(",");
            let sql = format!(
                "SELECT media_item_id, tag FROM title_tags
                 WHERE profile_id = ? AND media_item_id IN ({marks})
                 ORDER BY tag COLLATE NOCASE"
            );
            let mut q = sqlx::query(crate::fixed(&sql)).bind(profile_id);
            for id in chunk {
                q = q.bind(id);
            }
            for r in q.fetch_all(self.db.pool()).await? {
                out.entry(r.get("media_item_id"))
                    .or_default()
                    .push(r.get("tag"));
            }
        }
        Ok(out)
    }

    /// Every tag this profile uses, with how many titles carry it, most used first.
    pub async fn all_tags(&self, profile_id: i64) -> Result<Vec<(String, i64)>, DbError> {
        let rows = sqlx::query(
            "SELECT tag, COUNT(*) AS n FROM title_tags WHERE profile_id = ?
             GROUP BY tag COLLATE NOCASE ORDER BY n DESC, tag COLLATE NOCASE",
        )
        .bind(profile_id)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.get("tag"), r.get("n")))
            .collect())
    }
}
