//! Back up and restore (Phase 20, Appendix F, I58).

use sinephile_persistence::backup::{self, copies, daily, KEEP};
use sinephile_persistence::model::{IdSource, MediaKind, NewMediaItem};
use sinephile_persistence::repositories::{
    CredentialRepository, ListRef, ListRepository, MediaRepository, NewProfile, ProfileRepository,
};
use sinephile_persistence::{Archiver, Db};

/// A catalogue both installations hold: the same films by IMDb id, in a different insertion order.
async fn catalogue(db: &Db, reverse: bool) -> Vec<i64> {
    let media = MediaRepository::new(db);
    let mut films = vec![
        ("tt0018455", "Sunrise", 1927),
        ("tt0022458", "Tabu", 1931),
        ("tt0048452", "Ordet", 1955),
    ];
    if reverse {
        films.reverse();
    }
    let mut ids = Vec::new();
    for (tt, t, y) in &films {
        let id = media.insert(&NewMediaItem::film(*t, *y)).await.unwrap();
        media
            .add_external_id(id, IdSource::Imdb, tt, 1.0)
            .await
            .unwrap();
        ids.push(id);
    }
    let show = media
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Series),
            ..NewMediaItem::film("Twin Peaks", 1990)
        })
        .await
        .unwrap();
    media
        .add_external_id(show, IdSource::Imdb, "tt0098936", 1.0)
        .await
        .unwrap();
    if reverse {
        ids.reverse();
    }
    ids.push(show);
    ids
}

#[tokio::test]
async fn a_backup_restores_every_profile_into_another_installation() {
    let a = Db::in_memory().await.unwrap();
    let ids = catalogue(&a, false).await;
    let (sunrise, tabu, ordet, peaks) = (ids[0], ids[1], ids[2], ids[3]);
    let profiles = ProfileRepository::new(&a);
    let ada = profiles
        .create_with(&NewProfile {
            name: "Ada",
            avatar_colour: Some("slate"),
            is_kids: false,
            kids_limit: None,
        })
        .await
        .unwrap();
    let kid = profiles
        .create_with(&NewProfile {
            name: "Mina",
            avatar_colour: None,
            is_kids: true,
            kids_limit: Some("PG"),
        })
        .await
        .unwrap();
    profiles
        .record_watch_at(ada, sunrise, 5_000, true, "2026-01-01 20:00:00")
        .await
        .unwrap();
    profiles
        .rate_at(
            ada,
            sunrise,
            9,
            "2026-01-02T10:00:00Z",
            "2026-03-04T00:00:00Z",
        )
        .await
        .unwrap();
    profiles.rate_season(ada, peaks, 2, Some(7)).await.unwrap();
    profiles.add_to_watchlist(ada, tabu, None).await.unwrap();
    profiles.add_to_watchlist(ada, ordet, None).await.unwrap();
    let lists = ListRepository::new(&a);
    lists
        .move_entry(ada, ListRef::Watchlist, tabu, 0)
        .await
        .unwrap();
    lists
        .set_entry(ada, ListRef::Watchlist, tabu, 3, Some("with Mia"))
        .await
        .unwrap();
    let silent = lists
        .create_list(ada, "Silent", Some("before sound"))
        .await
        .unwrap();
    lists.add_to_list(ada, silent, tabu).await.unwrap();
    lists.add_to_list(ada, silent, sunrise).await.unwrap();
    lists
        .set_entry(ada, ListRef::Named(silent), sunrise, 2, Some("the lake"))
        .await
        .unwrap();
    lists
        .set_tags(ada, sunrise, &["Murnau".into()])
        .await
        .unwrap();
    CredentialRepository::new(&a)
        .set(ada, "lists.tonight_ends", "1380")
        .await
        .unwrap();
    CredentialRepository::new(&a)
        .set_secret(ada, "trakt.tokens", "{\"secret\":1}")
        .await
        .unwrap();
    profiles.add_to_watchlist(kid, ordet, None).await.unwrap();

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("backup.json");
    backup::write(
        &file,
        &backup::make(&a, "2026-12-25T10:00:00Z").await.unwrap(),
    )
    .unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("secret"), "never a secret");
    assert!(
        !text.contains("primary_title_index") && text.contains("tt0018455"),
        "items by external id"
    );

    // Another installation: the same films under other internal ids, one profile already there.
    let b = Db::in_memory().await.unwrap();
    let bids = catalogue(&b, true).await;
    let (b_sunrise, b_tabu, b_ordet, b_peaks) = (bids[0], bids[1], bids[2], bids[3]);
    assert_ne!(b_sunrise, sunrise, "different internal ids");
    let bp = ProfileRepository::new(&b);
    bp.create("Ada", true).await.unwrap();
    let got = backup::restore(&b, &backup::read(&file).unwrap())
        .await
        .unwrap();
    assert_eq!(
        got.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(),
        vec!["Ada", "Mina"]
    );
    let all = bp.all().await.unwrap();
    let b_ada = all.iter().find(|p| p.name == "Ada").unwrap().id;
    let b_kid = all.iter().find(|p| p.name == "Mina").unwrap();
    assert!(b_kid.is_kids && b_kid.kids_limit.as_deref() == Some("PG"));
    assert_eq!(bp.rating(b_ada, b_sunrise).await.unwrap(), Some(9));
    assert_eq!(bp.viewings(b_ada).await.unwrap().len(), 1);
    let bl = ListRepository::new(&b);
    let w = bl.entries(b_ada, ListRef::Watchlist).await.unwrap();
    assert_eq!(
        w.iter().map(|e| e.media_item_id).collect::<Vec<_>>(),
        vec![b_tabu, b_ordet],
        "the person's order"
    );
    assert_eq!((w[0].priority, w[0].note.as_deref()), (3, Some("with Mia")));
    let named = bl.lists(b_ada).await.unwrap();
    assert_eq!(
        (
            named[0].name.as_str(),
            named[0].description.as_deref(),
            named[0].count
        ),
        ("Silent", Some("before sound"), 2)
    );
    let entries = bl
        .entries(b_ada, ListRef::Named(named[0].id))
        .await
        .unwrap();
    assert_eq!(entries[1].note.as_deref(), Some("the lake"));
    assert_eq!(entries[1].tags, vec!["Murnau".to_string()]);
    assert_eq!(
        CredentialRepository::new(&b)
            .get(b_ada, "lists.tonight_ends")
            .await
            .unwrap()
            .as_deref(),
        Some("1380")
    );
    let season: Option<i64> = sqlx::query_scalar(
        "SELECT halves FROM season_ratings WHERE profile_id = ? AND series_id = ? AND season = 2",
    )
    .bind(b_ada)
    .bind(b_peaks)
    .fetch_optional(b.pool())
    .await
    .unwrap();
    assert_eq!(season, Some(7));
    // An imported rating comes back with the day it was given and the day this app learnt it (migration 0042), so the
    // taste model reads it as it did before the backup.
    assert_eq!(
        bp.ratings_stored(b_ada).await.unwrap()[0].2,
        "2026-01-02T10:00:00Z"
    );
    assert_eq!(
        bp.ratings(b_ada).await.unwrap()[0].2,
        "2026-03-04T00:00:00Z"
    );
    assert_eq!(
        bl.entries(b_kid.id, ListRef::Watchlist).await.unwrap()[0].media_item_id,
        b_ordet
    );

    // Restored twice: nothing doubles.
    backup::restore(&b, &backup::read(&file).unwrap())
        .await
        .unwrap();
    assert_eq!(bp.viewings(b_ada).await.unwrap().len(), 1);
    assert_eq!(bl.lists(b_ada).await.unwrap().len(), 1);
}

#[tokio::test]
async fn an_archive_written_before_version_two_still_restores() {
    let db = Db::in_memory().await.unwrap();
    let ids = catalogue(&db, false).await;
    let me = ProfileRepository::new(&db)
        .create("Ada", true)
        .await
        .unwrap();
    let v1 = r#"{"version":1,"profile_name":"Ada","exported_at":"2026-11-01T00:00:00Z",
      "watch_events":[{"item":{"source":"imdb","external_id":"tt0018455","title":"Sunrise"},"watched_seconds":5000,"completed":true,"started_at":"2026-10-01 20:00:00"}],
      "positions":[],"watchlist":[{"item":{"source":"imdb","external_id":"tt0022458","title":"Tabu"},"reason":null,"added_at":"2026-10-02 10:00:00"}],
      "settings":[],"unreferenceable_items":[]}"#;
    let archive = serde_json::from_str(v1).unwrap();
    let s = Archiver::new(&db).import(me, &archive).await.unwrap();
    assert_eq!((s.watch_events, s.watchlist, s.ratings), (1, 1, 0));
    assert_eq!(
        ProfileRepository::new(&db).watchlist(me).await.unwrap(),
        vec![ids[1]]
    );
}

#[tokio::test]
async fn a_copy_a_day_and_only_the_newest_seven_kept() {
    let db = Db::in_memory().await.unwrap();
    ProfileRepository::new(&db)
        .create("Ada", true)
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    for d in 1..=9 {
        let day = format!("2026-12-{d:02}");
        assert!(daily(&db, dir.path(), &day, &format!("{day}T03:00:00Z"))
            .await
            .unwrap()
            .is_some());
    }
    // Asked again the same day: no second copy.
    assert!(daily(&db, dir.path(), "2026-12-09", "2026-12-09T15:00:00Z")
        .await
        .unwrap()
        .is_none());
    let kept = copies(dir.path());
    assert_eq!(kept.len(), KEEP);
    assert_eq!(
        (kept[0].1.as_str(), kept[KEEP - 1].1.as_str()),
        ("2026-12-09", "2026-12-03")
    );
}

#[tokio::test]
async fn the_database_checks_sound() {
    let db = Db::in_memory().await.unwrap();
    assert!(db.quick_check().await.unwrap().is_empty());
}
