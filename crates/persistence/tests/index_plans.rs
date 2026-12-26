//! Phase 22, 22.3: indexes the hot reads depend on, held to what they must do. Each statement here is the repository's
//! own, copied; a change that loses its index loses what 22.3 measured.

use sinephile_persistence::Db;

#[tokio::test]
async fn the_acclaimed_films_are_read_from_the_votes_index_alone() {
    let db = Db::in_memory().await.expect("database");
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM pragma_index_xinfo('idx_media_items_votes') WHERE key = 1 ORDER BY seqno",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(columns, ["rating_votes", "rating", "kind", "release_year"]);
    let rows: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN
         SELECT id FROM media_items
          WHERE rating_votes >= ? AND rating >= ? AND is_adult = 0
            AND +kind IN ('film', 'anime_film')
          ORDER BY rating_votes DESC, id LIMIT ?",
    )
    .bind(5000)
    .bind(75)
    .bind(5000)
    .fetch_all(db.pool())
    .await
    .unwrap();
    let steps: Vec<&str> = rows.iter().map(|r| r.3.as_str()).collect();
    assert!(
        steps
            .iter()
            .any(|s| s.contains("COVERING INDEX idx_media_items_votes")),
        "{steps:?}"
    );
}

#[tokio::test]
async fn a_directors_name_is_found_down_the_name_index_in_any_case() {
    // Migration 0050: `SearchRepository::director_ids`'s prefix lookup, 115 ms scanning 2.7 million names before.
    let db = Db::in_memory().await.expect("database");
    let collations: Vec<String> =
        sqlx::query_scalar("SELECT coll FROM pragma_index_xinfo('idx_people_name') WHERE key = 1")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(collations, ["NOCASE"]);
    let rows: Vec<(i64, i64, i64, String)> =
        sqlx::query_as("EXPLAIN QUERY PLAN SELECT id FROM people WHERE name LIKE ? LIMIT 20")
            .bind("alfred hitchcock%")
            .fetch_all(db.pool())
            .await
            .unwrap();
    let steps: Vec<&str> = rows.iter().map(|r| r.3.as_str()).collect();
    assert!(
        steps
            .iter()
            .any(|s| s.starts_with("SEARCH people USING COVERING INDEX idx_people_name")),
        "{steps:?}"
    );
}
