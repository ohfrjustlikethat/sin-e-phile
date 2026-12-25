//! Appendix F, I65: the database's care at exit leaves no write-ahead log to replay, and the data is all there.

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
