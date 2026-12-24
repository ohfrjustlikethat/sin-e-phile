//! Playable now (Appendix F, I41, migration 0036): the catalogue's films the built-in Internet Archive source serves
//! whole, most watched there first. Home's "Playable now" rail reads them, and so does the "can stream" mark (I43).

use std::collections::HashSet;

use crate::db::{Db, DbError};

pub struct PlayableRepository<'a> {
    db: &'a Db,
}

impl<'a> PlayableRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    /// Replace the list with this refresh's, in rank order (the first most watched). Ids repeated keep their first
    /// place; one transaction, so a reader sees the old list or the new one, never half of each.
    pub async fn replace(&self, ids: &[i64], fetched_at: &str) -> Result<(), DbError> {
        let mut tx = self.db.pool().begin().await?;
        sqlx::query("DELETE FROM playable_now")
            .execute(&mut *tx)
            .await?;
        let mut seen = HashSet::new();
        for (rank, id) in ids.iter().filter(|id| seen.insert(**id)).enumerate() {
            sqlx::query(
                "INSERT INTO playable_now (media_item_id, rank, fetched_at) VALUES (?, ?, ?)",
            )
            .bind(id)
            .bind(rank as i64)
            .bind(fetched_at)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// The list, most watched first.
    pub async fn list(&self, limit: i64) -> Result<Vec<i64>, DbError> {
        Ok(
            sqlx::query_scalar("SELECT media_item_id FROM playable_now ORDER BY rank LIMIT ?")
                .bind(limit)
                .fetch_all(self.db.pool())
                .await?,
        )
    }

    /// When the list was last refreshed, if ever.
    pub async fn fetched_at(&self) -> Result<Option<String>, DbError> {
        Ok(
            sqlx::query_scalar("SELECT MAX(fetched_at) FROM playable_now")
                .fetch_one(self.db.pool())
                .await?,
        )
    }
}
