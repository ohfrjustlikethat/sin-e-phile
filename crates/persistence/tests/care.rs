//! Appendix F, I65: the database's care at exit leaves no write-ahead log to replay, and the data is all there; and what
//! SQLite's planner goes by is counted, not guessed.

use sinephile_persistence::repositories::MediaRepository;
use sinephile_persistence::{Db, NewMediaItem};

#[tokio::test]
async fn care_at_exit_folds_the_log_in_and_keeps_everything() {
    let dir = tempfile::TempDir::new().unwrap();
    let db = Db::open_in(dir.path()).await.unwrap();
    let media = MediaRepository::new(&db);
    for i in 0..200 {
        media
            .insert(&NewMediaItem::film(format!("Film {i}"), 1950 + i % 60))
            .await
            .unwrap();
    }
    let wal = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .find(|e| e.file_name().to_string_lossy().ends_with("-wal"))
        .map(|e| e.path())
        .expect("a write-ahead log while the database is open");
    assert!(
        std::fs::metadata(&wal).unwrap().len() > 0,
        "writes are in the log"
    );

    db.care_at_exit().await.unwrap();
    assert_eq!(
        std::fs::metadata(&wal).unwrap().len(),
        0,
        "folded in and truncated"
    );
    assert_eq!(
        media.by_exact_title("Film 199").await.unwrap().len(),
        1,
        "nothing lost"
    );
    assert!(db.quick_check().await.unwrap().is_empty());
}

#[tokio::test]
async fn what_the_planner_goes_by_is_the_whole_count() {
    let db = Db::in_memory().await.unwrap();
    sqlx::query(
        "INSERT INTO media_items (kind, primary_title, release_year, rating, rating_votes)
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 6000)
         SELECT CASE i % 2 WHEN 0 THEN 'film' ELSE 'series' END, 'Title ' || i, 1950 + i % 70, i % 100, i FROM n",
    )
    .execute(db.pool())
    .await
    .unwrap();
    let of_the_kinds = || async {
        let said: Option<String> = sqlx::query_scalar(
            "SELECT stat FROM sqlite_stat1 WHERE idx = 'idx_media_items_rating'",
        )
        .fetch_optional(db.pool())
        .await
        .unwrap();
        // The rows, and how many of them one kind has.
        said.map(|s| s.split(' ').take(2).map(String::from).collect::<Vec<_>>())
    };
    // What a sample said of 3,000 films, before, and still says in a copy closed by an older version.
    for sampled in ["PRAGMA analysis_limit = 400", "ANALYZE"] {
        sqlx::query(sampled).execute(db.pool()).await.unwrap();
    }
    assert_ne!(of_the_kinds().await.unwrap(), ["6000", "3000"]);

    db.count_for_plans().await.unwrap();
    assert_eq!(of_the_kinds().await.unwrap(), ["6000", "3000"]);
    // Closing the app leaves it as it is.
    db.care_at_exit().await.unwrap();
    assert_eq!(of_the_kinds().await.unwrap(), ["6000", "3000"]);
}
