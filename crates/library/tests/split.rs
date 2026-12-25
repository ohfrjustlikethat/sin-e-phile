//! Appendix F, I30 (D85): Twin Peaks' 2017 run, its own series on IMDb and season 3 on TMDB and in people's file
//! names, placed on its episodes through TMDB's numbering (here a stand-in for TMDB).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use sinephile_library::split::place;
use sinephile_persistence::repositories::{
    EpisodeRepository, FileMatch, LibraryRepository, MatchMethod, MediaRepository, NewLocalFile,
    Probe, SearchRepository, Upserted,
};
use sinephile_persistence::{Db, IdSource, MediaKind, NewMediaItem};

fn no_probe(_: &std::path::Path) -> Option<Probe> {
    None
}

async fn series(db: &Db, title: &str, year: i64, votes: i64, imdb: &str) -> i64 {
    let id = MediaRepository::new(db)
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Series),
            primary_title: title.into(),
            release_year: Some(year),
            rating_votes: Some(votes),
            ..Default::default()
        })
        .await
        .unwrap();
    sqlx::query("UPDATE titles SET normalised = ? WHERE media_item_id = ?")
        .bind(title.to_lowercase())
        .bind(id)
        .execute(db.pool())
        .await
        .unwrap();
    SearchRepository::new(db)
        .index_item(id, title, "", "", "")
        .await
        .unwrap();
    MediaRepository::new(db)
        .add_external_id(id, IdSource::Imdb, imdb, 1.0)
        .await
        .unwrap();
    EpisodeRepository::new(db)
        .create_series(id, false)
        .await
        .unwrap();
    id
}

async fn episode(db: &Db, series: i64, season: i64, n: i64, imdb: &str) -> i64 {
    let episodes = EpisodeRepository::new(db);
    let s = match episodes
        .seasons(series)
        .await
        .unwrap()
        .iter()
        .any(|(x, _)| *x == Some(season))
    {
        true => None,
        false => Some(episodes.create_season(series, season, None).await.unwrap()),
    };
    let id = MediaRepository::new(db)
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Episode),
            primary_title: format!("S{season}E{n}"),
            ..Default::default()
        })
        .await
        .unwrap();
    // The season row is found again by number when it exists.
    let season_id = match s {
        Some(s) => s,
        None => {
            sqlx::query_scalar("SELECT id FROM seasons WHERE series_id = ? AND season_number = ?")
                .bind(series)
                .bind(season)
                .fetch_one(db.pool())
                .await
                .unwrap()
        }
    };
    episodes
        .create_episode(id, series, Some(season_id), Some(season), Some(n), None)
        .await
        .unwrap();
    MediaRepository::new(db)
        .add_external_id(id, IdSource::Imdb, imdb, 1.0)
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn a_season_imdb_splits_off_is_placed_by_tmdbs_numbering() {
    let dir = tempfile::TempDir::new().unwrap();
    let db = Db::in_memory().await.unwrap();
    let old = series(&db, "Twin Peaks", 1990, 300_000, "tt0000900").await;
    let new = series(&db, "Twin Peaks", 2017, 100_000, "tt0000917").await;
    episode(&db, old, 1, 1, "tt0000911").await;
    episode(&db, old, 2, 1, "tt0000921").await;
    let part1 = episode(&db, new, 1, 1, "tt0000101").await;
    let part2 = episode(&db, new, 1, 2, "tt0000102").await;

    let library = LibraryRepository::new(&db);
    let folder = library
        .add_folder(&dir.path().to_string_lossy())
        .await
        .unwrap();
    let file = |name: &'static str| {
        let library = &library;
        let path = dir.path().join("Twin Peaks").join(name);
        async move {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"0").unwrap();
            let path = path.to_string_lossy().into_owned();
            let Upserted::New(id) = library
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
            // As identification left it: the 1990 series, no episode.
            library
                .set_match(
                    id,
                    &FileMatch {
                        media_item_id: old,
                        confidence: 1.0,
                        method: MatchMethod::Filename,
                        covers: 1,
                        confirmed: false,
                    },
                )
                .await
                .unwrap();
            id
        }
    };
    let s3e1 = file("Twin.Peaks.S03E01.mkv").await;
    let s3e2 = file("Twin.Peaks.S03E02.mkv").await;
    let gap = file("Twin.Peaks.S02E09.mkv").await;

    let asked = AtomicUsize::new(0);
    let seen = Mutex::new(Vec::new());
    let tmdb = |imdb: String, season: i64| {
        asked.fetch_add(1, Ordering::SeqCst);
        seen.lock().unwrap().push((imdb, season));
        async move {
            Some(vec![
                (1, Some("tt0000101".to_string())),
                (2, Some("tt0000102".to_string())),
                (3, None),
            ])
        }
    };
    assert_eq!(place(&db, no_probe, &tmdb).await.unwrap(), 2);
    assert_eq!(
        seen.lock().unwrap().clone(),
        vec![("tt0000900".to_string(), 3)],
        "season 3 only: season 2 is IMDb's own"
    );
    assert_eq!(
        library.match_of(s3e1).await.unwrap().unwrap().media_item_id,
        part1
    );
    assert_eq!(
        library.match_of(s3e2).await.unwrap().unwrap().media_item_id,
        part2
    );
    assert_eq!(
        library.match_of(gap).await.unwrap().unwrap().media_item_id,
        old,
        "a gap stays on the series"
    );

    assert_eq!(place(&db, no_probe, &tmdb).await.unwrap(), 0);
    assert_eq!(asked.load(Ordering::SeqCst), 1, "mapped once");
}
