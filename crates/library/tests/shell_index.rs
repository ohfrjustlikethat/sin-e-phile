//! Phase 21: the Explorer extension's thumbnail index, from a real library folder on disk.

use sinephile_library::shell_index::entries;
use sinephile_persistence::model::{MediaKind, NewMediaItem};
use sinephile_persistence::repositories::library::{
    FileMatch, LibraryRepository, MatchMethod, NewLocalFile, Upserted,
};
use sinephile_persistence::repositories::media::MediaRepository;
use sinephile_persistence::repositories::profiles::ProfileRepository;
use sinephile_persistence::Db;

fn id_of(u: Upserted) -> i64 {
    match u {
        Upserted::New(id) | Upserted::Unchanged(id) | Upserted::Changed(id) => id,
    }
}

#[tokio::test]
async fn each_library_file_with_its_poster_and_whether_it_was_watched() {
    let dir = tempfile::tempdir().unwrap();
    let films = dir.path().join("Films");
    std::fs::create_dir_all(films.join("Ordet (1955)")).unwrap();
    let ordet = films.join("Ordet (1955)").join("Ordet (1955).mkv");
    let tabu = films.join("Tabu.mp4");
    std::fs::write(&ordet, vec![0u8; 1234]).unwrap();
    std::fs::write(films.join("Ordet (1955)").join("poster.jpg"), b"jpeg").unwrap();
    std::fs::write(&tabu, vec![0u8; 99]).unwrap();

    let db = Db::in_memory().await.unwrap();
    let lib = LibraryRepository::new(&db);
    let folder = lib.add_folder(&films.to_string_lossy()).await.unwrap();
    let film = MediaRepository::new(&db)
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Film),
            primary_title: "Ordet".into(),
            release_year: Some(1955),
            ..Default::default()
        })
        .await
        .unwrap();
    let ordet_path = ordet.to_string_lossy().into_owned();
    let tabu_path = tabu.to_string_lossy().into_owned();
    let f = id_of(
        lib.upsert_file(&NewLocalFile {
            folder_id: folder,
            path: &ordet_path,
            size_bytes: 1234,
            modified_at: None,
        })
        .await
        .unwrap(),
    );
    lib.upsert_file(&NewLocalFile {
        folder_id: folder,
        path: &tabu_path,
        size_bytes: 99,
        modified_at: None,
    })
    .await
    .unwrap();
    lib.set_match(
        f,
        &FileMatch {
            media_item_id: film,
            confidence: 1.0,
            method: MatchMethod::Filename,
            covers: 1,
            confirmed: false,
        },
    )
    .await
    .unwrap();

    let before = entries(&db).await.unwrap();
    let ordet_entry = before
        .iter()
        .find(|e| e.name == "Ordet (1955).mkv")
        .expect("Ordet listed");
    assert_eq!(ordet_entry.size, 1234);
    assert!(ordet_entry
        .poster
        .as_ref()
        .is_some_and(|p| p.ends_with("poster.jpg")));
    assert!(!ordet_entry.watched);
    let tabu_entry = before
        .iter()
        .find(|e| e.name == "Tabu.mp4")
        .expect("Tabu listed");
    assert_eq!(
        (tabu_entry.poster.clone(), tabu_entry.watched),
        (None, false)
    );

    let profiles = ProfileRepository::new(&db);
    let me = profiles.create("Ada", true).await.unwrap();
    profiles
        .record_viewing(me, film, 5_000, true, 5_000)
        .await
        .unwrap();
    assert!(entries(&db)
        .await
        .unwrap()
        .iter()
        .any(|e| e.name == "Ordet (1955).mkv" && e.watched));

    std::fs::remove_file(&tabu).unwrap();
    assert!(
        !entries(&db)
            .await
            .unwrap()
            .iter()
            .any(|e| e.name == "Tabu.mp4"),
        "a file gone from disk is left out"
    );
}
