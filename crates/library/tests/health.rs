//! Appendix F, I27: library health against a migrated database: two copies of a film, a season with a gap, and a
//! file FFprobe cannot read, found once every file is probed.

use std::path::Path;

use sinephile_library::health::{check, probe_all};
use sinephile_persistence::repositories::{
    EpisodeRepository, FileMatch, LibraryRepository, MatchMethod, MediaRepository, NewLocalFile,
    Probe, Upserted,
};
use sinephile_persistence::{Db, MediaKind, NewMediaItem};

/// A stand-in for FFprobe: a file named "broken" cannot be read; the rest are 1080p H.264, the "big" one 4K.
fn probe(path: &Path) -> Option<Probe> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    if name.contains("broken") {
        return None;
    }
    let (w, h) = if name.contains("big") {
        (3840, 2160)
    } else {
        (1920, 1080)
    };
    Some(Probe {
        duration_seconds: Some(3000),
        video_codec: Some("h264".into()),
        width: Some(w),
        height: Some(h),
        ..Default::default()
    })
}

#[tokio::test]
async fn duplicates_gaps_and_broken_files_are_found() {
    let dir = tempfile::TempDir::new().unwrap();
    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let episodes = EpisodeRepository::new(&db);
    let film = media
        .insert(&NewMediaItem::film("Tabu", 1931))
        .await
        .unwrap();
    let series = media
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Series),
            primary_title: "Twin Peaks".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    episodes.create_series(series, false).await.unwrap();
    let s1 = episodes.create_season(series, 1, None).await.unwrap();
    let mut ep = Vec::new();
    for n in 1..=6 {
        let e = media
            .insert(&NewMediaItem {
                kind: Some(MediaKind::Episode),
                primary_title: format!("E{n}"),
                ..Default::default()
            })
            .await
            .unwrap();
        episodes
            .create_episode(e, series, Some(s1), Some(1), Some(n), None)
            .await
            .unwrap();
        ep.push(e);
    }
    let repo = LibraryRepository::new(&db);
    let folder = repo
        .add_folder(&dir.path().to_string_lossy())
        .await
        .unwrap();
    let mut ids = Vec::new();
    for (name, item) in [
        ("Tabu.mkv", film),
        ("Tabu.big.mkv", film),
        ("Twin.Peaks.S01E01.mkv", ep[0]),
        ("Twin.Peaks.S01E02.broken.mkv", ep[1]),
        ("Twin.Peaks.S01E05.mkv", ep[4]),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, b"0").unwrap();
        let path = path.to_string_lossy().into_owned();
        let Upserted::New(id) = repo
            .upsert_file(&NewLocalFile {
                folder_id: folder,
                path: &path,
                size_bytes: 1,
                modified_at: None,
            })
            .await
            .unwrap()
        else {
            panic!("new");
        };
        repo.set_match(
            id,
            &FileMatch {
                media_item_id: item,
                confidence: 1.0,
                method: MatchMethod::Filename,
                covers: 1,
                confirmed: false,
            },
        )
        .await
        .unwrap();
        ids.push(id);
    }

    let before = check(&db).await.unwrap();
    assert!(
        before.unplayable.is_empty(),
        "nothing is judged before it is probed"
    );
    assert_eq!(before.duplicates.len(), 1);

    assert_eq!(probe_all(&db, probe, &|_, _| {}).await.unwrap(), 5);
    assert_eq!(
        probe_all(&db, probe, &|_, _| {}).await.unwrap(),
        0,
        "probed once"
    );

    let h = check(&db).await.unwrap();
    assert_eq!(h.duplicates.len(), 1);
    assert_eq!(
        (h.duplicates[0].keep.id, h.duplicates[0].others[0].id),
        (ids[1], ids[0]),
        "the 4K copy is kept"
    );
    assert_eq!(h.gaps.len(), 1);
    assert_eq!(
        (
            h.gaps[0].series_id,
            h.gaps[0].season,
            h.gaps[0].missing.clone()
        ),
        (series, 1, vec![3, 4])
    );
    assert_eq!(
        h.unplayable.iter().map(|a| a.file.id).collect::<Vec<_>>(),
        vec![ids[3]],
        "the file FFprobe could not read"
    );
}
