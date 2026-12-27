//! The neighbour graph (SPEC.md Phase 17, migrations 0029 and 0031): each title's best
//! neighbours by who loved both, by source. MovieLens' matrix is written whole by its build
//! (`crates/recommend`, ADR-0019); AniList's and TMDB's recommendations are written a title
//! at a time as each is asked (ADR-0054 step 3). The ranker reads them together.

use std::collections::HashSet;

use crate::db::{Db, DbError};

/// Where a row came from (migration 0031's `source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NeighbourSource {
    MovieLens,
    AniList,
    Tmdb,
}

impl NeighbourSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MovieLens => "movielens",
            Self::AniList => "anilist",
            Self::Tmdb => "tmdb",
        }
    }
}

pub struct NeighbourRepository<'a> {
    db: &'a Db,
}

/// Where [`NeighbourRepository::typical_scores`] are kept.
const TYPICAL: &str = "neighbours.typical";

/// Titles written of in one go, some fifty rows each: about a tenth of a second.
const TITLES: usize = 200;

/// Rows per INSERT: three values each, well inside SQLite's limit on bound values.
const CHUNK: usize = 300;

/// Take away what MovieLens said of `titles`.
async fn forget(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    titles: impl Iterator<Item = i64>,
) -> Result<(), DbError> {
    for item in titles {
        sqlx::query("DELETE FROM item_neighbours WHERE media_item_id = ? AND source = 'movielens'")
            .bind(item)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

impl<'a> NeighbourRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    /// Replace MovieLens' whole matrix with `rows` (title, neighbour, score). The live sources' rows stay. Returns the rows
    /// written.
    ///
    /// Some titles at a time, each title's neighbours whole: a reader sees a title's old ones or its new ones. In one
    /// transaction it was all or nothing, and for the ten seconds of it nobody else could write. Stopped half way, it is
    /// built again: a release is only remembered once this is done (`neighbours::current`).
    pub async fn replace_all(&self, rows: &[(i64, i64, f32)]) -> Result<u64, DbError> {
        let mut rows = rows.to_vec();
        rows.sort_by_key(|(item, ..)| *item);
        let titles: Vec<&[(i64, i64, f32)]> = rows.chunk_by(|a, b| a.0 == b.0).collect();
        let had: Vec<i64> = sqlx::query_scalar(
            "SELECT DISTINCT media_item_id FROM item_neighbours WHERE source = 'movielens'",
        )
        .fetch_all(self.db.pool())
        .await?;
        let mut written = 0;
        for some in titles.chunks(TITLES) {
            let since = std::time::Instant::now();
            let mut tx = self.db.write().await?;
            forget(&mut tx, some.iter().map(|title| title[0].0)).await?;
            for chunk in some.concat().chunks(CHUNK) {
                let marks = vec!["(?, 'movielens', ?, ?)"; chunk.len()].join(", ");
                let sql = format!(
                    "INSERT INTO item_neighbours (media_item_id, source, neighbour_id, score) \
                     VALUES {marks}"
                );
                let mut query = sqlx::query(crate::fixed(&sql));
                for &(item, neighbour, score) in chunk {
                    query = query.bind(item).bind(neighbour).bind(f64::from(score));
                }
                written += query.execute(&mut *tx).await?.rows_affected();
            }
            tx.commit().await?;
            self.db.make_way(since).await;
        }
        // A title the new matrix says nothing of has no neighbours by it.
        let has: HashSet<i64> = titles.iter().map(|title| title[0].0).collect();
        let gone: Vec<i64> = had.into_iter().filter(|id| !has.contains(id)).collect();
        for some in gone.chunks(TITLES) {
            let since = std::time::Instant::now();
            let mut tx = self.db.write().await?;
            forget(&mut tx, some.iter().copied()).await?;
            tx.commit().await?;
            self.db.make_way(since).await;
        }
        // Worked out again from the whole of the new one when it is next asked for.
        sqlx::query("DELETE FROM settings WHERE key = ?")
            .bind(TYPICAL)
            .execute(self.db.pool())
            .await?;
        Ok(written)
    }

    /// One source's rows for `item` replaced with `rows` (neighbour, score), and the title
    /// recorded as asked of it now, in one transaction. A title asked and not answered is
    /// recorded too, so it waits its week like the rest.
    pub async fn replace_for(
        &self,
        item: i64,
        source: NeighbourSource,
        rows: &[(i64, f32)],
    ) -> Result<(), DbError> {
        let mut tx = self.db.write().await?;
        sqlx::query("DELETE FROM item_neighbours WHERE media_item_id = ? AND source = ?")
            .bind(item)
            .bind(source.as_str())
            .execute(&mut *tx)
            .await?;
        let mut seen = HashSet::new();
        for &(neighbour, score) in rows {
            // A title is not its own neighbour, and a list that repeats one keeps its first.
            if neighbour == item || !seen.insert(neighbour) {
                continue;
            }
            sqlx::query(
                "INSERT INTO item_neighbours (media_item_id, source, neighbour_id, score)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(item)
            .bind(source.as_str())
            .bind(neighbour)
            .bind(f64::from(score))
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT INTO neighbours_asked (media_item_id, source, asked_at)
             VALUES (?, ?, datetime('now'))
             ON CONFLICT (media_item_id, source) DO UPDATE SET asked_at = excluded.asked_at",
        )
        .bind(item)
        .bind(source.as_str())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Those of `items` not asked of `source` in the last `days`, in the order given.
    pub async fn due(
        &self,
        source: NeighbourSource,
        items: &[i64],
        days: i64,
    ) -> Result<Vec<i64>, DbError> {
        let mut fresh = HashSet::new();
        for chunk in items.chunks(500) {
            let marks = vec!["?"; chunk.len()].join(",");
            let sql = format!(
                "SELECT media_item_id FROM neighbours_asked
                 WHERE source = ? AND asked_at >= datetime('now', '-' || ? || ' days')
                   AND media_item_id IN ({marks})"
            );
            let mut query = sqlx::query_scalar::<_, i64>(crate::fixed(&sql))
                .bind(source.as_str())
                .bind(days);
            for id in chunk {
                query = query.bind(id);
            }
            fresh.extend(query.fetch_all(self.db.pool()).await?);
        }
        Ok(items
            .iter()
            .copied()
            .filter(|id| !fresh.contains(id))
            .collect())
    }

    /// MovieLens' mean score at each rank, 1 to 50: what a live source's k-th
    /// recommendation is worth beside the matrix, so neither scale outweighs the other.
    /// Empty before the matrix is built. Kept until the matrix changes: it takes 1.4 s to work out.
    pub async fn typical_scores(&self) -> Result<Vec<f32>, DbError> {
        let kept: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
            .bind(TYPICAL)
            .fetch_optional(self.db.pool())
            .await?;
        if let Some(kept) = kept {
            return Ok(kept.split(' ').filter_map(|s| s.parse().ok()).collect());
        }
        let rows: Vec<(i64, f64)> = sqlx::query_as(
            "SELECT rank, AVG(score) FROM (
                 SELECT score, ROW_NUMBER() OVER (
                     PARTITION BY media_item_id ORDER BY score DESC) AS rank
                   FROM item_neighbours WHERE source = 'movielens')
              WHERE rank <= 50 GROUP BY rank ORDER BY rank",
        )
        .fetch_all(self.db.pool())
        .await?;
        let scores: Vec<f32> = rows.into_iter().map(|(_, s)| s as f32).collect();
        if !scores.is_empty() {
            let told: Vec<String> = scores.iter().map(f32::to_string).collect();
            sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)")
                .bind(TYPICAL)
                .bind(told.join(" "))
                .execute(self.db.pool())
                .await?;
        }
        Ok(scores)
    }

    /// When `source` last answered anything, and how many titles it has rows for: what
    /// Settings shows (ADR-0054).
    pub async fn last_asked(
        &self,
        source: NeighbourSource,
    ) -> Result<(Option<String>, i64), DbError> {
        let at: Option<String> =
            sqlx::query_scalar("SELECT MAX(asked_at) FROM neighbours_asked WHERE source = ?")
                .bind(source.as_str())
                .fetch_one(self.db.pool())
                .await?;
        let titles: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT media_item_id) FROM item_neighbours WHERE source = ?",
        )
        .bind(source.as_str())
        .fetch_one(self.db.pool())
        .await?;
        Ok((at, titles))
    }

    /// `item`'s best `limit` neighbours, best first, any source (a pair two sources agree on
    /// counts once, at its best score).
    pub async fn of(&self, item: i64, limit: i64) -> Result<Vec<(i64, f32)>, DbError> {
        let rows: Vec<(i64, f64)> = sqlx::query_as(
            "SELECT neighbour_id, MAX(score) AS best FROM item_neighbours
             WHERE media_item_id = ? GROUP BY neighbour_id
             ORDER BY best DESC, neighbour_id LIMIT ?",
        )
        .bind(item)
        .bind(limit)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows.into_iter().map(|(n, s)| (n, s as f32)).collect())
    }

    /// Every stored neighbour of each of `items`: (title, neighbour, score), any source, a
    /// pair two sources agree on once at its best score.
    pub async fn of_many(&self, items: &[i64]) -> Result<Vec<(i64, i64, f32)>, DbError> {
        self.beside(items, "").await
    }

    /// [`Self::of_many`] for the films and shows among `items`, whose neighbours are films and shows: what the ranker
    /// sums over a profile's liked titles. The neighbours of a manga are manga, and no film rail holds one.
    pub async fn of_screen(&self, items: &[i64]) -> Result<Vec<(i64, i64, f32)>, DbError> {
        let of = "JOIN media_items m ON m.id = n.media_item_id
                    AND m.kind NOT IN ('manga_chapter', 'comic_issue')";
        self.beside(items, of).await
    }

    async fn beside(&self, items: &[i64], of: &str) -> Result<Vec<(i64, i64, f32)>, DbError> {
        let mut out = Vec::new();
        for chunk in items.chunks(500) {
            let marks = vec!["?"; chunk.len()].join(",");
            let sql = format!(
                "SELECT n.media_item_id, n.neighbour_id, MAX(n.score) FROM item_neighbours n {of}
                 WHERE n.media_item_id IN ({marks}) GROUP BY n.media_item_id, n.neighbour_id"
            );
            let mut query = sqlx::query_as::<_, (i64, i64, f64)>(crate::fixed(&sql));
            for id in chunk {
                query = query.bind(id);
            }
            out.extend(
                query
                    .fetch_all(self.db.pool())
                    .await?
                    .into_iter()
                    .map(|(i, n, s)| (i, n, s as f32)),
            );
        }
        Ok(out)
    }

    /// Whether the MovieLens matrix is built: what decides whether a launch must build it (one row looked for, where
    /// counting the titles took 56 ms of every launch; 22.3).
    pub async fn has_matrix(&self) -> Result<bool, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM item_neighbours WHERE source = 'movielens')",
        )
        .fetch_one(self.db.pool())
        .await?)
    }

    /// How many titles have MovieLens neighbours: 0 until the matrix is built (what Settings shows; the live sources'
    /// rows are not counted).
    pub async fn titles(&self) -> Result<i64, DbError> {
        Ok(sqlx::query_scalar(
            "SELECT COUNT(DISTINCT media_item_id) FROM item_neighbours WHERE source = 'movielens'",
        )
        .fetch_one(self.db.pool())
        .await?)
    }
}
