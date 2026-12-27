//! Whoever writes a little is let in between the batches of whoever writes a lot (Phase 27): SQLite has one writer at a
//! time, and what a person does must not wait for the catalogue's refresh, or be refused because of it.

use std::time::{Duration, Instant};

use sinephile_persistence::Db;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_small_write_waits_for_one_batch_and_not_for_the_job() {
    let dir = tempfile::TempDir::new().unwrap();
    let db = Db::open_in(dir.path()).await.unwrap();
    let job = {
        let db = db.clone();
        tokio::spawn(async move {
            for batch in 0..60 {
                let since = Instant::now();
                let mut tx = db.write().await.unwrap();
                sqlx::query("INSERT INTO media_items (kind, primary_title) VALUES ('film', ?)")
                    .bind(format!("Film {batch}"))
                    .execute(&mut *tx)
                    .await
                    .unwrap();
                tokio::time::sleep(Duration::from_millis(250)).await;
                tx.commit().await.unwrap();
                db.make_way(since).await;
            }
        })
    };
    let mut waited = Duration::ZERO;
    for n in 0..12 {
        // Each comes in the middle of a batch.
        tokio::time::sleep(Duration::from_millis(120)).await;
        let started = Instant::now();
        sqlx::query("INSERT INTO settings (key, value, updated_at) VALUES (?, 'x', '')")
            .bind(format!("mine.{n}"))
            .execute(db.pool())
            .await
            .unwrap();
        waited += started.elapsed();
    }
    assert!(!job.is_finished(), "the job was over before anybody waited");
    // Twelve turns, each behind what is left of one batch of a quarter of a second. Looking ten times a second, as SQLite does by
    // itself once it has waited a little, most gaps are missed and a write waits for batch after batch.
    println!("waited {waited:?}");
    assert!(waited < Duration::from_millis(3_000), "{waited:?}");
    job.abort();
}
