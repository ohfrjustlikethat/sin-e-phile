//! Several writers at once. A transaction that reads first and writes later is refused, without waiting, when another
//! writer came in between (SQLite's BUSY_SNAPSHOT, 517): a library scan failed so in the real app (Phase 24), beside a
//! launch's other work. `Db::write` takes the write lock at the start, so writers wait their turn.

use sinephile_persistence::repositories::{LibraryRepository, NewLocalFile, ProfileRepository};
use sinephile_persistence::Db;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_scan_is_not_refused_because_something_else_writes() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("sinephile.db")).await.unwrap();
    let folder = LibraryRepository::new(&db)
        .add_folder("D:/Films")
        .await
        .unwrap();
    let mut jobs = Vec::new();
    for job in 0..3 {
        let db = db.clone();
        jobs.push(tokio::spawn(async move {
            for i in 0..150 {
                let path = format!("D:/Films/{job}/{i}.mkv");
                LibraryRepository::new(&db)
                    .upsert_file(&NewLocalFile {
                        folder_id: folder,
                        path: &path,
                        size_bytes: i,
                        modified_at: None,
                    })
                    .await?;
                ProfileRepository::new(&db)
                    .set_setting("last", &i.to_string())
                    .await?;
            }
            Ok::<(), sinephile_persistence::DbError>(())
        }));
    }
    for job in jobs {
        job.await.unwrap().expect("a writer waits its turn");
    }
}

#[test]
fn every_transaction_here_takes_the_write_lock_first() {
    let mut found = Vec::new();
    let mut folders = vec![std::path::PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src"
    ))];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if std::fs::read_to_string(&path).unwrap().contains(".begin()") {
                found.push(path);
            }
        }
    }
    assert!(found.is_empty(), "use Db::write in {found:?}");
}
