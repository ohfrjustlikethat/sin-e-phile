//! Appendix F, I82: TMDB's address for a title's poster or backdrop, kept once learnt (migration 0046).

use sqlx::Row;

use crate::{Db, DbError};

pub struct ArtworkRepository<'a> {
    db: &'a Db,
}

/// What is known of one title's picture: TMDB's address (`None`: TMDB has none) and when it was learnt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub url: Option<String>,
    pub fetched_at: String,
}

impl<'a> ArtworkRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    /// What was learnt of `art` ("poster" or "backdrop") for this title, if anything.
    pub async fn address(&self, media_item_id: i64, art: &str) -> Result<Option<Address>, DbError> {
        let row = sqlx::query(
            "SELECT url, fetched_at FROM artwork_addresses WHERE media_item_id = ? AND art = ?",
        )
        .bind(media_item_id)
        .bind(art)
        .fetch_optional(self.db.pool())
        .await?;
        Ok(row.map(|r| Address {
            url: r.get(0),
            fetched_at: r.get(1),
        }))
    }

    /// Keep what TMDB said at `fetched_at`: an address, or `None` for no picture.
    pub async fn set_address(
        &self,
        media_item_id: i64,
        art: &str,
        url: Option<&str>,
        fetched_at: &str,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO artwork_addresses (media_item_id, art, url, fetched_at) VALUES (?, ?, ?, ?)
             ON CONFLICT (media_item_id, art) DO UPDATE SET url = excluded.url, fetched_at = excluded.fetched_at",
        )
        .bind(media_item_id)
        .bind(art)
        .bind(url)
        .bind(fetched_at)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }
}
