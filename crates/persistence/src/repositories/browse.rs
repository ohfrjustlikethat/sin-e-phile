//! What the Films and TV Shows index is built from (Phase 19, ADR-0058; Appendix F, I79).
//!
//! The index filters, sorts and pages the catalogue by genre, decade, country, movement and maker. Done in SQL, the
//! selective filters walked the whole votes index (a director 3.7 s, a movement 1.9 s, a count of westerns 2.3 s on
//! the full catalogue), so the browsable titles are read once into memory (`sinephile_search_engine::browse`) and
//! answered from there. This is the read: four queries over the same titles.

use crate::db::{Db, DbError};
use crate::model::MediaKind;

/// Below this many votes a title is too little known to browse: most of the catalogue is shorts, unreleased and
/// home-made work no one has rated. Search still finds every one of them.
pub const BROWSE_VOTES: i64 = 100;

/// One browsable title: (id, kind, year, votes, IMDb's rating times ten, title).
pub type BrowseTitle = (i64, MediaKind, Option<i64>, i64, Option<i64>, String);

/// Everything the browse index needs, in the catalogue's ids.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrowseRows {
    pub titles: Vec<BrowseTitle>,
    /// (title id, genre name).
    pub genres: Vec<(i64, String)>,
    /// (title id, "country" or "movement", name) from Wikidata (ADR-0055).
    pub regions: Vec<(i64, String, String)>,
    /// (title id, person id, name): who directed a film or created a show.
    pub makers: Vec<(i64, i64, String)>,
}

pub struct BrowseRepository<'a> {
    db: &'a Db,
}

/// Films and shows, not adult, with at least the browse floor of votes (`BROWSE_VOTES`): the one predicate all four
/// reads share, written exactly as `idx_media_items_browsable`'s (migration 0045), so SQLite can use that index.
const BROWSABLE: &str =
    "m.kind IN ('film', 'anime_film', 'series', 'anime_series') AND m.is_adult = 0 AND m.rating_votes >= 100";

/// The browsable titles, read from their own partial covering index (Phase 22). `INDEXED BY` makes a predicate that
/// no longer matches the index an error, not a silent scan of 3.3 million rows.
const TITLES: &str = "media_items m INDEXED BY idx_media_items_browsable";

impl<'a> BrowseRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    /// Every browsable title (`BROWSE_VOTES` votes or more), its genres, regions and makers. The four reads run at
    /// once, each on its own connection (WAL lets readers share), each driven from the browsable titles' index
    /// (`CROSS JOIN` keeps that order): 5.2 to 10 s before, about 1.1 s now (Phase 22).
    pub async fn rows(&self) -> Result<BrowseRows, DbError> {
        let pool = self.db.pool();
        let titles_sql = format!(
            "SELECT m.id, m.kind, m.release_year, m.rating_votes, m.rating, m.primary_title
               FROM {TITLES} WHERE {BROWSABLE}"
        );
        let genres_sql = format!(
            "SELECT m.id, g.name FROM {TITLES}
               CROSS JOIN media_genres mg ON mg.media_item_id = m.id JOIN genres g ON g.id = mg.genre_id
              WHERE {BROWSABLE}"
        );
        let regions_sql = format!(
            "SELECT m.id, r.axis, r.name FROM {TITLES} CROSS JOIN title_regions r ON r.media_item_id = m.id
              WHERE {BROWSABLE}"
        );
        let makers_sql = format!(
            "SELECT m.id, p.id, p.name FROM {TITLES}
               CROSS JOIN credits c ON c.media_item_id = m.id AND c.role IN ('director', 'creator')
               JOIN people p ON p.id = c.person_id
              WHERE {BROWSABLE}"
        );
        let (titles, genres, regions, makers) = tokio::try_join!(
            sqlx::query_as(crate::fixed(&titles_sql)).fetch_all(pool),
            sqlx::query_as(crate::fixed(&genres_sql)).fetch_all(pool),
            sqlx::query_as(crate::fixed(&regions_sql)).fetch_all(pool),
            sqlx::query_as(crate::fixed(&makers_sql)).fetch_all(pool),
        )?;
        Ok(BrowseRows {
            titles,
            genres,
            regions,
            makers,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reads_floor_is_browse_votes_and_the_index_says_the_same() {
        assert!(
            BROWSABLE.ends_with(&format!(">= {BROWSE_VOTES}")),
            "{BROWSABLE}"
        );
        let index = include_str!("../../migrations/0045_browsable_index.up.sql");
        let wanted = BROWSABLE.replace("m.", "");
        assert!(
            index.contains(&wanted),
            "the index's WHERE is the reads' own: {wanted}"
        );
    }
}
