//! Phase 22, 22.3 (migration 0049): the votes index covers what the reads walking it check, so they never read the
//! table. The statement here is `MediaRepository::acclaimed`'s; a change there that loses the covering index loses
//! seconds of a cold launch's Home.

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
