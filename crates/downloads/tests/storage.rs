//! Phase 13 storage: clearing a finished download takes its folder, its library file and
//! its row, and nothing else in the downloads folder.

use sinephile_downloads::storage::{clear, over_budget, stored};
use sinephile_persistence::repositories::profiles::PlaybackPosition;
use sinephile_persistence::repositories::{
    DownloadRepository, LibraryRepository, MediaRepository, NewDownload, NewLocalFile,
    ProfileRepository,
};
use sinephile_persistence::{Db, NewMediaItem};
use tempfile::TempDir;

#[tokio::test]
async fn clearing_a_watched_download_takes_its_folder_its_file_and_its_row() {
    let work = TempDir::new().unwrap();
    let dir = work.path().join("Downloads");
    let own = dir.join("Late Spring");
    std::fs::create_dir_all(&own).unwrap();
    let film_file = own.join("Late.Spring.1949.mkv");
    std::fs::write(&film_file, vec![0u8; 4096]).unwrap();
    std::fs::write(own.join("Late.Spring.1949.en.srt"), b"1").unwrap();
    let neighbour = dir.join("Early Summer");
    std::fs::create_dir_all(&neighbour).unwrap();
    std::fs::write(neighbour.join("Early.Summer.1951.mkv"), vec![0u8; 8192]).unwrap();

    let db = Db::in_memory().await.unwrap();
    let film = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Late Spring", 1949))
        .await
        .unwrap();
    let other = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Early Summer", 1951))
        .await
        .unwrap();
    let repo = DownloadRepository::new(&db);
    let library = LibraryRepository::new(&db);
    let folder = library.add_folder(&dir.to_string_lossy()).await.unwrap();
    let mut ids = Vec::new();
    for (item, title, file) in [
        (film, "Late Spring", film_file.clone()),
        (
            other,
            "Early Summer",
            neighbour.join("Early.Summer.1951.mkv"),
        ),
    ] {
        let id = repo
            .add(&NewDownload {
                media_item_id: Some(item),
                title,
                source: "torrent",
                backend: "librqbit",
                ..Default::default()
            })
            .await
            .unwrap();
        let path = file.to_string_lossy().into_owned();
        repo.finish(id, &path).await.unwrap();
        library
            .upsert_file(&NewLocalFile {
                folder_id: folder,
                path: &path,
                size_bytes: 1,
                modified_at: None,
            })
            .await
            .unwrap();
        ids.push(id);
    }
    let profiles = ProfileRepository::new(&db);
    let profile = profiles.ensure_default().await.unwrap();
    profiles
        .save_position(
            profile,
            &PlaybackPosition {
                media_item_id: film,
                position_seconds: 6_000,
                duration_seconds: Some(6_060),
                audio_language: None,
                subtitle_language: None,
            },
        )
        .await
        .unwrap();

    let list = stored(&db, profile, 0).await.unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(
        list[0].download.id, ids[0],
        "watched comes first, though smaller"
    );
    assert!(list[0].watched && !list[1].watched);
    assert_eq!(
        (list[0].bytes, list[1].bytes),
        (4096, 8192),
        "sizes on disk"
    );

    clear(&db, ids[0], &dir).await.unwrap();
    assert!(!own.exists(), "its folder, subtitles included, is gone");
    assert!(
        neighbour.join("Early.Summer.1951.mkv").exists(),
        "the other is not"
    );
    assert!(dir.exists(), "nor the downloads folder");
    assert!(repo.get(ids[0]).await.unwrap().is_none());
    assert!(library
        .file_by_path(&film_file.to_string_lossy())
        .await
        .unwrap()
        .is_none());
    assert_eq!(stored(&db, profile, 0).await.unwrap().len(), 1);
}

/// Appendix F, I48: over the budget, a download every profile has seen through is cleared; one only some have seen,
/// or none, stays, though the total is still over.
#[tokio::test]
async fn over_the_budget_only_what_everyone_watched_is_cleared() {
    let work = TempDir::new().unwrap();
    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let repo = DownloadRepository::new(&db);
    let profiles = ProfileRepository::new(&db);
    let me = profiles.ensure_default().await.unwrap();
    let them = profiles.create("Them", false).await.unwrap();
    let mut ids = Vec::new();
    for (i, (title, year, bytes)) in [
        ("Late Spring", 1949, 4096),
        ("Early Summer", 1951, 8192),
        ("Tokyo Story", 1953, 2048),
    ]
    .into_iter()
    .enumerate()
    {
        let item = media
            .insert(&NewMediaItem::film(title, year))
            .await
            .unwrap();
        let file = work.path().join(format!("{i}.mkv"));
        std::fs::write(&file, vec![0u8; bytes]).unwrap();
        let id = repo
            .add(&NewDownload {
                media_item_id: Some(item),
                title,
                source: "torrent",
                backend: "librqbit",
                ..Default::default()
            })
            .await
            .unwrap();
        repo.finish(id, &file.to_string_lossy()).await.unwrap();
        ids.push((id, item));
    }
    let seen = |profile: i64, item: i64| {
        let profiles = &profiles;
        async move {
            profiles
                .save_position(
                    profile,
                    &PlaybackPosition {
                        media_item_id: item,
                        position_seconds: 6_000,
                        duration_seconds: Some(6_060),
                        audio_language: None,
                        subtitle_language: None,
                    },
                )
                .await
                .unwrap();
        }
    };
    seen(me, ids[0].1).await; // Late Spring: both
    seen(them, ids[0].1).await;
    seen(me, ids[1].1).await; // Early Summer: only me
    let total = 4096 + 8192 + 2048;
    assert!(
        over_budget(&db, total, 0).await.unwrap().is_empty(),
        "within the budget, nothing"
    );
    assert_eq!(
        over_budget(&db, 1, 0).await.unwrap(),
        vec![ids[0].0],
        "only what everyone watched, though still over"
    );
    seen(them, ids[1].1).await;
    assert_eq!(
        over_budget(&db, total - 8192, 0).await.unwrap(),
        vec![ids[1].0],
        "the largest watched first, and only as many as the budget needs"
    );
}
