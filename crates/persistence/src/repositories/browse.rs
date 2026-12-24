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

/// Films and shows, not adult, with at least the browse floor of votes: the one predicate all four reads share.
const BROWSABLE: &str =
    "+m.kind IN ('film', 'anime_film', 'series', 'anime_series') AND m.is_adult = 0 AND m.rating_votes >= ?";

impl<'a> BrowseRepository<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    /// Every browsable title with at least `min_votes`, its genres, regions and makers. The four reads run at once,
    /// each on its own connection (WAL lets readers share): one after another they took 17.6 s on the full catalogue.
    pub async fn rows(&self, min_votes: i64) -> Result<BrowseRows, DbError> {
        let pool = self.db.pool();
        let titles_sql = format!(
            "SELECT m.id, m.kind, m.release_year, m.rating_votes, m.rating, m.primary_title
               FROM media_items m WHERE {BROWSABLE}"
        );
        let genres_sql = format!(
            "SELECT m.id, g.name FROM media_items m
               JOIN media_genres mg ON mg.media_item_id = m.id JOIN genres g ON g.id = mg.genre_id
              WHERE {BROWSABLE}"
        );
        let regions_sql = format!(
            "SELECT m.id, r.axis, r.name FROM media_items m JOIN title_regions r ON r.media_item_id = m.id
              WHERE {BROWSABLE}"
        );
        let makers_sql = format!(
            "SELECT m.id, p.id, p.name FROM media_items m
               JOIN credits c ON c.media_item_id = m.id AND c.role IN ('director', 'creator')
               JOIN people p ON p.id = c.person_id
              WHERE {BROWSABLE}"
        );
        let (titles, genres, regions, makers) = tokio::try_join!(
            sqlx::query_as(&titles_sql).bind(min_votes).fetch_all(pool),
            sqlx::query_as(&genres_sql).bind(min_votes).fetch_all(pool),
            sqlx::query_as(&regions_sql).bind(min_votes).fetch_all(pool),
            sqlx::query_as(&makers_sql).bind(min_votes).fetch_all(pool),
        )?;
        Ok(BrowseRows {
            titles,
            genres,
            regions,
            makers,
        })
    }
}
