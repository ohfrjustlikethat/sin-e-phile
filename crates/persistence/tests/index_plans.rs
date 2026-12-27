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

#[tokio::test]
async fn homes_most_voted_films_are_read_by_their_votes_whatever_is_thought_of_the_kinds() {
    let db = Db::in_memory().await.expect("database");
    // What a sample of the real catalogue said: a thousand titles of each kind, of 3.3 million.
    sqlx::query("ANALYZE").execute(db.pool()).await.unwrap();
    for (index, stat) in [
        ("idx_media_items_votes", "1120939 1 1 1 1"),
        ("idx_media_items_rating", "3321227 1070 42"),
        ("idx_media_items_sort", "3321227 1070 1"),
        ("idx_media_items_kind_year", "3321227 1070 20"),
    ] {
        sqlx::query("INSERT INTO sqlite_stat1 (tbl, idx, stat) VALUES ('media_items', ?, ?)")
            .bind(index)
            .bind(stat)
            .execute(db.pool())
            .await
            .unwrap();
    }
    sqlx::query("ANALYZE sqlite_schema")
        .execute(db.pool())
        .await
        .unwrap();
    let plan = |kind: &'static str| {
        let db = &db;
        async move {
            let rows: Vec<(i64, i64, i64, String)> =
                sqlx::query_as(sqlx::AssertSqlSafe(format!(
                    "EXPLAIN QUERY PLAN
                     SELECT id FROM media_items
                     WHERE {kind} IN ('film', 'anime_film') AND is_adult = 0 AND rating_votes IS NOT NULL
                     ORDER BY rating_votes DESC, id LIMIT ?"
                )))
                .bind(200)
                .fetch_all(db.pool())
                .await
                .unwrap();
            rows[0].3.clone()
        }
    };
    let as_asked = plan("+kind").await;
    assert!(as_asked.contains("idx_media_items_votes"), "{as_asked}");
    // Left to the sample, it is not: this is what the `+` is for.
    let left = plan("kind").await;
    assert!(!left.contains("idx_media_items_votes"), "{left}");
}
