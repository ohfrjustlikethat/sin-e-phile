//! Every repository method, against a freshly migrated database.
//!
//! **This test is the compensating control for not using sqlx's compile-time
//! `query!` macros** (ADR-0026). It is not a nice-to-have and it is not a summary of
//! the methods that happened to be convenient to call.
//!
//! What it replaces: a typo'd column name, a renamed table, or a query the schema no
//! longer supports would be a compile error with the macros. Here it is a test
//! failure — slightly later, but automatic, and with no `cargo sqlx prepare` ritual
//! after every schema change.
//!
//! It is strictly better than the macros in one respect: every query runs against the
//! **actual migrated schema**, so a migration that forgot a column the code expects
//! fails here. `query!` checks against whatever database `prepare` was last pointed
//! at, which may be neither the schema in the migrations nor the one in production.
//!
//! **STANDING REQUIREMENT (ADR-0026): a new repository method without a line in this
//! file does not pass review.** A method missing from here has no protection at all,
//! and its absence is invisible.

use sinephile_persistence::archive::Archiver;
use sinephile_persistence::model::EpisodeNumbering;
use sinephile_persistence::repositories::profiles::PlaybackPosition;
use sinephile_persistence::repositories::{
    BackfillRepository, CatalogueRepository, CredentialRepository, DirectLinkRepository,
    EpisodeRepository, MatchReason, MediaRepository, NewProfile, ProfileRepository, Readiness,
    Sample, SearchRepository, SourceRepository, TmdbAccess, WikipediaRepository,
};
use sinephile_persistence::repositories::{CachedSubtitle, QuotaDay, SubtitleRepository};
use sinephile_persistence::{Db, IdSource, MediaKind, NewMediaItem, TitleVariant};

/// Exercise every public method on `MediaRepository`.
#[tokio::test]
async fn media_repository_surface() {
    let db = Db::in_memory().await.expect("open");
    let repo = MediaRepository::new(&db);

    // insert
    let film = repo
        .insert(&NewMediaItem::film("Seven Samurai", 1954))
        .await
        .expect("insert");

    // insert_many
    let many = repo
        .insert_many(&[
            NewMediaItem::film("Rashomon", 1950),
            NewMediaItem::film("Ikiru", 1952),
        ])
        .await
        .expect("insert_many");
    assert_eq!(many.len(), 2);

    // add_external_id — both the insert and the ON CONFLICT update path
    repo.add_external_id(film, IdSource::Imdb, "tt0047478", 1.0)
        .await
        .expect("add_external_id");
    repo.add_external_id(film, IdSource::Imdb, "tt0047478", 0.9)
        .await
        .expect("add_external_id (conflict path)");

    // add_title — insert and ON CONFLICT DO NOTHING
    repo.add_title(film, "七人の侍", TitleVariant::Native, Some("ja"))
        .await
        .expect("add_title");
    repo.add_title(film, "七人の侍", TitleVariant::Native, Some("ja"))
        .await
        .expect("add_title (conflict path)");

    // by_id
    let found = repo.by_id(film).await.expect("by_id").expect("exists");
    assert_eq!(found.primary_title, "Seven Samurai");
    assert!(repo.by_id(999_999).await.expect("by_id miss").is_none());

    // most_voted_titles: films and series by votes, never an episode, never one with no votes (a catalogue of its
    // own, so the counts below are unchanged)
    {
        let own = Db::in_memory().await.unwrap();
        let voted = MediaRepository::new(&own);
        for (title, votes) in [
            ("Ran", Some(350_000)),
            ("Ikiru", Some(90_000)),
            ("Unrated", None),
        ] {
            voted
                .insert(&NewMediaItem {
                    rating_votes: votes,
                    ..NewMediaItem::film(title, 1985)
                })
                .await
                .expect("insert");
        }
        let titles = voted
            .most_voted_titles(10)
            .await
            .expect("most_voted_titles");
        assert_eq!(titles, vec!["Ran".to_string(), "Ikiru".to_string()]);
        assert!(voted.most_voted_titles(0).await.unwrap().is_empty());
    }

    // by_external_id
    assert!(repo
        .by_external_id(IdSource::Imdb, "tt0047478")
        .await
        .expect("by_external_id")
        .is_some());
    assert!(repo
        .by_external_id(IdSource::Tmdb, "nope")
        .await
        .expect("by_external_id miss")
        .is_none());

    // by_exact_title
    assert_eq!(
        repo.by_exact_title("seven samurai")
            .await
            .expect("by_exact_title")
            .len(),
        1,
        "the lookup is case-insensitive"
    );

    // titles_for
    let titles = repo.titles_for(film).await.expect("titles_for");
    assert!(titles.len() >= 2, "primary plus the native variant");

    // count
    assert_eq!(repo.count().await.expect("count"), 3);

    // suitable_for_children — filed for children or family, and nothing excluded
    let genre = |name: &'static str, item: i64| {
        let db = db.clone();
        async move {
            sqlx::query("INSERT INTO genres (name) VALUES (?) ON CONFLICT DO NOTHING")
                .bind(name)
                .execute(db.pool())
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO media_genres (media_item_id, genre_id)
                 SELECT ?, id FROM genres WHERE name = ?",
            )
            .bind(item)
            .bind(name)
            .execute(db.pool())
            .await
            .unwrap();
        }
    };
    let toy = repo
        .insert(&NewMediaItem::film("Toy Story", 1995))
        .await
        .unwrap();
    let paddington = repo
        .insert(&NewMediaItem::film("Paddington", 2014))
        .await
        .unwrap();
    let party = repo
        .insert(&NewMediaItem::film("Sausage Party", 2016))
        .await
        .unwrap();
    let scary = repo
        .insert(&NewMediaItem::film("Goosebumps", 2015))
        .await
        .unwrap();
    for g in ["Animation", "Comedy", "Children"] {
        genre(g, toy).await;
    }
    genre("Family", paddington).await;
    for g in ["Animation", "Comedy"] {
        genre(g, party).await;
    }
    for g in ["Family", "Horror"] {
        genre(g, scary).await;
    }
    let ok = repo
        .suitable_for_children(&[toy, paddington, party, scary, film])
        .await
        .expect("suitable_for_children");
    assert_eq!(ok, [toy, paddington].into_iter().collect());
    assert!(repo.suitable_for_children(&[]).await.unwrap().is_empty());

    // genres — by name, in order; none is empty, not an error
    assert_eq!(
        repo.genres(toy).await.expect("genres"),
        vec!["Animation", "Children", "Comedy"]
    );
    assert!(repo.genres(film).await.unwrap().is_empty());
    let of = repo.genres_of(&[film, toy]).await.unwrap();
    assert_eq!(of.len(), 1);
    assert_eq!(of[&toy], repo.genres(toy).await.unwrap());

    // titles_released_between — films and series only, every name, in the years given
    let near = repo
        .titles_released_between(2014, 2016)
        .await
        .expect("titles_released_between");
    assert!(near
        .iter()
        .any(|(id, t, y, _)| *id == paddington && t == "Paddington" && *y == 2014));
    assert!(near.iter().all(|(_, _, y, _)| (2014..=2016).contains(y)));
    assert!(!near.iter().any(|(id, ..)| *id == toy), "1995 is outside");

    // most_voted_films — films only, by votes; nothing without votes
    let famous = repo
        .insert(&NewMediaItem {
            rating_votes: Some(900_000),
            ..NewMediaItem::film("Heat", 1995)
        })
        .await
        .unwrap();
    let known = repo
        .insert(&NewMediaItem {
            rating_votes: Some(1_000),
            ..NewMediaItem::film("Thief", 1981)
        })
        .await
        .unwrap();
    assert_eq!(
        repo.most_voted_films(2).await.expect("most_voted_films"),
        vec![famous, known]
    );
    // most_voted_with_votes — ids with their votes, most first
    let pool = repo
        .most_voted_with_votes(2)
        .await
        .expect("most_voted_with_votes");
    assert_eq!(pool, vec![(famous, 900_000), (known, 1_000)]);
    // new_releases — this year's (here: 1990 on) with enough votes, most first
    assert_eq!(
        repo.new_releases(1990, 500, 5).await.expect("new_releases"),
        vec![(famous, 900_000)]
    );
    assert!(repo
        .new_releases(1990, 1_000_000, 5)
        .await
        .unwrap()
        .is_empty());

    // most_voted_of — one kind, by votes, optionally one genre (Phase 16's catalogue rails)
    assert_eq!(
        repo.most_voted_of(false, None, 2)
            .await
            .expect("most_voted_of"),
        vec![famous, known]
    );
    assert!(
        repo.most_voted_of(true, None, 5).await.unwrap().is_empty(),
        "no shows with votes here"
    );
    genre("Crime", known).await;
    assert_eq!(
        repo.most_voted_of(false, Some("Crime"), 5).await.unwrap(),
        vec![known],
        "only the genre asked for"
    );
    // new_of — one kind, from a year, with enough votes
    assert_eq!(
        repo.new_of(false, 1990, 500, 5).await.expect("new_of"),
        vec![famous]
    );
    assert!(repo.new_of(true, 1990, 500, 5).await.unwrap().is_empty());

    // most_voted_films_between — only the years asked for
    assert_eq!(
        repo.most_voted_films_between(1980, 1989, 5)
            .await
            .expect("most_voted_films_between"),
        vec![known]
    );
}

/// Exercise every public method on `EpisodeRepository`.
#[tokio::test]
async fn episode_repository_surface() {
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let repo = EpisodeRepository::new(&db);

    let series = media
        .insert(&NewMediaItem {
            kind: Some(MediaKind::AnimeSeries),
            primary_title: "A Series".into(),
            ..Default::default()
        })
        .await
        .expect("series item");

    // create_series — insert and ON CONFLICT update
    repo.create_series(series, true)
        .await
        .expect("create_series");
    repo.create_series(series, false)
        .await
        .expect("create_series (conflict path)");

    // create_season — insert and ON CONFLICT update
    let season = repo
        .create_season(series, 1, Some("First"))
        .await
        .expect("create_season");
    let same = repo
        .create_season(series, 1, Some("Renamed"))
        .await
        .expect("create_season (conflict path)");
    assert_eq!(season, same, "the same season, not a second one");

    let episode = media
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Episode),
            primary_title: "An Episode".into(),
            ..Default::default()
        })
        .await
        .expect("episode item");

    // create_episode
    repo.create_episode(episode, series, Some(season), Some(1), Some(3), Some(3))
        .await
        .expect("create_episode");

    // set_numbering — insert and ON CONFLICT update
    let numbering = EpisodeNumbering {
        episode_id: episode,
        source: IdSource::Tvdb,
        season_number: Some(1),
        episode_number: Some(3),
        absolute_number: None,
        series_id: None,
    };
    repo.set_numbering(&numbering).await.expect("set_numbering");
    repo.set_numbering(&numbering)
        .await
        .expect("set_numbering (conflict path)");

    // resolve_seasonal — source-exact path, own-numbering fallback, and a miss
    assert!(repo
        .resolve_seasonal(series, IdSource::Tvdb, 1, 3)
        .await
        .expect("resolve_seasonal")
        .is_some());
    assert!(repo
        .resolve_seasonal(series, IdSource::Tmdb, 1, 3)
        .await
        .expect("resolve_seasonal fallback")
        .is_some());
    assert!(repo
        .resolve_seasonal(series, IdSource::Tvdb, 9, 9)
        .await
        .expect("resolve_seasonal miss")
        .is_none());

    // resolve_absolute — with a source, without one, and a miss
    assert!(repo
        .resolve_absolute(series, Some(IdSource::Tvdb), 3)
        .await
        .expect("resolve_absolute with source")
        .is_some());
    assert!(repo
        .resolve_absolute(series, None, 3)
        .await
        .expect("resolve_absolute without source")
        .is_some());
    assert!(repo
        .resolve_absolute(series, None, 999)
        .await
        .expect("resolve_absolute miss")
        .is_none());

    // seasons / episodes_of / next_after / previous_before (Phase 11)
    let mk = |title: &'static str| NewMediaItem {
        kind: Some(MediaKind::Episode),
        primary_title: title.into(),
        ..Default::default()
    };
    let s1e4 = media.insert(&mk("S1E4")).await.unwrap();
    let s2e1 = media.insert(&mk("S2E1")).await.unwrap();
    let season2 = repo.create_season(series, 2, None).await.unwrap();
    repo.create_episode(s1e4, series, Some(season), Some(1), Some(4), None)
        .await
        .unwrap();
    repo.create_episode(s2e1, series, Some(season2), Some(2), Some(1), None)
        .await
        .unwrap();
    assert_eq!(
        repo.seasons(series).await.expect("seasons"),
        [(Some(1), 2), (Some(2), 1)]
    );
    // new_episodes — nothing followed yet by this profile, so nothing new
    let viewer = ProfileRepository::new(&db).ensure_default().await.unwrap();
    assert!(repo
        .new_episodes(viewer, 30, 0, 10)
        .await
        .expect("new_episodes")
        .is_empty());
    // followed (watchlist): its newest episode added this month, one row for the series
    sqlx::query("INSERT INTO watchlist_items (profile_id, media_item_id) VALUES (?, ?)")
        .bind(viewer)
        .bind(series)
        .execute(db.pool())
        .await
        .unwrap();
    let fresh = repo.new_episodes(viewer, 30, 0, 10).await.unwrap();
    assert_eq!(fresh, vec![(series, s2e1, Some(2), Some(1))]);
    let first = repo
        .episodes_of(series, Some(1))
        .await
        .expect("episodes_of");
    assert_eq!(
        first.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(),
        ["An Episode", "S1E4"]
    );
    assert!(repo.episodes_of(series, None).await.unwrap().is_empty());
    // Across the season boundary, both ways; nothing past the ends.
    assert_eq!(
        repo.next_after(s1e4)
            .await
            .expect("next_after")
            .map(|e| e.media_item_id),
        Some(s2e1)
    );
    assert_eq!(repo.next_after(s2e1).await.unwrap(), None);
    assert_eq!(
        repo.previous_before(s2e1)
            .await
            .expect("previous_before")
            .map(|e| e.media_item_id),
        Some(s1e4)
    );
    assert_eq!(repo.previous_before(episode).await.unwrap(), None);
    // placement
    assert_eq!(
        repo.placement(s2e1).await.expect("placement"),
        Some((series, Some(2), Some(1)))
    );
    assert_eq!(
        repo.placement(series).await.unwrap(),
        None,
        "not an episode"
    );
    // how_many_of: the episodes of each; one with none is not named
    assert_eq!(
        repo.how_many_of(&[series, s1e4]).await.unwrap(),
        [(series, 3)]
    );

    // series_of_many: each episode's series; what is not an episode is left out
    let mut of = repo.series_of_many(&[s2e1, series, s1e4]).await.unwrap();
    of.sort_unstable();
    let mut want = vec![(s2e1, series), (s1e4, series)];
    want.sort_unstable();
    assert_eq!(of, want);
    assert!(repo.series_of_many(&[]).await.unwrap().is_empty());

    // set_next_airing / next_airing — no episode row needed; the newest replaces
    assert_eq!(repo.next_airing(series).await.expect("next_airing"), None);
    repo.set_next_airing(series, 7, 1_794_200_000)
        .await
        .expect("set");
    repo.set_next_airing(series, 8, 1_794_800_000)
        .await
        .expect("replace");
    assert_eq!(
        repo.next_airing(series).await.unwrap(),
        Some((8, 1_794_800_000))
    );

    // numberings_for
    assert_eq!(
        repo.numberings_for(episode)
            .await
            .expect("numberings_for")
            .len(),
        1
    );

    // set_watched / finished_in_season (Appendix F, I21): a season, a series, a title.
    use sinephile_persistence::repositories::WatchScope;
    let profiles = ProfileRepository::new(&db);
    let season_one = WatchScope::Season {
        series,
        season: Some(1),
    };
    assert!(profiles
        .finished_in_season(viewer, series, Some(1))
        .await
        .expect("finished_in_season")
        .is_empty());
    assert_eq!(
        profiles
            .set_watched(viewer, season_one, true)
            .await
            .expect("set_watched (a season)"),
        2,
        "season 1's two episodes, not season 2's"
    );
    assert_eq!(
        profiles
            .finished_in_season(viewer, series, Some(1))
            .await
            .unwrap()
            .len(),
        2
    );
    assert!(profiles
        .finished_in_season(viewer, series, Some(2))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        profiles
            .set_watched(viewer, season_one, true)
            .await
            .unwrap(),
        0,
        "marking again records no second viewing"
    );
    assert_eq!(
        profiles
            .set_watched(viewer, WatchScope::Series(series), true)
            .await
            .expect("set_watched (a series)"),
        1,
        "only the episode not yet watched"
    );
    assert!(profiles.finished(viewer, s2e1).await.unwrap());
    // Unwatched: the viewing goes, and so does the place it was left at.
    let part_way = PlaybackPosition {
        media_item_id: s2e1,
        position_seconds: 10,
        duration_seconds: Some(100),
        audio_language: None,
        subtitle_language: None,
    };
    profiles.save_position(viewer, &part_way).await.unwrap();
    assert_eq!(
        profiles
            .set_watched(viewer, WatchScope::Title(s2e1), false)
            .await
            .expect("set_watched (a title, unwatched)"),
        1
    );
    assert!(!profiles.finished(viewer, s2e1).await.unwrap());
    assert!(profiles.position(viewer, s2e1).await.unwrap().is_none());
    // Watched: a part-played title leaves Continue watching.
    profiles.save_position(viewer, &part_way).await.unwrap();
    assert_eq!(
        profiles
            .set_watched(viewer, WatchScope::Title(s2e1), true)
            .await
            .unwrap(),
        1
    );
    assert!(profiles
        .continue_watching(viewer, 10)
        .await
        .unwrap()
        .iter()
        .all(|p| p.media_item_id != s2e1));
    assert_eq!(
        profiles
            .set_watched(viewer, WatchScope::Series(series), false)
            .await
            .unwrap(),
        3,
        "unwatching the series clears all three episodes"
    );
}

/// Exercise every public method on `ProfileRepository`.
#[tokio::test]
async fn profile_repository_surface() {
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let repo = ProfileRepository::new(&db);

    let film = media
        .insert(&NewMediaItem::film("Tokyo Story", 1953))
        .await
        .expect("film");

    // create — including the demote-the-incumbent path
    let first = repo.create("First", true).await.expect("create");

    // rate / rating (Phase 11; half stars, ADR-0056) — replace, clear, refuse out of range
    assert_eq!(repo.rating(first, film).await.expect("rating"), None);
    repo.rate(first, film, Some(8)).await.expect("rate");
    repo.rate(first, film, Some(9))
        .await
        .expect("rate again, four and a half");
    assert_eq!(repo.rating(first, film).await.unwrap(), Some(9));
    assert!(repo.rate(first, film, Some(11)).await.is_err());
    assert!(repo.rate(first, film, Some(0)).await.is_err());
    repo.rate(first, film, None).await.expect("clear");
    assert_eq!(repo.rating(first, film).await.unwrap(), None);
    let second = repo
        .create("Second", true)
        .await
        .expect("create (demotes first)");

    // default_profile
    let default = repo
        .default_profile()
        .await
        .expect("default_profile")
        .expect("there is one");
    assert_eq!(default.id, second, "the newer default won");
    assert_ne!(default.id, first);

    // all
    assert_eq!(repo.all().await.expect("all").len(), 2);

    // finished — neither yet, then by a position past 95%, then by a completed watch
    let other = media
        .insert(&NewMediaItem::film("Floating Weeds", 1959))
        .await
        .expect("film");
    assert!(!repo.finished(second, film).await.expect("finished"));
    repo.save_position(
        second,
        &PlaybackPosition {
            media_item_id: other,
            position_seconds: 7_800,
            duration_seconds: Some(8_000),
            audio_language: None,
            subtitle_language: None,
        },
    )
    .await
    .expect("near the end");
    assert!(repo.finished(second, other).await.unwrap(), "past 95%");
    assert!(
        !repo.finished(first, other).await.unwrap(),
        "another profile's"
    );

    // record_watch_at — dated, and once per moment
    assert!(repo
        .record_watch_at(second, other, 5_400, true, "2019-04-02 00:00:00")
        .await
        .expect("record_watch_at"));
    assert!(
        !repo
            .record_watch_at(second, other, 5_400, true, "2019-04-02 00:00:00")
            .await
            .unwrap(),
        "the same watch imported again is not new"
    );
    assert!(
        repo.record_watch_at(second, other, 5_400, true, "2021-01-09 00:00:00")
            .await
            .unwrap(),
        "a rewatch on another day is"
    );

    // record_watch
    repo.record_watch(second, film, 3_000, true)
        .await
        .expect("record_watch");
    assert!(
        repo.finished(second, film).await.unwrap(),
        "a completed watch"
    );

    // record_viewing / viewings — the stopping point kept (Phase 15)
    repo.record_viewing(first, film, 300, false, 310)
        .await
        .expect("record_viewing");
    let seen = repo.viewings(first).await.expect("viewings");
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (
            seen[0].watched_seconds,
            seen[0].completed,
            seen[0].stopped_at_seconds
        ),
        (300, false, Some(310))
    );
    assert!(repo.viewings(9_999).await.unwrap().is_empty());

    // signal_fingerprint — moves with a viewing, a rating and the watchlist
    let f0 = repo
        .signal_fingerprint(first)
        .await
        .expect("signal_fingerprint");
    repo.rate(first, film, Some(4)).await.unwrap();
    let f1 = repo.signal_fingerprint(first).await.unwrap();
    assert_ne!(f0, f1, "a rating moves it");
    repo.rate(first, film, Some(2)).await.unwrap();
    assert_ne!(
        repo.signal_fingerprint(first).await.unwrap(),
        f1,
        "so does changing one"
    );
    repo.rate(first, film, None).await.unwrap();
    assert_eq!(
        repo.signal_fingerprint(first).await.unwrap(),
        f0,
        "and clearing it puts it back"
    );
    // A dismissal moves it too (Phase 18: "not for me" is a taste signal).
    let discovery = sinephile_persistence::repositories::DiscoveryRepository::new(&db);
    discovery
        .dismiss(first, film, "not_for_me", "evening")
        .await
        .unwrap();
    assert_ne!(
        repo.signal_fingerprint(first).await.unwrap(),
        f0,
        "a dismissal moves it"
    );
    discovery.undismiss(first, film).await.unwrap();
    assert_eq!(repo.signal_fingerprint(first).await.unwrap(), f0);

    // home_fingerprint (B20) — moves with what Home shows beyond the taste signals: how far
    // into a title, Continue watching's removals, the profile's settings; and with a rating
    let h0 = repo
        .home_fingerprint(first)
        .await
        .expect("home_fingerprint");
    assert_eq!(repo.home_fingerprint(first).await.unwrap(), h0, "stable");
    let mut part = PlaybackPosition {
        media_item_id: film,
        position_seconds: 30,
        duration_seconds: Some(600),
        audio_language: None,
        subtitle_language: None,
    };
    repo.save_position(first, &part).await.unwrap();
    let h1 = repo.home_fingerprint(first).await.unwrap();
    assert_ne!(h1, h0, "a position moves it");
    part.position_seconds = 31;
    repo.save_position(first, &part).await.unwrap();
    assert_ne!(
        repo.home_fingerprint(first).await.unwrap(),
        h1,
        "a second position in the same second moves it too"
    );
    let h2 = repo.home_fingerprint(first).await.unwrap();
    repo.hide_from_continue(first, film).await.unwrap();
    assert_ne!(
        repo.home_fingerprint(first).await.unwrap(),
        h2,
        "a removal from Continue watching moves it"
    );
    let h3 = repo.home_fingerprint(first).await.unwrap();
    CredentialRepository::new(&db)
        .set(first, "discovery.budget", "0.8")
        .await
        .unwrap();
    assert_ne!(
        repo.home_fingerprint(first).await.unwrap(),
        h3,
        "a setting moves it"
    );
    let h4 = repo.home_fingerprint(first).await.unwrap();
    repo.rate(first, film, Some(4)).await.unwrap();
    assert_ne!(
        repo.home_fingerprint(first).await.unwrap(),
        h4,
        "so does a rating"
    );
    repo.rate(first, film, None).await.unwrap();
    assert_eq!(repo.home_fingerprint(first).await.unwrap(), h4);
    // Leave the profile as it was for what follows.
    for sql in [
        "DELETE FROM continue_hidden WHERE profile_id = ?",
        "DELETE FROM playback_positions WHERE profile_id = ?",
        "DELETE FROM profile_settings WHERE profile_id = ?",
    ] {
        sqlx::query(sql)
            .bind(first)
            .execute(db.pool())
            .await
            .unwrap();
    }

    // ratings — every rating with its date, in stars
    repo.rate(first, film, Some(3)).await.unwrap();
    let rated = repo.ratings(first).await.expect("ratings");
    assert_eq!((rated.len(), rated[0].0, rated[0].1), (1, film, 1.5));
    assert!(rated[0].2.len() >= 10, "dated");
    repo.rate(first, film, None).await.unwrap();

    // rate_season / season_ratings / rating_of / rated_count (ADR-0056) — a show is rated
    // season by season, and every reader sees it as their average, replacing a rating of
    // the show as a whole
    let mut show = NewMediaItem::film("Twin Peaks", 1990);
    show.kind = Some(MediaKind::Series);
    let show = media.insert(&show).await.expect("series");
    repo.rate(first, show, Some(6)).await.unwrap();
    assert_eq!(
        repo.rating_of(first, show).await.expect("rating_of"),
        Some(6.0)
    );
    let before_seasons = repo.signal_fingerprint(first).await.unwrap();
    repo.rate_season(first, show, 1, Some(10))
        .await
        .expect("rate_season");
    repo.rate_season(first, show, 2, Some(6)).await.unwrap();
    repo.rate_season(first, show, 2, Some(7))
        .await
        .expect("rate_season again");
    assert!(repo.rate_season(first, show, 3, Some(11)).await.is_err());
    assert_eq!(
        repo.season_ratings(first, show)
            .await
            .expect("season_ratings"),
        vec![(1, 10), (2, 7)]
    );
    assert_eq!(repo.rating_of(first, show).await.unwrap(), Some(8.5));
    assert_eq!(repo.ratings(first).await.unwrap()[0].1, 4.25);
    assert_ne!(
        repo.signal_fingerprint(first).await.unwrap(),
        before_seasons,
        "a season's rating moves it"
    );
    assert_eq!(repo.rated_count(first).await.expect("rated_count"), 1);
    assert_eq!(
        repo.liked(first).await.unwrap(),
        vec![(show, 0.7 + 0.5 * 0.15)],
        "the show is liked by its seasons' average"
    );
    repo.rate_season(first, show, 1, None)
        .await
        .expect("clear a season");
    repo.rate_season(first, show, 2, None).await.unwrap();
    assert_eq!(
        repo.rating_of(first, show).await.unwrap(),
        Some(6.0),
        "with no season rated, the show's own rating again"
    );
    repo.rate(first, show, None).await.unwrap();
    assert_eq!(repo.rated_count(first).await.unwrap(), 0);

    // skip_rating / to_rate (ADR-0056's rate-a-batch screen) — well-known films, most voted
    // first, never one rated or skipped
    let mut known = NewMediaItem::film("Seven Samurai", 1954);
    known.rating_votes = Some(400_000);
    let known = media.insert(&known).await.unwrap();
    let mut better_known = NewMediaItem::film("Rashomon", 1950);
    better_known.rating_votes = Some(500_000);
    let better_known = media.insert(&better_known).await.unwrap();
    assert_eq!(
        repo.to_rate(first, 100_000, 0, 10).await.expect("to_rate"),
        vec![better_known, known]
    );
    assert_eq!(
        repo.to_rate(first, 100_000, 1, 10).await.unwrap(),
        vec![known]
    );
    repo.skip_rating(first, better_known)
        .await
        .expect("skip_rating");
    repo.skip_rating(first, better_known)
        .await
        .expect("skip_rating twice");
    repo.rate(first, known, Some(8)).await.unwrap();
    assert!(repo
        .to_rate(first, 100_000, 0, 10)
        .await
        .unwrap()
        .is_empty());
    repo.rate(first, known, None).await.unwrap();

    // record_signal / signals — one per title and kind within a minute; the kind is checked
    repo.record_signal(first, film, "detail")
        .await
        .expect("record_signal");
    repo.record_signal(first, film, "detail").await.unwrap();
    repo.record_signal(first, film, "search").await.unwrap();
    assert_eq!(
        repo.signals(first, "detail").await.expect("signals").len(),
        1
    );
    assert_eq!(repo.signals(first, "search").await.unwrap().len(), 1);
    assert!(repo.record_signal(first, film, "nonsense").await.is_err());

    // liked — five and four stars, then completed unrated watches; a low rating is not liking
    let third = media
        .insert(&NewMediaItem::film("Early Summer", 1951))
        .await
        .expect("film");
    repo.rate(second, other, Some(10)).await.unwrap();
    repo.rate(second, third, Some(4)).await.unwrap();
    repo.record_watch(second, third, 6_000, true).await.unwrap();
    let liked = repo.liked(second).await.expect("liked");
    assert_eq!(
        liked,
        vec![(other, 1.0), (film, 0.3)],
        "rated 2 and watched is not liked"
    );
    assert!(repo.liked(first).await.unwrap().is_empty());

    // save_position — insert and ON CONFLICT update
    let position = PlaybackPosition {
        media_item_id: film,
        position_seconds: 100,
        duration_seconds: Some(8_136),
        audio_language: Some("ja".into()),
        subtitle_language: Some("en".into()),
    };
    repo.save_position(second, &position)
        .await
        .expect("save_position");
    repo.save_position(second, &position)
        .await
        .expect("save_position (conflict path)");

    // position — hit and miss
    assert!(repo
        .position(second, film)
        .await
        .expect("position")
        .is_some());
    assert!(repo
        .position(second, 999_999)
        .await
        .expect("position miss")
        .is_none());

    // hide_from_continue / hidden_from_continue (ADR-0056) — hidden until played again
    repo.hide_from_continue(second, film)
        .await
        .expect("hide_from_continue");
    repo.hide_from_continue(second, film)
        .await
        .expect("hide_from_continue twice");
    assert_eq!(
        repo.hidden_from_continue(second)
            .await
            .expect("hidden_from_continue"),
        vec![film]
    );
    assert!(repo.hidden_from_continue(first).await.unwrap().is_empty());
    sqlx::query("UPDATE continue_hidden SET hidden_at = datetime('now', '-1 minute')")
        .execute(db.pool())
        .await
        .unwrap();
    repo.save_position(second, &position).await.unwrap();
    assert!(
        repo.hidden_from_continue(second).await.unwrap().is_empty(),
        "played again: back"
    );

    // continue_watching — exercises the completion-threshold arithmetic
    assert_eq!(
        repo.continue_watching(second, 10)
            .await
            .expect("continue_watching")
            .len(),
        1
    );

    // recent_positions (Phase 16) — finished or not, most recent first
    assert_eq!(
        repo.recent_positions(second, 10)
            .await
            .expect("recent_positions")
            .first()
            .map(|p| p.media_item_id),
        Some(film)
    );
    // latest_in_series — a film is in no series
    assert!(repo
        .latest_in_series(second, film)
        .await
        .expect("latest_in_series")
        .is_none());

    // add_to_watchlist — insert and ON CONFLICT DO NOTHING
    repo.add_to_watchlist(second, film, Some("because"))
        .await
        .expect("add_to_watchlist");
    repo.add_to_watchlist(second, film, None)
        .await
        .expect("add_to_watchlist (conflict path)");

    // watchlist
    assert_eq!(repo.watchlist(second).await.expect("watchlist"), vec![film]);

    // on_watchlist / remove_from_watchlist (Appendix F, I39) — per profile; a second
    // removal finds nothing to remove
    assert!(repo.on_watchlist(second, film).await.expect("on_watchlist"));
    assert!(!repo.on_watchlist(first, film).await.unwrap());
    assert!(repo
        .remove_from_watchlist(second, film)
        .await
        .expect("remove_from_watchlist"));
    assert!(!repo.remove_from_watchlist(second, film).await.unwrap());
    assert!(!repo.on_watchlist(second, film).await.unwrap());
    assert!(repo.watchlist(second).await.unwrap().is_empty());
    repo.add_to_watchlist(second, film, None).await.unwrap();

    // set_setting — insert and ON CONFLICT update
    repo.set_setting("theme", "dark")
        .await
        .expect("set_setting");
    // setting_written: the value and when it was written
    let (value, written) = repo
        .setting_written("theme")
        .await
        .expect("setting_written")
        .expect("written");
    assert_eq!(value, "dark");
    assert_eq!(written.len(), 19, "{written}");
    assert!(repo
        .setting_written("never")
        .await
        .expect("setting_written")
        .is_none());
    repo.set_setting("theme", "light")
        .await
        .expect("set_setting (conflict path)");

    // setting — hit and miss
    assert_eq!(
        repo.setting("theme").await.expect("setting").as_deref(),
        Some("light")
    );
    assert!(repo
        .setting("absent")
        .await
        .expect("setting miss")
        .is_none());

    // ── Phase 14 ──
    // create_with — never the default; get — hit and miss
    let kid = repo
        .create_with(&NewProfile {
            name: "  Mina ",
            avatar_colour: Some("slate"),
            is_kids: true,
            kids_limit: Some("PG"),
        })
        .await
        .expect("create_with");
    let got = repo.get(kid).await.expect("get").expect("there");
    assert_eq!(
        (
            got.name.as_str(),
            got.is_default,
            got.is_kids,
            got.kids_limit.as_deref()
        ),
        ("Mina", false, true, Some("PG"))
    );
    assert_eq!(got.avatar_colour.as_deref(), Some("slate"));
    assert!(!got.has_pin && got.last_used_at.is_none());
    assert!(repo.get(9_999).await.expect("get miss").is_none());

    // update
    repo.update(
        kid,
        &NewProfile {
            name: "Mina",
            avatar_colour: Some("ochre"),
            is_kids: false,
            kids_limit: None,
        },
    )
    .await
    .expect("update");
    let got = repo.get(kid).await.unwrap().unwrap();
    assert_eq!(
        (got.avatar_colour.as_deref(), got.is_kids),
        (Some("ochre"), false)
    );

    // touch — and all() lists the most recently used first
    repo.touch(kid).await.expect("touch");
    assert!(repo.get(kid).await.unwrap().unwrap().last_used_at.is_some());
    assert_eq!(repo.all().await.unwrap()[0].id, kid, "most recent first");

    // set_default — exactly one default after
    repo.set_default(kid).await.expect("set_default");
    let all = repo.all().await.unwrap();
    assert_eq!(all.iter().filter(|p| p.is_default).count(), 1);
    assert_eq!(repo.default_profile().await.unwrap().unwrap().id, kid);

    // delete — the default hands over to the most recently used; the last never goes
    repo.touch(first).await.unwrap();
    assert!(repo.delete(kid).await.expect("delete"));
    assert_eq!(repo.default_profile().await.unwrap().unwrap().id, first);
    assert!(
        !repo.delete(kid).await.expect("delete again"),
        "already gone"
    );
    assert!(repo.delete(second).await.unwrap());
    assert!(!repo.delete(first).await.unwrap(), "never the last profile");
    assert_eq!(repo.all().await.unwrap().len(), 1);
}

/// Exercise every public method on `Archiver`.
#[tokio::test]
async fn archiver_surface() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let profiles = ProfileRepository::new(&db);

    let film = media
        .insert(&NewMediaItem::film("Late Spring", 1949))
        .await
        .expect("film");
    media
        .add_external_id(film, IdSource::Imdb, "tt0041154", 1.0)
        .await
        .expect("external id");
    let profile = profiles.create("Author", true).await.expect("profile");
    profiles
        .record_watch(profile, film, 500, true)
        .await
        .expect("watch");

    let archiver = Archiver::new(&db);

    // export, and the no-such-profile error path
    let archive = archiver.export("Author").await.expect("export");
    assert!(archiver.export("Nobody").await.is_err());

    // export_to_file
    let path = dir.path().join("p.json");
    archiver
        .export_to_file("Author", &path)
        .await
        .expect("export_to_file");

    // import
    let target = Db::in_memory().await.expect("target");
    let t_media = MediaRepository::new(&target);
    let t_film = t_media
        .insert(&NewMediaItem::film("Late Spring", 1949))
        .await
        .expect("film");
    t_media
        .add_external_id(t_film, IdSource::Imdb, "tt0041154", 1.0)
        .await
        .expect("external id");
    let t_profile = ProfileRepository::new(&target)
        .create("Author", true)
        .await
        .expect("profile");

    let t_archiver = Archiver::new(&target);
    t_archiver
        .import(t_profile, &archive)
        .await
        .expect("import");

    // import_from_file
    t_archiver
        .import_from_file(t_profile, &path)
        .await
        .expect("import_from_file");
}

/// Exercise every public method on `Db` itself.
#[tokio::test]
async fn db_surface() {
    let dir = tempfile::tempdir().expect("tempdir");

    // open, open_in, in_memory
    let db = Db::open(&dir.path().join("a.db")).await.expect("open");
    let _in_dir = Db::open_in(&dir.path().join("data"))
        .await
        .expect("open_in");
    let _mem = Db::in_memory().await.expect("in_memory");

    // pool, path
    assert!(db.path().ends_with("a.db"));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT 1")
            .fetch_one(db.pool())
            .await
            .expect("pool works"),
        1
    );

    // ── CredentialRepository ──────────────────────────────────────────────────
    // ADR-0027: no key ever ships, so every one of these starts from Absent.
    let profile = ProfileRepository::new(&db)
        .create("Author", true)
        .await
        .expect("profile");
    let creds = CredentialRepository::new(&db);

    // tmdb_access — the default state of the application
    assert_eq!(
        creds.tmdb_access(profile).await.expect("tmdb_access"),
        TmdbAccess::Absent
    );

    // profiles_with_a_key
    assert_eq!(creds.profiles_with_a_key().await.expect("count"), 0);

    // set_tmdb_key
    creds
        .set_tmdb_key(profile, "abcdef0123456789abcdef0123456789")
        .await
        .expect("set_tmdb_key");
    assert!(creds
        .tmdb_access(profile)
        .await
        .expect("tmdb_access")
        .is_configured());

    // set_tmdb_key — refuses what is not a key
    assert!(creds.set_tmdb_key(profile, "nope").await.is_err());

    // set / get, the non-secret path
    creds.set(profile, "ui.theme", "dark").await.expect("set");
    assert_eq!(
        creds.get(profile, "ui.theme").await.expect("get"),
        Some("dark".to_string())
    );
    // get — refuses to hand back a secret
    assert!(creds.get(profile, "tmdb.api_key").await.is_err());

    // clear_tmdb_key
    let (removed, _discarded) = creds.clear_tmdb_key(profile).await.expect("clear_tmdb_key");
    assert!(removed);
    assert_eq!(
        creds.tmdb_access(profile).await.expect("tmdb_access"),
        TmdbAccess::Absent
    );

    // opensubtitles_key / set_opensubtitles_key / clear_opensubtitles_key (Phase 10)
    assert_eq!(
        creds.opensubtitles_key(profile).await.unwrap(),
        None,
        "none ships"
    );
    assert!(creds
        .set_opensubtitles_key(profile, "too-short")
        .await
        .is_err());
    creds
        .set_opensubtitles_key(profile, " Ab0123456789cdEF0123456789abcd01 ")
        .await
        .expect("set_opensubtitles_key");
    assert_eq!(
        creds.opensubtitles_key(profile).await.unwrap().as_deref(),
        Some("Ab0123456789cdEF0123456789abcd01")
    );
    assert!(
        creds.get(profile, "opensubtitles.api_key").await.is_err(),
        "a secret"
    );
    assert!(creds.clear_opensubtitles_key(profile).await.unwrap());
    assert!(!creds.clear_opensubtitles_key(profile).await.unwrap());
    assert_eq!(creds.opensubtitles_key(profile).await.unwrap(), None);

    // set_secret / secret / clear_secret (Phase 13: the qBittorrent password)
    assert_eq!(
        creds.secret(profile, "qbittorrent.password").await.unwrap(),
        None
    );
    creds
        .set_secret(profile, "qbittorrent.password", "a password with spaces")
        .await
        .expect("set_secret");
    assert_eq!(
        creds
            .secret(profile, "qbittorrent.password")
            .await
            .unwrap()
            .as_deref(),
        Some("a password with spaces")
    );
    assert!(
        creds.get(profile, "qbittorrent.password").await.is_err(),
        "a secret is never read as plain text"
    );
    creds
        .set(profile, "qbittorrent.address", "http://localhost:8080")
        .await
        .unwrap();
    assert_eq!(
        creds.secret(profile, "qbittorrent.address").await.unwrap(),
        None,
        "a plain setting is not a secret"
    );
    creds
        .set_secret(profile, "qbittorrent.password", "")
        .await
        .unwrap();
    assert_eq!(
        creds.secret(profile, "qbittorrent.password").await.unwrap(),
        None,
        "empty clears"
    );
    creds
        .set_secret(profile, "qbittorrent.password", "again")
        .await
        .unwrap();
    assert!(creds
        .clear_secret(profile, "qbittorrent.password")
        .await
        .unwrap());
    assert!(!creds
        .clear_secret(profile, "qbittorrent.password")
        .await
        .unwrap());

    // set_pin / verify_pin / clear_pin (Phase 14); has_pin reads the same key
    assert!(creds
        .verify_pin(profile, "0000")
        .await
        .expect("no PIN opens"));
    assert!(
        creds.set_pin(profile, "12a4").await.is_err(),
        "four digits only"
    );
    assert!(creds.set_pin(profile, "123").await.is_err());
    creds.set_pin(profile, "2468").await.expect("set_pin");
    assert!(
        ProfileRepository::new(&db)
            .get(profile)
            .await
            .unwrap()
            .unwrap()
            .has_pin
    );
    assert!(creds.verify_pin(profile, "2468").await.unwrap());
    assert!(!creds.verify_pin(profile, "2469").await.unwrap());
    assert!(!creds.verify_pin(profile, "24680").await.unwrap());
    assert!(creds.clear_pin(profile).await.expect("clear_pin"));
    assert!(!creds.clear_pin(profile).await.unwrap());
    assert!(creds.verify_pin(profile, "9999").await.unwrap());

    // ── SearchRepository ──────────────────────────────────────────────────────
    let search = SearchRepository::new(&db);

    // indexed_count — empty is zero, not an error
    assert_eq!(search.indexed_count().await.expect("indexed_count"), 0);

    // warm (Phase 22, I37): touches the indexes; on an empty catalogue it simply succeeds
    search.warm().await.expect("warm");

    // `search_indexed` has a foreign key onto media_items, so the row has to exist.
    let probe = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Probe Title", 1970))
        .await
        .expect("probe item");

    // index_item, then again, to exercise the contentless delete-and-reinsert
    search
        .index_item(probe, "Probe Title", "Alt Probe", "A Person", "drama")
        .await
        .expect("index_item");
    search
        .index_item(probe, "Probe Title", "Alt Probe", "A Person", "drama")
        .await
        .expect("re-index");
    assert_eq!(search.indexed_count().await.expect("indexed_count"), 1);

    // word_counts / common_words (I36): the index's words, re-indexing counted once; an unknown word is 0
    let asked = ["probe", "person", "absent", "and", "a b"].map(String::from);
    let counts = search.word_counts(&asked, 10).await.expect("word_counts");
    assert_eq!(
        counts,
        vec![1, 1, 0, 0, 0],
        "an operator word is a word; a space is never asked"
    );
    assert_eq!(
        search.word_counts(&asked[..1], 0).await.expect("capped"),
        vec![0]
    );
    let common = search.common_words(1).await.expect("common_words");
    assert!(common.contains(&("probe".to_string(), 1)), "{common:?}");
    assert!(search
        .common_words(2)
        .await
        .expect("common_words")
        .is_empty());

    // index_trigram
    search
        .index_trigram(probe, "Probe Title")
        .await
        .expect("index_trigram");

    // keyword / exact_title / search
    assert_eq!(search.keyword("probe", 5).await.expect("keyword").len(), 1);
    assert!(search
        .exact_title("no such title", 5)
        .await
        .expect("exact")
        .is_empty());
    assert_eq!(search.search("probe", 5).await.expect("search").len(), 1);

    // describe — the batch lookup the vector half needs, since it returns bare ids.
    // An id that is not in the catalogue is absent rather than an error: an index built
    // against an older snapshot is a real situation, not a corruption.
    let described = search
        .describe(&[probe, probe, 999_999], MatchReason::Semantic)
        .await
        .expect("describe");
    assert_eq!(described.len(), 1, "duplicates collapse, strangers vanish");
    assert_eq!(described[0].media_item_id, probe);
    assert_eq!(described[0].why, MatchReason::Semantic);
    assert!(
        search
            .describe(&[], MatchReason::Semantic)
            .await
            .expect("describe of nothing")
            .is_empty(),
        "an empty id list must not build a query with no placeholders"
    );

    // details — the byline under a result. Nothing credited yet: every field empty.
    let bare = search.details(&[probe, 999_999]).await.expect("details");
    assert_eq!(bare.len(), 1, "strangers vanish here too");
    assert_eq!(
        (bare[0].made_by.as_deref(), bare[0].runtime_minutes),
        (None, None)
    );
    assert!(search
        .details(&[])
        .await
        .expect("details of nothing")
        .is_empty());

    // Billing order decides, unbilled sorts last, a creator ranks after any director,
    // and only two names are kept. Inserted directly: credits have no repository yet.
    for (name, role, billing) in [
        ("Third", "director", None),
        ("Creator", "creator", Some(0)),
        ("Second", "director", Some(2)),
        ("First", "director", Some(1)),
    ] {
        let person: i64 = sqlx::query_scalar("INSERT INTO people (name) VALUES (?) RETURNING id")
            .bind(name)
            .fetch_one(db.pool())
            .await
            .expect("person");
        sqlx::query(
            "INSERT INTO credits (media_item_id, person_id, role, billing) VALUES (?, ?, ?, ?)",
        )
        .bind(probe)
        .bind(person)
        .bind(role)
        .bind(billing)
        .execute(db.pool())
        .await
        .expect("credit");
    }
    let credited = search.details(&[probe]).await.expect("details");
    assert_eq!(credited[0].made_by.as_deref(), Some("First, Second"));
    // The credits must not leak into the filter checks below, which expect none.
    sqlx::query("DELETE FROM credits WHERE media_item_id = ?")
        .bind(probe)
        .execute(db.pool())
        .await
        .expect("clear credits");

    // admitted — structured filters over a candidate set (subtask 5.5).
    // The probe is "Probe Title" (1970), no runtime, no director.
    assert_eq!(
        search
            .admitted(&[probe], Some((1960, 1979)), None, None, None)
            .await
            .expect("admitted: year in range"),
        vec![probe]
    );
    assert!(search
        .admitted(&[probe], Some((1980, 1989)), None, None, None)
        .await
        .expect("admitted: year out of range")
        .is_empty());
    // A NULL runtime cannot satisfy a runtime bound. It must be excluded deliberately
    // rather than by SQL's three-valued logic doing it for the wrong reason.
    assert!(
        search
            .admitted(&[probe], None, Some(200), None, None)
            .await
            .expect("admitted: null runtime")
            .is_empty(),
        "an item with no runtime cannot satisfy a runtime filter"
    );
    // No director credited, so a director filter admits nothing.
    assert!(search
        .admitted(&[probe], None, None, None, Some("Kurosawa"))
        .await
        .expect("admitted: director")
        .is_empty());
    // No filters at all is a pass-through, not an empty set.
    assert_eq!(
        search
            .admitted(&[probe], None, None, None, None)
            .await
            .expect("admitted: no filters"),
        vec![probe]
    );
    assert!(
        search
            .admitted(&[], Some((1900, 2000)), None, None, None)
            .await
            .expect("admitted: no candidates")
            .is_empty(),
        "an empty candidate list must not build a query with no placeholders"
    );

    // by_filters — retrieval BY a filter, for a query that is nothing but filters
    let found = search
        .by_filters(Some((1960, 1979)), None, None, None, 5)
        .await
        .expect("by_filters: year");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].media_item_id, probe);
    assert!(search
        .by_filters(Some((1980, 1989)), None, None, None, 5)
        .await
        .expect("by_filters: year miss")
        .is_empty());
    // No constraints at all would be "every title, most popular first" — a browse
    // surface, not a search result.
    assert!(
        search
            .by_filters(None, None, None, None, 5)
            .await
            .expect("by_filters: unconstrained")
            .is_empty(),
        "an unconstrained filter query must return nothing, not everything"
    );

    // ── CatalogueRepository ───────────────────────────────────────────────────
    let catalogue = CatalogueRepository::new(&db);

    // searchable_titles — the probe item above is the only one here
    assert_eq!(
        catalogue
            .searchable_titles()
            .await
            .expect("searchable_titles"),
        1
    );

    // core_ids — the probe item is not in the core tier, so the list is empty rather
    // than "every title". The artefact is positional, so an over-broad core query would
    // shift every vector onto the wrong film; this asserts the predicate, not the count.
    assert!(
        catalogue.core_ids().await.expect("core_ids").is_empty(),
        "a title with in_core = 0 must not appear in artefact order"
    );
    sqlx::query("UPDATE media_items SET in_core = 1 WHERE id = ?")
        .bind(probe)
        .execute(db.pool())
        .await
        .expect("promote to core");
    assert_eq!(
        catalogue.core_ids().await.expect("core_ids"),
        vec![probe],
        "and one that is in_core must appear exactly once"
    );

    // readiness — titles present and no ingest job ever ran, which is what a prebuilt
    // index looks like
    assert_eq!(
        catalogue.readiness().await.expect("readiness"),
        Readiness::Ready { titles: 1 }
    );

    // steps — no job, so nothing to report rather than an error
    assert!(catalogue.steps().await.expect("steps").is_empty());

    // ── WikipediaRepository (ADR-0033, migration 0014) ────────────────────────
    let wiki = WikipediaRepository::new(&db);

    // map — a mapping for an IMDb id we do not hold is nothing to do, not an error.
    // Wikidata knows 509,464 of them and this catalogue holds a subset.
    assert!(
        !wiki
            .map("tt9999999", "Some Article")
            .await
            .expect("map miss"),
        "an unknown imdb id stores nothing and says so"
    );
    MediaRepository::new(&db)
        .add_external_id(probe, IdSource::Imdb, "tt0000001", 1.0)
        .await
        .expect("probe imdb id");

    // ids_for_imdb / imdb_for_ids (ADR-0051) — both ways, and a number nobody holds is
    // simply absent
    let by_imdb = catalogue
        .ids_for_imdb(&[1, 9_999_999])
        .await
        .expect("ids_for_imdb");
    assert_eq!(by_imdb.get(&1), Some(&probe));
    assert_eq!(by_imdb.len(), 1);
    assert_eq!(
        catalogue
            .imdb_for_ids(&[probe, 999_999])
            .await
            .expect("imdb_for_ids")
            .get(&probe),
        Some(&1)
    );
    assert!(wiki.map("tt0000001", "Probe Article").await.expect("map"));
    // Re-mapping after an article was moved updates the title and must NOT re-queue.
    assert!(wiki
        .map("tt0000001", "Probe Article (film)")
        .await
        .expect("re-map"));

    // pending — mapped and not yet fetched
    let pending = wiki.pending(10).await.expect("pending");
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].media_item_id, probe);
    assert_eq!(pending[0].article, "Probe Article (film)");

    // counts — (mapped, fetched, with a synopsis)
    assert_eq!(wiki.counts().await.expect("counts"), (1, 0, 0));

    // store — the synopsis and the fetch marker commit together
    wiki.store(probe, "A film about a probe.")
        .await
        .expect("store");
    assert!(
        wiki.pending(10)
            .await
            .expect("pending after store")
            .is_empty(),
        "a fetched article leaves the queue"
    );
    assert_eq!(wiki.counts().await.expect("counts"), (1, 1, 1));

    // mark_empty — an article Wikipedia has no lead for must not be re-asked forever
    let second = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Second Probe", 1971))
        .await
        .expect("second item");
    MediaRepository::new(&db)
        .add_external_id(second, IdSource::Imdb, "tt0000002", 1.0)
        .await
        .expect("second imdb id");
    assert!(wiki.map("tt0000002", "Blank Article").await.expect("map"));
    wiki.mark_empty(second).await.expect("mark_empty");
    assert!(wiki
        .pending(10)
        .await
        .expect("pending after mark_empty")
        .is_empty());
    assert_eq!(
        wiki.counts().await.expect("counts"),
        (2, 2, 1),
        "both fetched, only one carries text"
    );

    // schema_version
    assert_eq!(
        db.schema_version().await.expect("schema_version"),
        Some(Db::latest_schema_version())
    );

    // backup_to
    let backup = dir.path().join("backups/b.db");
    db.backup_to(&backup).await.expect("backup_to");
    assert!(backup.is_file());

    // compact — on a file database, so both sizes are real and VACUUM is meaningful
    let compacted = db.compact().await.expect("compact");
    assert!(compacted.before > 0, "measured a real file");
    assert!(
        compacted.after <= compacted.before,
        "VACUUM never grows the file"
    );
    assert!(db.schema_version().await.expect("still open").is_some());

    // migrate_with_backup — the no-op path, already at the latest version
    assert!(db
        .migrate_with_backup(dir.path())
        .await
        .expect("migrate_with_backup")
        .is_none());

    // migrate_down_to
    let one_back = Db::latest_schema_version() - 1;
    db.migrate_down_to(one_back).await.expect("migrate_down_to");
    assert_eq!(db.schema_version().await.expect("version"), Some(one_back));
}

/// `SourceRepository` (Phase 6, migration 0015).
#[tokio::test]
async fn source_repository_surface() {
    let db = Db::in_memory().await.expect("open");
    let repo = SourceRepository::new(&db);

    // ensure — new rows at the end, existing ones untouched
    repo.ensure(&["local", "archive"]).await.expect("ensure");
    repo.set_enabled("archive", false)
        .await
        .expect("set_enabled");
    repo.ensure(&["archive", "direct"])
        .await
        .expect("ensure again");

    // all — in order, and the user's switch survived the second ensure
    let all = repo.all().await.expect("all");
    let ids: Vec<&str> = all.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["local", "archive", "direct"]);
    assert!(
        !all[1].enabled,
        "ensure must not re-enable what the user turned off"
    );
    assert!(repo.set_enabled("nope", true).await.is_err());

    // reorder — must name every backend exactly once
    let order = ["direct", "local", "archive"].map(String::from);
    repo.reorder(&order).await.expect("reorder");
    let ids: Vec<String> = repo
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|b| b.id)
        .collect();
    assert_eq!(ids, order);
    assert!(
        repo.reorder(&["direct".to_string()]).await.is_err(),
        "a partial order"
    );

    // record — counts, the weighted latency, and the last error
    repo.record("local", &Sample::Answered { latency_ms: 100.0 })
        .await
        .expect("record");
    repo.record("local", &Sample::Answered { latency_ms: 200.0 })
        .await
        .unwrap();
    repo.record(
        "local",
        &Sample::Failed {
            error: "x".repeat(5_000),
        },
    )
    .await
    .unwrap();
    repo.record("local", &Sample::TimedOut).await.unwrap();
    repo.record("gone", &Sample::TimedOut)
        .await
        .expect("an unknown id is ignored");
    let local = repo
        .all()
        .await
        .unwrap()
        .into_iter()
        .find(|b| b.id == "local")
        .unwrap();
    assert_eq!((local.successes, local.failures, local.timeouts), (2, 1, 1));
    assert!(
        (local.latency_ms.unwrap() - 120.0).abs() < 1e-9,
        "100 + 0.2 × (200 − 100)"
    );
    assert_eq!(local.last_error.as_deref(), Some("timed out"));
    assert!(local.last_outcome_at.is_some());

    // install_addon, addons — and reinstalling replaces the manifest in place
    repo.install_addon("addon:com.example.a", "https://a.example/m.json", "{}")
        .await
        .expect("install_addon");
    repo.set_enabled("addon:com.example.a", false)
        .await
        .unwrap();
    repo.install_addon(
        "addon:com.example.a",
        "https://a.example/m2.json",
        r#"{"v":2}"#,
    )
    .await
    .expect("reinstall");
    let addons = repo.addons().await.expect("addons");
    assert_eq!(addons.len(), 1);
    assert_eq!(addons[0].manifest_url, "https://a.example/m2.json");
    assert!(!addons[0].installed_at.is_empty());
    let row = repo
        .all()
        .await
        .unwrap()
        .into_iter()
        .find(|b| b.id == "addon:com.example.a")
        .unwrap();
    assert!(!row.enabled, "an update keeps the user's switch");
    assert_eq!(row.position, 3);

    // remove_addon — the registry row and the manifest go together; built-ins cannot
    repo.remove_addon("addon:com.example.a")
        .await
        .expect("remove_addon");
    assert!(repo.addons().await.unwrap().is_empty());
    assert_eq!(repo.all().await.unwrap().len(), 3);
    assert!(
        repo.remove_addon("local").await.is_err(),
        "a built-in is switched off, not deleted"
    );
}

/// `DirectLinkRepository` (Phase 6, migration 0016).
#[tokio::test]
async fn direct_link_repository_surface() {
    let db = Db::in_memory().await.expect("open");
    let repo = DirectLinkRepository::new(&db);

    // add — and the same URL again updates rather than duplicating
    let link = |t: &str, y, u: &str| (t.to_string(), y, u.to_string());
    let n = repo
        .add(&[
            link("Nosferatu", Some(1922), "https://a.example/nosferatu.mp4"),
            link("Metropolis", None, "https://a.example/metropolis.mp4"),
        ])
        .await
        .expect("add");
    assert_eq!(n, 2);
    repo.add(&[link(
        "Metropolis",
        Some(1927),
        "https://a.example/metropolis.mp4",
    )])
    .await
    .expect("add again");

    // all — ordered by title, one row per URL
    let all = repo.all().await.expect("all");
    assert_eq!(all.len(), 2);
    assert_eq!(
        (all[0].title.as_str(), all[0].year),
        ("Metropolis", Some(1927))
    );

    // remove
    assert!(repo.remove(all[0].id).await.expect("remove"));
    assert!(
        !repo.remove(all[0].id).await.expect("remove again"),
        "already gone"
    );
    assert_eq!(repo.all().await.unwrap().len(), 1);
}

/// `SubtitleRepository` (Phase 10, migration 0018).
#[tokio::test]
async fn subtitle_repository_surface() {
    let db = Db::in_memory().await.expect("open");
    let repo = SubtitleRepository::new(&db);

    // nudge / set_nudge — per file AND subtitle; zero removes it
    assert_eq!(repo.nudge("hash:1", "embedded:3").await.unwrap(), None);
    repo.set_nudge("hash:1", "embedded:3", 300)
        .await
        .expect("set");
    repo.set_nudge("hash:1", "embedded:3", -200)
        .await
        .expect("update");
    repo.set_nudge("hash:1", "file:x.srt", 900)
        .await
        .expect("another subtitle");
    assert_eq!(
        repo.nudge("hash:1", "embedded:3").await.unwrap(),
        Some(-200)
    );
    assert_eq!(repo.nudge("hash:1", "file:x.srt").await.unwrap(), Some(900));
    repo.set_nudge("hash:1", "embedded:3", 0)
        .await
        .expect("clear");
    assert_eq!(repo.nudge("hash:1", "embedded:3").await.unwrap(), None);

    // reject / rejected / accept — per file, once each; one taken back, then all of them (Phase 24, I11)
    for key in ["file:x.srt", "embedded:3", "file:x.srt"] {
        repo.reject("hash:1", key).await.expect("reject");
    }
    repo.reject("hash:2", "embedded:3").await.unwrap();
    assert_eq!(
        repo.rejected("hash:1").await.expect("rejected"),
        ["embedded:3", "file:x.srt"]
    );
    repo.accept("hash:1", Some("embedded:3"))
        .await
        .expect("accept");
    assert_eq!(repo.rejected("hash:1").await.unwrap(), ["file:x.srt"]);
    repo.accept("hash:1", None).await.unwrap();
    assert!(repo.rejected("hash:1").await.unwrap().is_empty());
    assert_eq!(repo.rejected("hash:2").await.unwrap(), ["embedded:3"]);

    // quota / reserve / release / set_server_remaining — never past the budget
    let day = "2026-11-06";
    assert_eq!(
        repo.quota("opensubtitles", day).await.unwrap(),
        QuotaDay::default()
    );
    assert!(repo.reserve("opensubtitles", day, 2).await.unwrap());
    assert!(repo.reserve("opensubtitles", day, 2).await.unwrap());
    assert!(
        !repo.reserve("opensubtitles", day, 2).await.unwrap(),
        "budget spent"
    );
    assert_eq!(repo.quota("opensubtitles", day).await.unwrap().used, 2);
    repo.release("opensubtitles", day).await.expect("release");
    assert_eq!(repo.quota("opensubtitles", day).await.unwrap().used, 1);
    // The provider says none is left: that wins over our own budget.
    repo.set_server_remaining("opensubtitles", day, 0)
        .await
        .expect("server");
    assert!(!repo.reserve("opensubtitles", day, 20).await.unwrap());
    assert_eq!(
        repo.quota("opensubtitles", day).await.unwrap(),
        QuotaDay {
            used: 1,
            server_remaining: Some(0)
        }
    );
    // A new day starts fresh.
    assert!(repo
        .reserve("opensubtitles", "2026-11-07", 20)
        .await
        .unwrap());

    // cached / remember
    assert_eq!(repo.cached("8e245d9679d31e12", "en").await.unwrap(), None);
    let entry = CachedSubtitle {
        provider: "opensubtitles".into(),
        file_id: "1234".into(),
        relative_path: "cache/subtitles/8e245d9679d31e12.en.srt".into(),
    };
    // remember — refuses a path that would not travel with the data folder
    let absolute = CachedSubtitle {
        relative_path: "C:/Users/x/sub.srt".into(),
        ..entry.clone()
    };
    assert!(repo
        .remember("8e245d9679d31e12", "en", &absolute)
        .await
        .is_err());
    repo.remember("8e245d9679d31e12", "en", &entry)
        .await
        .expect("remember");
    assert_eq!(
        repo.cached("8e245d9679d31e12", "en").await.unwrap(),
        Some(entry)
    );
    assert_eq!(repo.cached("8e245d9679d31e12", "fr").await.unwrap(), None);
}

/// `BackfillRepository` (Phase 6, ADR-0030 layer 3, migration 0017).
#[tokio::test]
async fn backfill_repository_surface() {
    let db = Db::in_memory().await.expect("open");
    let repo = BackfillRepository::new(&db);
    let media = MediaRepository::new(&db);
    let search = SearchRepository::new(&db);

    // existing — sees an ordinary catalogue row by its normalised title
    let real = media
        .insert(&NewMediaItem::film("Metropolis", 1927))
        .await
        .expect("film");
    sqlx::query("UPDATE titles SET normalised = 'metropolis' WHERE media_item_id = ?")
        .bind(real)
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(
        repo.existing("METROPOLIS!", Some(1927))
            .await
            .expect("existing"),
        Some(real)
    );
    assert_eq!(
        repo.existing("Metropolis", Some(2001)).await.unwrap(),
        None,
        "another year"
    );

    // create_film — findable by all three text tiers at once
    let id = repo
        .create_film("Häxan", Some(1922), "internet-archive")
        .await
        .expect("create_film");
    assert_eq!(repo.existing("haxan", Some(1922)).await.unwrap(), Some(id));
    let exact = search.exact_title("Haxan", 5).await.expect("exact");
    assert_eq!(exact.first().map(|h| h.media_item_id), Some(id));
    assert!(search
        .keyword("häxan", 5)
        .await
        .unwrap()
        .iter()
        .any(|h| h.media_item_id == id));
    assert!(search
        .fuzzy("haxxan", 5)
        .await
        .unwrap()
        .iter()
        .any(|h| h.media_item_id == id));
    // nearest (D107) — a misspelling by its letters, a description by its rarest words
    for query in ["haxxan", "the silent film called haxan"] {
        let near = search.nearest(query, 5).await.expect("nearest");
        assert!(near.iter().any(|h| h.media_item_id == id), "{query}");
    }
    assert!(
        repo.create_film("  ", None, "x").await.is_err(),
        "an empty title"
    );

    // all — only the marked rows
    let rows = repo.all().await.expect("all");
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].id, rows[0].from.as_str()),
        (id, "internet-archive")
    );
}

/// `MediaRepository::credits` and `ProfileRepository::ensure_default` (Phase 8).
#[tokio::test]
async fn detail_and_default_profile_surface() {
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let film = media
        .insert(&NewMediaItem::film("Sunrise", 1927))
        .await
        .unwrap();
    for (name, role, character, billing) in [
        ("Janet Gaynor", "actor", "The Wife", Some(2)),
        ("F. W. Murnau", "director", "", None),
        ("George O'Brien", "actor", "The Man", Some(1)),
        ("Extra", "actor", "", None),
    ] {
        let person: i64 = sqlx::query_scalar("INSERT INTO people (name) VALUES (?) RETURNING id")
            .bind(name)
            .fetch_one(db.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO credits (media_item_id, person_id, role, character, billing) VALUES (?, ?, ?, ?, ?)")
            .bind(film)
            .bind(person)
            .bind(role)
            .bind(character)
            .bind(billing)
            .execute(db.pool())
            .await
            .unwrap();
    }
    // credits — the director first, then the cast by billing, the unbilled last
    let credits = media.credits(film, 10).await.expect("credits");
    let names: Vec<&str> = credits.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        ["F. W. Murnau", "George O'Brien", "Janet Gaynor", "Extra"]
    );
    assert_eq!(credits[1].character.as_deref(), Some("The Man"));
    assert_eq!(credits[0].character, None, "an empty character is None");
    assert_eq!(media.credits(film, 2).await.unwrap().len(), 2, "limit");

    // filmography (Phase 11) — from a credit's person id; films, not episodes; newest first
    let gaynor = credits[2].person_id;
    let later = media
        .insert(&NewMediaItem::film("Seventh Heaven", 1927))
        .await
        .unwrap();
    let newer = media
        .insert(&NewMediaItem::film("A Star Is Born", 1937))
        .await
        .unwrap();
    for (item, character) in [(later, "Diane"), (newer, "Esther")] {
        sqlx::query("INSERT INTO credits (media_item_id, person_id, role, character) VALUES (?, ?, 'actor', ?)")
            .bind(item)
            .bind(gaynor)
            .bind(character)
            .execute(db.pool())
            .await
            .unwrap();
    }
    let films = media.filmography(gaynor, 10).await.expect("filmography");
    assert_eq!(
        films
            .iter()
            .map(|a| (a.title.as_str(), a.year))
            .collect::<Vec<_>>(),
        [
            ("A Star Is Born", Some(1937)),
            ("Seventh Heaven", Some(1927)),
            ("Sunrise", Some(1927))
        ]
    );
    assert_eq!(films[0].character.as_deref(), Some("Esther"));
    assert_eq!(
        media.filmography(gaynor, 1).await.unwrap().len(),
        1,
        "limit"
    );

    // external_id
    media
        .add_external_id(film, IdSource::Imdb, "tt0018455", 1.0)
        .await
        .unwrap();
    assert_eq!(
        media
            .external_id(film, "imdb")
            .await
            .expect("external_id")
            .as_deref(),
        Some("tt0018455")
    );
    assert_eq!(media.external_id(film, "tmdb").await.unwrap(), None);

    // ensure_default — creates once, then returns the same profile
    let profiles = ProfileRepository::new(&db);
    let first = profiles.ensure_default().await.expect("ensure_default");
    assert_eq!(profiles.ensure_default().await.unwrap(), first);
    assert_eq!(profiles.all().await.unwrap().len(), 1);
}

/// Appendix F, I29 (D73): a file holding two episodes is matched to the first, and files_for_item offers it for the
/// second too; never for the one after, nor for an episode of another season.
#[tokio::test]
async fn a_file_of_two_episodes_is_offered_for_both() {
    use sinephile_persistence::repositories::{
        FileMatch, LibraryRepository, MatchMethod, NewLocalFile, Upserted,
    };
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let episodes = EpisodeRepository::new(&db);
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
    let s2 = episodes.create_season(series, 2, None).await.unwrap();
    let mut ep = Vec::new();
    for (season, id, n) in [(1, s1, 1), (1, s1, 2), (1, s1, 3), (2, s2, 2)] {
        let e = media
            .insert(&NewMediaItem {
                kind: Some(MediaKind::Episode),
                primary_title: format!("S{season}E{n}"),
                ..Default::default()
            })
            .await
            .unwrap();
        episodes
            .create_episode(e, series, Some(id), Some(season), Some(n), None)
            .await
            .unwrap();
        ep.push(e);
    }
    let repo = LibraryRepository::new(&db);
    let folder = repo.add_folder(r"D:\TV").await.unwrap();
    let Upserted::New(file) = repo
        .upsert_file(&NewLocalFile {
            folder_id: folder,
            path: r"D:\TV\Twin.Peaks.S01E01-E02.mkv",
            size_bytes: 1000,
            modified_at: None,
        })
        .await
        .unwrap()
    else {
        panic!("new");
    };
    repo.set_match(
        file,
        &FileMatch {
            media_item_id: ep[0],
            confidence: 1.0,
            method: MatchMethod::Filename,
            covers: 2,
            confirmed: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        repo.files_for_item(ep[0]).await.unwrap().len(),
        1,
        "the first"
    );
    assert_eq!(
        repo.files_for_item(ep[1]).await.unwrap().len(),
        1,
        "the second, which it also holds"
    );
    assert!(
        repo.files_for_item(ep[2]).await.unwrap().is_empty(),
        "not the third"
    );
    assert!(
        repo.files_for_item(ep[3]).await.unwrap().is_empty(),
        "not season 2's second"
    );
}

/// Exercise every public method on `LibraryRepository` (Phase 12, migration 0021).
#[tokio::test]
async fn library_repository_surface() {
    use sinephile_persistence::repositories::{
        FileMatch, LibraryRepository, MatchMethod, NewLocalFile, Probe, Upserted,
    };
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let heat = media
        .insert(&NewMediaItem::film("Heat", 1995))
        .await
        .expect("film");
    let other = media
        .insert(&NewMediaItem::film("Heat", 1986))
        .await
        .expect("film");
    let repo = LibraryRepository::new(&db);

    // add_folder (idempotent) / folders / mark_folder_scanned
    let folder = repo.add_folder(r"D:\Films").await.expect("add");
    assert_eq!(repo.add_folder(r"D:\Films").await.expect("again"), folder);
    repo.mark_folder_scanned(folder).await.expect("scanned");

    // upsert_file: new, unchanged, changed
    let f = NewLocalFile {
        folder_id: folder,
        path: r"D:\Films\Heat.1995.mkv",
        size_bytes: 1000,
        modified_at: Some("2024-01-01T00:00:00Z"),
    };
    let Upserted::New(id) = repo.upsert_file(&f).await.expect("insert") else {
        panic!("new")
    };
    assert_eq!(repo.upsert_file(&f).await.unwrap(), Upserted::Unchanged(id));

    // set_probe / set_content_hash / file / file_by_path / files_in_folder
    repo.set_probe(
        id,
        &Probe {
            duration_seconds: Some(10_200),
            video_codec: Some("h264".into()),
            audio_codec: Some("aac".into()),
            width: Some(1920),
            height: Some(1080),
            audio_languages: vec!["en".into(), "fr".into()],
            container_title: Some("Heat".into()),
        },
    )
    .await
    .expect("probe");
    repo.set_content_hash(id, "abc").await.expect("hash");
    let got = repo.file(id).await.unwrap().expect("file");
    assert!(got.probed);
    assert_eq!(got.audio_languages, vec!["en", "fr"]);
    assert_eq!(got.content_hash.as_deref(), Some("abc"));
    assert_eq!(repo.file_by_path(f.path).await.unwrap().unwrap().id, id);
    assert_eq!(repo.files_in_folder(folder).await.unwrap().len(), 1);
    assert_eq!(repo.folders().await.unwrap()[0].files, 1);

    // set_match / match_of: a confirmed match is not replaced by an unconfirmed one
    let confirmed = FileMatch {
        media_item_id: heat,
        confidence: 1.0,
        method: MatchMethod::Manual,
        covers: 1,
        confirmed: true,
    };
    repo.set_match(id, &confirmed).await.expect("match");
    repo.set_match(
        id,
        &FileMatch {
            media_item_id: other,
            confidence: 0.9,
            method: MatchMethod::Filename,
            covers: 1,
            confirmed: false,
        },
    )
    .await
    .expect("ignored");
    assert_eq!(repo.match_of(id).await.unwrap(), Some(confirmed.clone()));
    assert_eq!(repo.files_for_item(heat).await.unwrap().len(), 1);

    // a changed file keeps a confirmed match, and its probe is cleared
    let changed = NewLocalFile {
        size_bytes: 2000,
        ..f.clone()
    };
    assert_eq!(
        repo.upsert_file(&changed).await.unwrap(),
        Upserted::Changed(id)
    );
    assert!(!repo.file(id).await.unwrap().unwrap().probed);
    assert!(repo.match_of(id).await.unwrap().unwrap().confirmed);

    // recently_added — the matched film, once
    assert_eq!(
        repo.recently_added(10).await.expect("recently_added"),
        vec![heat]
    );

    // A guess below the threshold is the review queue's, not the library's: neither
    // recently_added nor files_for_item use it (Phase 16, the author's misread episodes).
    let guessed = repo
        .upsert_file(&NewLocalFile {
            path: "C:/films/Monster - Chapter 08 - The Fugitive.mkv",
            size_bytes: 3000,
            ..f.clone()
        })
        .await
        .expect("guessed file");
    let guessed = match guessed {
        Upserted::New(g) => g,
        other => panic!("{other:?}"),
    };
    repo.set_match(
        guessed,
        &FileMatch {
            media_item_id: other,
            confidence: 0.07,
            method: MatchMethod::Metadata,
            covers: 1,
            confirmed: false,
        },
    )
    .await
    .expect("a guess");
    assert_eq!(repo.recently_added(10).await.unwrap(), vec![heat]);
    assert!(repo.files_for_item(other).await.unwrap().is_empty());
    // Out of the way of the review queue's counts below.
    repo.set_ignored(guessed, true).await.expect("set aside");

    // episodes_on_this_pc — the series' episodes with a file the library stands behind:
    // the guess (a 0.07 match) does not count, the accepted file does.
    let show = media
        .insert(&NewMediaItem::film("Monster", 2004))
        .await
        .expect("series");
    let (ep1, ep8) = (
        media
            .insert(&NewMediaItem::film("Herr Dr. Tenma", 2004))
            .await
            .expect("ep1"),
        media
            .insert(&NewMediaItem::film("The Fugitive", 2004))
            .await
            .expect("ep8"),
    );
    let episodes = EpisodeRepository::new(&db);
    episodes
        .create_series(show, false)
        .await
        .expect("create_series");
    episodes
        .create_episode(ep1, show, None, Some(1), Some(1), None)
        .await
        .expect("ep1 row");
    episodes
        .create_episode(ep8, show, None, Some(1), Some(8), None)
        .await
        .expect("ep8 row");
    let on_disk = |path: &'static str| NewLocalFile {
        path,
        size_bytes: 5000,
        ..f.clone()
    };
    let Upserted::New(have) = repo
        .upsert_file(&on_disk("D:/TV/Monster - Chapter 01.mkv"))
        .await
        .unwrap()
    else {
        panic!("new")
    };
    let Upserted::New(unsure) = repo
        .upsert_file(&on_disk("D:/TV/Monster - Chapter 08.mkv"))
        .await
        .unwrap()
    else {
        panic!("new")
    };
    let accepted = |id: i64, conf: f64| FileMatch {
        media_item_id: id,
        confidence: conf,
        method: MatchMethod::Filename,
        covers: 1,
        confirmed: false,
    };
    repo.set_match(have, &accepted(ep1, 0.95))
        .await
        .expect("accepted");
    repo.set_match(unsure, &accepted(ep8, 0.07))
        .await
        .expect("a guess");
    assert_eq!(
        repo.episodes_on_this_pc(show)
            .await
            .expect("episodes_on_this_pc"),
        vec![ep1]
    );
    // waiting_for_episodes — a file known only as the show's, whose episodes are listed; not one already an episode's,
    // not a guess.
    assert!(repo
        .waiting_for_episodes(folder)
        .await
        .expect("waiting_for_episodes")
        .is_empty());
    repo.set_match(have, &accepted(show, 0.95)).await.unwrap();
    repo.set_match(unsure, &accepted(show, 0.07)).await.unwrap();
    let waiting = repo.waiting_for_episodes(folder).await.unwrap();
    assert_eq!(
        waiting.iter().map(|(f, s)| (f.id, *s)).collect::<Vec<_>>(),
        vec![(have, show)]
    );
    repo.set_match(have, &accepted(ep1, 0.95)).await.unwrap();
    repo.set_match(unsure, &accepted(ep8, 0.07)).await.unwrap();
    // library_titles — the show once (through its episode), kept apart from the films; the
    // guessed episode adds nothing. Its kind is a series for this.
    sqlx::query("UPDATE media_items SET kind = 'anime_series' WHERE id = ?")
        .bind(show)
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(
        repo.library_titles(true).await.expect("library_titles"),
        vec![show]
    );
    assert_eq!(repo.library_titles(false).await.unwrap(), vec![heat]);
    repo.set_ignored(have, true).await.expect("set aside");
    repo.set_ignored(unsure, true).await.expect("set aside");

    // clear_match / set_candidates / candidates / review_queue / review_count
    repo.clear_match(id).await.expect("clear");
    assert_eq!(repo.match_of(id).await.unwrap(), None);
    repo.set_candidates(id, &[(heat, 0.6), (other, 0.3)])
        .await
        .expect("candidates");
    let c = repo.candidates(id).await.unwrap();
    assert_eq!(
        (c[0].media_item_id, c[0].release_year, c.len()),
        (heat, Some(1995), 2)
    );
    assert_eq!(repo.review_queue(0.8, 10).await.unwrap().len(), 1);
    assert_eq!(repo.review_count(0.8).await.unwrap(), 1);
    repo.set_match(
        id,
        &FileMatch {
            media_item_id: heat,
            confidence: 0.85,
            method: MatchMethod::Filename,
            covers: 1,
            confirmed: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(repo.review_count(0.8).await.unwrap(), 0, "confident enough");
    assert_eq!(
        repo.review_count(0.9).await.unwrap(),
        1,
        "not for a higher bar"
    );

    // set_ignored: out of the queue for good, and back
    repo.clear_match(id).await.unwrap();
    assert_eq!(repo.review_count(0.9).await.unwrap(), 1);
    repo.set_ignored(id, true).await.expect("ignore");
    assert!(repo.file(id).await.unwrap().unwrap().ignored);
    assert_eq!(repo.review_count(0.9).await.unwrap(), 0, "not asked again");
    assert!(repo.review_queue(0.9, 10).await.unwrap().is_empty());
    repo.set_ignored(id, false).await.expect("unignore");
    assert_eq!(
        repo.review_count(0.9).await.unwrap(),
        1,
        "back in the queue"
    );
    repo.set_match(
        id,
        &FileMatch {
            media_item_id: heat,
            confidence: 0.85,
            method: MatchMethod::Filename,
            covers: 1,
            confirmed: false,
        },
    )
    .await
    .unwrap();

    // mark_missing / missing_with_size / move_file: a rename keeps the row and its match
    repo.mark_missing(id).await.expect("missing");
    assert_eq!(repo.missing_with_size(2000).await.unwrap()[0].id, id);
    assert_eq!(
        repo.review_count(0.9).await.unwrap(),
        0,
        "missing files wait"
    );
    repo.move_file(id, r"D:\Films\Heat (1995).mkv", folder)
        .await
        .expect("move");
    let moved = repo.file(id).await.unwrap().unwrap();
    assert_eq!(
        (moved.path.as_str(), moved.missing_since),
        (r"D:\Films\Heat (1995).mkv", None)
    );
    assert_eq!(
        repo.match_of(id).await.unwrap().unwrap().media_item_id,
        heat
    );

    // purge_missing / delete_file
    let other_file = repo
        .upsert_file(&NewLocalFile {
            path: r"D:\Films\gone.mkv",
            ..f.clone()
        })
        .await
        .unwrap()
        .id();
    repo.mark_missing(other_file).await.unwrap();
    // Missing only since now: kept through a quiet period, forgotten after it.
    assert_eq!(
        repo.purge_missing(folder, "2000-01-01T00:00:00Z")
            .await
            .unwrap(),
        0
    );
    assert!(repo.file(other_file).await.unwrap().is_some());
    assert_eq!(
        repo.purge_missing(folder, "9999-01-01T00:00:00Z")
            .await
            .unwrap(),
        1
    );
    repo.delete_file(id).await.expect("delete");
    assert_eq!(repo.file(id).await.unwrap(), None);

    // candidate_facts: facts and every title, in the order asked
    media
        .add_title(heat, "Heat (US title)", TitleVariant::Alternative, None)
        .await
        .expect("variant");
    let facts = repo.candidate_facts(&[other, heat]).await.unwrap();
    assert_eq!(facts[0].media_item_id, other);
    assert_eq!(facts[1].release_year, Some(1995));
    assert!(facts[1].titles.contains(&"Heat (US title)".to_string()));
    assert!(facts[1].titles.contains(&"Heat".to_string()));
    assert!(repo.candidate_facts(&[]).await.unwrap().is_empty());

    // remember / recall
    assert_eq!(repo.recall("heat|1995|movie").await.unwrap(), None);
    repo.remember("heat|1995|movie", other).await.unwrap();
    repo.remember("heat|1995|movie", heat).await.unwrap();
    assert_eq!(repo.recall("heat|1995|movie").await.unwrap(), Some(heat));

    // remove_folder removes its files (0021's trigger)
    let again = repo.upsert_file(&f).await.unwrap().id();
    repo.remove_folder(folder).await.expect("remove");
    assert!(repo.folders().await.unwrap().is_empty());
    assert_eq!(repo.file(again).await.unwrap(), None);
}

/// Exercise every public method on `DownloadRepository` (Phase 13, migration 0023).
#[tokio::test]
async fn download_repository_surface() {
    use sinephile_persistence::repositories::{DownloadRepository, DownloadState, NewDownload};
    let db = Db::in_memory().await.expect("open");
    let heat = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Heat", 1995))
        .await
        .unwrap();
    let repo = DownloadRepository::new(&db);

    // add / get
    let low = repo
        .add(&NewDownload {
            title: "Thief",
            source: "test-source-thief",
            backend: "librqbit",
            ..Default::default()
        })
        .await
        .expect("add");
    let high = repo
        .add(&NewDownload {
            media_item_id: Some(heat),
            title: "Heat",
            source: "test-source-heat",
            torrent: Some(&[1, 2, 3]),
            backend: "librqbit",
            priority: 5,
            limit_kib: Some(2048),
            not_before: Some("2026-11-08T00:00:00Z"),
            reason: Some("A favourite, worth the disk."),
            file_index: Some(3),
        })
        .await
        .expect("add");
    let d = repo.get(high).await.unwrap().expect("row");
    assert_eq!(d.state, DownloadState::Queued);
    // The one file of the torrent it wants (a season pack's episode), kept.
    assert_eq!(d.file_index, Some(3));
    assert_eq!(repo.get(low).await.unwrap().unwrap().file_index, None);
    assert_eq!(
        (d.priority, d.limit_kib, d.torrent.as_deref()),
        (5, Some(2048), Some(&[1u8, 2, 3][..]))
    );
    assert_eq!(d.media_item_id, Some(heat));

    // open / all: priority first
    let open = repo.open().await.unwrap();
    assert_eq!(
        open.iter().map(|d| d.id).collect::<Vec<_>>(),
        vec![high, low]
    );

    // set_backend_id / set_progress / set_state / set_priority / set_limit / set_not_before
    repo.set_backend_id(high, "librqbit", "89ab").await.unwrap();
    repo.set_progress(high, 100, Some(1000)).await.unwrap();
    repo.set_progress(high, 200, None).await.unwrap();
    repo.set_state(high, DownloadState::Active).await.unwrap();
    repo.set_priority(low, 9).await.unwrap();
    repo.set_limit(high, Some(0)).await.unwrap();
    // set_seeding: a download's own rule, read back; empty is the default again
    repo.set_seeding(high, Some("ratio:10")).await.unwrap();
    assert_eq!(
        repo.get(high).await.unwrap().unwrap().seeding.as_deref(),
        Some("ratio:10")
    );
    repo.set_seeding(high, Some("")).await.unwrap();
    assert_eq!(repo.get(high).await.unwrap().unwrap().seeding, None);
    // set_folder / folder_of_source / others_in_folder (I84): episodes of one pack share their torrent's folder
    assert_eq!(repo.get(low).await.unwrap().unwrap().folder, None);
    let again = repo
        .add(&NewDownload {
            title: "Thief again",
            source: "test-source-thief",
            backend: "librqbit",
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        repo.folder_of_source("test-source-thief", again)
            .await
            .unwrap(),
        None,
        "none chosen yet"
    );
    repo.set_folder(low, "D:/Downloads/Thief").await.unwrap();
    assert_eq!(
        repo.get(low).await.unwrap().unwrap().folder.as_deref(),
        Some("D:/Downloads/Thief")
    );
    assert_eq!(
        repo.folder_of_source("test-source-thief", again)
            .await
            .unwrap()
            .as_deref(),
        Some("D:/Downloads/Thief")
    );
    assert_eq!(
        repo.folder_of_source("test-source-thief", low)
            .await
            .unwrap(),
        None,
        "not its own"
    );
    // sharing_files: by recorded folder, or by the same torrent in the same backend; cancelled rows share nothing
    assert_eq!(
        repo.sharing_files(again).await.unwrap(),
        0,
        "no folder or torrent yet"
    );
    repo.set_folder(again, "D:/Downloads/Thief").await.unwrap();
    assert_eq!(repo.sharing_files(again).await.unwrap(), 1);
    assert_eq!(repo.sharing_files(low).await.unwrap(), 1);
    repo.set_folder(again, "D:/Downloads/Other").await.unwrap();
    repo.set_backend_id(again, "librqbit", "cafe")
        .await
        .unwrap();
    repo.set_backend_id(low, "librqbit", "cafe").await.unwrap();
    assert_eq!(
        repo.sharing_files(again).await.unwrap(),
        1,
        "one torrent, one folder"
    );
    repo.set_state(low, DownloadState::Cancelled).await.unwrap();
    assert_eq!(repo.sharing_files(again).await.unwrap(), 0);
    repo.set_state(low, DownloadState::Queued).await.unwrap();
    repo.set_backend_id(low, "librqbit", "").await.unwrap();
    repo.remove(again).await.unwrap();
    repo.set_not_before(high, None).await.unwrap();
    let d = repo.get(high).await.unwrap().unwrap();
    assert_eq!(
        (
            d.backend_id.as_deref(),
            d.done_bytes,
            d.total_bytes,
            d.state,
            d.limit_kib,
            d.not_before
        ),
        (
            Some("89ab"),
            200,
            Some(1000),
            DownloadState::Active,
            None,
            None
        )
    );
    assert_eq!(repo.open().await.unwrap()[0].id, low, "re-prioritised");

    // finish / fail / remove; finished ones leave `open` and sort after the rest in `all`
    repo.finish(high, r"D:\Downloads\Heat.mkv").await.unwrap();
    let d = repo.get(high).await.unwrap().unwrap();
    assert_eq!(
        (d.state, d.done_bytes, d.file_path.as_deref()),
        (DownloadState::Done, 1000, Some(r"D:\Downloads\Heat.mkv"))
    );
    assert!(d.finished_at.is_some());
    repo.fail(low, "nobody is sharing this").await.unwrap();
    assert_eq!(
        repo.get(low).await.unwrap().unwrap().error.as_deref(),
        Some("nobody is sharing this")
    );
    assert!(repo.open().await.unwrap().is_empty());
    let third = repo
        .add(&NewDownload {
            title: "Collateral",
            source: "test-source-collateral",
            backend: "qbittorrent",
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(repo.all().await.unwrap()[0].id, third, "unfinished first");
    repo.remove(low).await.unwrap();
    assert_eq!(repo.get(low).await.unwrap(), None);
}

#[tokio::test]
async fn neighbour_repository_surface() {
    use sinephile_persistence::repositories::NeighbourRepository;
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let mut films = Vec::new();
    for k in 0..30 {
        let title = format!("Film {k}");
        films.push(
            media
                .insert(&NewMediaItem::film(&title, 1950 + k))
                .await
                .unwrap(),
        );
    }
    let repo = NeighbourRepository::new(&db);

    // titles / has_matrix: nothing until the matrix is built
    assert_eq!(repo.titles().await.unwrap(), 0);
    assert!(!repo.has_matrix().await.unwrap());

    // replace_all: every film with every other, 870 rows, more than one INSERT's worth
    let every: Vec<(i64, i64, f32)> = films
        .iter()
        .flat_map(|&a| {
            films
                .iter()
                .filter(move |&&b| b != a)
                .map(move |&b| (a, b, 1.0 / (1.0 + (b - a).abs() as f32)))
        })
        .collect();
    assert_eq!(repo.replace_all(&every).await.unwrap(), 870);
    assert_eq!(repo.titles().await.unwrap(), 30);
    assert!(repo.has_matrix().await.unwrap());

    // of: best first, limited; the nearest film ids score highest
    let (first, second, third) = (films[0], films[1], films[2]);
    assert_eq!(
        repo.of(first, 2).await.unwrap(),
        vec![(second, 0.5), (third, 1.0 / 3.0)]
    );

    // of_many: every row of each title asked for
    assert_eq!(repo.of_many(&[first, second]).await.unwrap().len(), 58);

    // in any order, and a title's rows are kept whole: 30 films of 29 rows, more than one turn to write would split badly
    let mut mixed = every.clone();
    mixed.reverse();
    mixed.sort_by_key(|&(_, neighbour, _)| neighbour);
    assert_eq!(repo.replace_all(&mixed).await.unwrap(), 870);
    assert_eq!(
        repo.of(first, 2).await.unwrap(),
        vec![(second, 0.5), (third, 1.0 / 3.0)]
    );

    // replace_all again: the old matrix is gone whole
    assert_eq!(repo.replace_all(&[(third, first, 0.8)]).await.unwrap(), 1);
    assert_eq!(repo.titles().await.unwrap(), 1);
    assert!(repo.of(first, 10).await.unwrap().is_empty());
    assert_eq!(repo.of(third, 10).await.unwrap(), vec![(first, 0.8)]);

    // a title that goes takes its rows with it
    sqlx::query("DELETE FROM media_items WHERE id = ?")
        .bind(first)
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(repo.titles().await.unwrap(), 0);
}

#[tokio::test]
async fn media_facts_surface() {
    // Phase 17: what the recommender weighs, for many titles at once.
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let mut heat = NewMediaItem::film("Heat", 1995);
    heat.runtime_minutes = Some(170);
    let heat = media.insert(&heat).await.unwrap();
    let thief = media
        .insert(&NewMediaItem::film("Thief", 1981))
        .await
        .unwrap();
    for (genre, id) in [("Crime", 1), ("Drama", 2)] {
        sqlx::query("INSERT INTO genres (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(genre)
            .execute(db.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO media_genres (media_item_id, genre_id) VALUES (?, ?)")
            .bind(heat)
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
    }
    for (person, name, billing) in [(7, "Michael Mann", 1), (8, "A. Second", 2)] {
        sqlx::query("INSERT INTO people (id, name) VALUES (?, ?)")
            .bind(person)
            .bind(name)
            .execute(db.pool())
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO credits (media_item_id, person_id, role, billing) VALUES (?, ?, 'director', ?)",
        )
        .bind(heat)
        .bind(person)
        .bind(billing)
        .execute(db.pool())
        .await
        .unwrap();
    }
    // An actor is not a director.
    sqlx::query("INSERT INTO credits (media_item_id, person_id, role, character) VALUES (?, 8, 'actor', 'Someone')")
        .bind(thief)
        .execute(db.pool())
        .await
        .unwrap();

    let mut facts = media.facts(&[heat, thief, 999_999]).await.unwrap();
    facts.sort_by_key(|f| f.id);
    assert_eq!(facts.len(), 2, "an id the catalogue lacks is left out");
    assert_eq!(facts[0].title, "Heat");
    assert_eq!(
        (facts[0].year, facts[0].runtime_minutes),
        (Some(1995), Some(170))
    );
    assert_eq!(
        facts[0].genres,
        vec!["Crime".to_string(), "Drama".to_string()]
    );
    assert_eq!(
        facts[0].directors,
        vec![
            (7, "Michael Mann".to_string()),
            (8, "A. Second".to_string())
        ]
    );
    assert!(facts[1].genres.is_empty() && facts[1].directors.is_empty());
    assert!(media.facts(&[]).await.unwrap().is_empty());

    // cards (Phase 19) — what a card shows, many titles in one read
    let mut cards = media.cards(&[heat, thief, 999_999]).await.expect("cards");
    cards.sort_by_key(|c| c.id);
    assert_eq!(cards.len(), 2, "an id the catalogue lacks is left out");
    assert_eq!(
        (
            cards[0].title.as_str(),
            cards[0].year,
            cards[0].runtime_minutes,
            cards[0].kind
        ),
        ("Heat", Some(1995), Some(170), MediaKind::Film)
    );
    assert_eq!(
        cards[0].made_by.as_deref(),
        Some("Michael Mann, A. Second"),
        "directors in billing order, two at most"
    );
    assert_eq!(cards[1].made_by, None, "an actor is not a maker");
    assert!(media.cards(&[]).await.unwrap().is_empty());

    // Phase 18: its rating, and the countries and movements Wikidata gave (migration 0033).
    sqlx::query("UPDATE media_items SET rating = 83 WHERE id = ?")
        .bind(heat)
        .execute(db.pool())
        .await
        .unwrap();
    sinephile_persistence::repositories::RegionRepository::new(&db)
        .record(&[sinephile_persistence::repositories::Regions {
            media_item_id: heat,
            countries: vec!["United States".into()],
            movements: vec!["New Hollywood".into()],
        }])
        .await
        .unwrap();
    let mut facts = media.facts(&[heat, thief]).await.unwrap();
    facts.sort_by_key(|f| f.id);
    assert_eq!(facts[0].rating, Some(83));
    assert_eq!(facts[0].countries, vec!["United States".to_string()]);
    assert_eq!(facts[0].movements, vec!["New Hollywood".to_string()]);
    assert_eq!(facts[1].rating, None);
    assert!(facts[1].countries.is_empty() && facts[1].movements.is_empty());
}

#[tokio::test]
async fn media_acclaimed_surface() {
    // Phase 18: films rated at least so high by at least so many, most voted first.
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let mut ids = Vec::new();
    for (title, rating, votes, adult) in [
        ("Rated, seen", 82, 90_000, false),
        ("Rated, seen more", 80, 200_000, false),
        ("Rated, unseen", 85, 900, false),
        ("Seen, not rated highly", 60, 500_000, false),
        ("Adult", 90, 100_000, true),
    ] {
        let mut item = NewMediaItem::film(title, 1990);
        item.rating = Some(rating);
        item.rating_votes = Some(votes);
        item.is_adult = adult;
        ids.push(media.insert(&item).await.unwrap());
    }
    let mut series = NewMediaItem::film("A series", 1990);
    series.kind = Some(MediaKind::Series);
    series.rating = Some(95);
    series.rating_votes = Some(300_000);
    media.insert(&series).await.unwrap();
    assert_eq!(
        media.acclaimed(75, 5_000, 10).await.unwrap(),
        vec![ids[1], ids[0]],
        "films only, not adult, most voted first"
    );
    assert_eq!(media.acclaimed(75, 5_000, 1).await.unwrap(), vec![ids[1]]);

    // votes_of: each title's votes, those with any
    let mut unvoted = NewMediaItem::film("No votes", 2001);
    unvoted.rating_votes = None;
    let unvoted = media.insert(&unvoted).await.unwrap();
    let votes = media
        .votes_of(&[ids[0], ids[2], unvoted, 999_999])
        .await
        .unwrap();
    assert_eq!(votes.len(), 2);
    assert_eq!((votes[&ids[0]], votes[&ids[2]]), (90_000, 900));
    assert!(media.votes_of(&[]).await.unwrap().is_empty());
}

#[tokio::test]
async fn region_repository_surface() {
    // Phase 18 (ADR-0055, migration 0033): what Wikidata said of each title's countries and
    // movements, and which titles were asked.
    use sinephile_persistence::repositories::{RegionCounts, RegionRepository, Regions};
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let mut f = Vec::new();
    for (k, votes) in [(0, 500_000), (1, 90_000), (2, 400), (3, 50_000)] {
        let mut item = NewMediaItem::film(format!("Film {k}"), 2000 + k);
        item.rating_votes = Some(votes);
        let id = media.insert(&item).await.unwrap();
        media
            .add_external_id(id, IdSource::Imdb, &format!("tt000000{k}"), 1.0)
            .await
            .unwrap();
        f.push(id);
    }
    let repo = RegionRepository::new(&db);

    // awaiting: most voted first, from a floor of votes
    assert_eq!(
        repo.awaiting(10_000, 10).await.unwrap(),
        vec![
            (f[0], "tt0000000".to_string()),
            (f[1], "tt0000001".to_string()),
            (f[3], "tt0000003".to_string())
        ]
    );
    // awaiting_met: only what a profile has met, whatever its votes
    let me = ProfileRepository::new(&db)
        .create("me", true)
        .await
        .unwrap();
    assert!(repo.awaiting_met(10).await.unwrap().is_empty());
    ProfileRepository::new(&db)
        .rate(me, f[2], Some(4))
        .await
        .unwrap();
    assert_eq!(
        repo.awaiting_met(10).await.unwrap(),
        vec![(f[2], "tt0000002".to_string())]
    );

    // record: an answer replaces what was known; an empty answer still counts as asked
    repo.record(&[
        Regions {
            media_item_id: f[0],
            countries: vec!["Iran".into(), "France".into(), " ".into()],
            movements: vec!["Iranian New Wave".into()],
        },
        Regions {
            media_item_id: f[2],
            ..Default::default()
        },
    ])
    .await
    .unwrap();
    repo.record(&[Regions {
        media_item_id: f[0],
        countries: vec!["Iran".into()],
        movements: vec!["Iranian New Wave".into()],
    }])
    .await
    .unwrap();
    assert_eq!(
        repo.awaiting(10_000, 10).await.unwrap(),
        vec![
            (f[1], "tt0000001".to_string()),
            (f[3], "tt0000003".to_string())
        ]
    );
    assert!(repo.awaiting_met(10).await.unwrap().is_empty());
    let facts = media.facts(&[f[0]]).await.unwrap();
    assert_eq!(facts[0].countries, vec!["Iran".to_string()]);

    // unasked: which of these Wikidata has not been asked about
    assert_eq!(
        repo.unasked(&[f[0], f[1], f[2]]).await.unwrap(),
        [f[1]].into_iter().collect()
    );

    // counts
    let RegionCounts {
        asked,
        with_country,
        with_movement,
        last_asked,
    } = repo.counts().await.unwrap();
    assert_eq!((asked, with_country, with_movement), (2, 1, 1));
    assert!(last_asked.is_some());
}

#[tokio::test]
async fn meaning_repository_surface() {
    // ADR-0054 step 2: core titles the published meaning file does not hold, described and
    // embedded.
    use sinephile_persistence::repositories::{MeaningCounts, MeaningRepository, Retry};
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let mut films = Vec::new();
    for k in 0..5 {
        let title = format!("Film {k}");
        films.push(
            media
                .insert(&NewMediaItem::film(&title, 2026))
                .await
                .unwrap(),
        );
    }
    for (k, id) in films.iter().enumerate() {
        sqlx::query("UPDATE media_items SET in_core = 1, rating_votes = ? WHERE id = ?")
            .bind(100 * k as i64)
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
    }
    // films[1] is old: a gap in the published file rather than a new title.
    sqlx::query("UPDATE media_items SET release_year = 1991 WHERE id = ?")
        .bind(films[1])
        .execute(db.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO external_ids (media_item_id, source, external_id) VALUES (?, 'imdb', 'tt0000004'), (?, 'anilist', '777')")
        .bind(films[4])
        .bind(films[4])
        .execute(db.pool())
        .await
        .unwrap();
    let long = "a synopsis long enough to be worth a vector. ".repeat(8);
    // films[0] was described when the file was made (in the published graph); films[2] is
    // described but past it.
    for id in [films[0], films[2]] {
        sqlx::query("UPDATE media_items SET synopsis = ? WHERE id = ?")
            .bind(&long)
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
    }
    let after = films[1];
    let retry = Retry {
        recent_year: 2025,
        recent_days: 7,
        other_days: 90,
    };
    let repo = MeaningRepository::new(&db);
    let ids = |a: &[sinephile_persistence::repositories::Awaiting]| {
        a.iter().map(|w| w.id).collect::<Vec<_>>()
    };
    let asked_ago = |id: i64, days: i64| {
        let db = &db;
        async move {
            sqlx::query(
                "UPDATE new_meaning SET asked_at = datetime('now', ?) WHERE media_item_id = ?",
            )
            .bind(format!("-{days} days"))
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
        }
    };

    // awaiting: everything without a vector, the old gap included, most-voted first
    let all = repo.awaiting(after, retry, 10).await.unwrap();
    assert_eq!(ids(&all), vec![films[4], films[3], films[2], films[1]]);
    assert_eq!(all[0].imdb_id.as_deref(), Some("tt0000004"));
    assert_eq!(all[0].anilist_id, Some(777));
    assert!(!all[0].described);
    assert!(all[2].described);
    assert_eq!(repo.awaiting(after, retry, 2).await.unwrap().len(), 2);

    // asked: not asked again within the window; a described title still waits
    repo.asked(&[films[1], films[2], films[3], films[4]])
        .await
        .unwrap();
    assert_eq!(
        ids(&repo.awaiting(after, retry, 10).await.unwrap()),
        vec![films[2]]
    );
    // a recent title after a week; an old one not until its longer wait is over
    asked_ago(films[3], 8).await;
    asked_ago(films[1], 8).await;
    assert_eq!(
        ids(&repo.awaiting(after, retry, 10).await.unwrap()),
        vec![films[3], films[2]]
    );
    asked_ago(films[1], 91).await;
    assert_eq!(
        ids(&repo.awaiting(after, retry, 10).await.unwrap()),
        vec![films[3], films[2], films[1]]
    );

    // described: the synopsis is stored and the title is ready to embed, the old gap too
    // (described now, at or before `after`, but not the published file's)
    repo.described(films[4], &long, "wikipedia").await.unwrap();
    repo.described(films[1], &long, "anilist").await.unwrap();
    let ready = repo.awaiting(after, retry, 10).await.unwrap();
    assert_eq!(ids(&ready), vec![films[4], films[3], films[2], films[1]]);
    assert!(ready[0].described && ready[3].described);

    // embedded: never offered again
    repo.embedded(&[films[4], films[2]]).await.unwrap();
    assert_eq!(
        ids(&repo.awaiting(after, retry, 10).await.unwrap()),
        vec![films[3], films[1]]
    );
    assert_eq!(
        repo.counts().await.unwrap(),
        MeaningCounts {
            asked: 4,
            described: 2,
            embedded: 2
        }
    );

    // forget_embedded: a lost companion makes them wait again
    assert_eq!(repo.forget_embedded().await.unwrap(), 2);
    assert_eq!(
        ids(&repo.awaiting(after, retry, 10).await.unwrap()),
        vec![films[4], films[3], films[2], films[1]]
    );
}

#[tokio::test]
async fn neighbour_sources_surface() {
    // ADR-0054 step 3: AniList's and TMDB's rows beside MovieLens', by source.
    use sinephile_persistence::repositories::{NeighbourRepository, NeighbourSource};
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let mut f = Vec::new();
    for k in 0..6 {
        let title = format!("Film {k}");
        f.push(
            media
                .insert(&NewMediaItem::film(&title, 2000 + k))
                .await
                .unwrap(),
        );
    }
    let repo = NeighbourRepository::new(&db);

    // typical_scores: empty before the matrix; then MovieLens' mean at each rank
    assert!(repo.typical_scores().await.unwrap().is_empty());
    let matrix = [
        (f[0], f[1], 0.4),
        (f[0], f[2], 0.2),
        (f[1], f[0], 0.6),
        (f[1], f[2], 0.4),
    ];
    repo.replace_all(&matrix).await.unwrap();
    let typical = repo.typical_scores().await.unwrap();
    assert_eq!(typical.len(), 2);
    assert!(
        (typical[0] - 0.5).abs() < 1e-6 && (typical[1] - 0.3).abs() < 1e-6,
        "{typical:?}"
    );
    // kept as they were, until the matrix is another
    assert_eq!(repo.typical_scores().await.unwrap(), typical);
    repo.replace_all(&[(f[0], f[1], 0.3)]).await.unwrap();
    assert_eq!(repo.typical_scores().await.unwrap(), [0.3]);
    repo.replace_all(&matrix).await.unwrap();

    // replace_for: one title's rows from one source; itself and repeats left out
    repo.replace_for(
        f[0],
        NeighbourSource::Tmdb,
        &[(f[3], 0.5), (f[0], 0.9), (f[3], 0.1), (f[1], 0.45)],
    )
    .await
    .unwrap();
    // of: any source, a pair two sources agree on once at its best score
    assert_eq!(
        repo.of(f[0], 10).await.unwrap(),
        vec![(f[3], 0.5), (f[1], 0.45), (f[2], 0.2)]
    );
    assert_eq!(repo.of_many(&[f[0]]).await.unwrap().len(), 3);
    // asked again: the old rows for that source go, the others stay
    repo.replace_for(f[0], NeighbourSource::Tmdb, &[(f[4], 0.3)])
        .await
        .unwrap();
    assert_eq!(
        repo.of(f[0], 10).await.unwrap(),
        vec![(f[1], 0.4), (f[4], 0.3), (f[2], 0.2)]
    );
    // the matrix again, with that title in it and then without: TMDB's rows are not its to take
    repo.replace_all(&matrix).await.unwrap();
    assert_eq!(repo.of(f[0], 10).await.unwrap().len(), 3);
    repo.replace_all(&[(f[1], f[0], 0.6)]).await.unwrap();
    assert_eq!(repo.of(f[0], 10).await.unwrap(), vec![(f[4], 0.3)]);
    repo.replace_all(&matrix).await.unwrap();
    // answered with nothing: recorded as asked all the same
    repo.replace_for(f[5], NeighbourSource::AniList, &[])
        .await
        .unwrap();

    // due: not asked of that source this week, in the order given
    assert_eq!(
        repo.due(NeighbourSource::Tmdb, &[f[5], f[0], f[1]], 7)
            .await
            .unwrap(),
        vec![f[5], f[1]]
    );
    assert_eq!(
        repo.due(NeighbourSource::AniList, &[f[5], f[0]], 7)
            .await
            .unwrap(),
        vec![f[0]]
    );
    sqlx::query("UPDATE neighbours_asked SET asked_at = datetime('now', '-8 days')")
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(
        repo.due(NeighbourSource::Tmdb, &[f[0]], 7).await.unwrap(),
        vec![f[0]]
    );

    // last_asked: when, and how many titles have rows
    let (at, titles) = repo.last_asked(NeighbourSource::Tmdb).await.unwrap();
    assert!(at.is_some());
    assert_eq!(titles, 1);
    assert_eq!(
        repo.last_asked(NeighbourSource::MovieLens).await.unwrap().0,
        None
    );

    // a MovieLens rebuild replaces only MovieLens' rows; titles counts only them
    assert_eq!(repo.titles().await.unwrap(), 2);
    repo.replace_all(&[(f[2], f[0], 0.7)]).await.unwrap();
    assert_eq!(repo.titles().await.unwrap(), 1);
    assert_eq!(repo.of(f[0], 10).await.unwrap(), vec![(f[4], 0.3)]);
}

#[tokio::test]
async fn external_ids_in_batches_surface() {
    // ADR-0054 step 3: a live source asked by its own ids, answering in them.
    use sinephile_persistence::IdSource;
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let a = media.insert(&NewMediaItem::film("A", 2001)).await.unwrap();
    let b = media.insert(&NewMediaItem::film("B", 2002)).await.unwrap();
    let c = media.insert(&NewMediaItem::film("C", 2003)).await.unwrap();
    media
        .add_external_id(a, IdSource::Anilist, "11", 1.0)
        .await
        .unwrap();
    media
        .add_external_id(b, IdSource::Anilist, "12", 1.0)
        .await
        .unwrap();
    media
        .add_external_id(b, IdSource::Imdb, "tt0000012", 1.0)
        .await
        .unwrap();

    // external_ids_of: those that have one at that source
    let of = media
        .external_ids_of(IdSource::Anilist, &[a, b, c])
        .await
        .unwrap();
    assert_eq!(of.len(), 2);
    assert_eq!(of[&a], "11");
    assert_eq!(of[&b], "12");

    // items_by_external: those the catalogue holds
    let by = media
        .items_by_external(
            IdSource::Anilist,
            &["12".to_string(), "99".to_string(), "11".to_string()],
        )
        .await
        .unwrap();
    assert_eq!(by.len(), 2);
    assert_eq!(by["11"], a);
    assert_eq!(by["12"], b);
    assert!(media
        .items_by_external(IdSource::Imdb, &["12".to_string()])
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn made_alike_surface() {
    // ADR-0054 step 5: a title nobody has rated reaches a profile through its maker.
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let person = |name: &'static str| {
        let db = &db;
        async move {
            sqlx::query_scalar::<_, i64>("INSERT INTO people (name) VALUES (?) RETURNING id")
                .bind(name)
                .fetch_one(db.pool())
                .await
                .unwrap()
        }
    };
    let credit = |item: i64, who: i64, role: &'static str| {
        let db = &db;
        async move {
            sqlx::query("INSERT INTO credits (media_item_id, person_id, role) VALUES (?, ?, ?)")
                .bind(item)
                .bind(who)
                .bind(role)
                .execute(db.pool())
                .await
                .unwrap();
        }
    };
    let maker = person("A Director").await;
    let creator = person("A Creator").await;
    let actor = person("An Actor").await;
    let loved = media
        .insert(&NewMediaItem::film("Loved", 1979))
        .await
        .unwrap();
    let older = media
        .insert(&NewMediaItem::film("Older", 1972))
        .await
        .unwrap();
    let newer = media
        .insert(&NewMediaItem::film("Newer", 2026))
        .await
        .unwrap();
    let middle = media
        .insert(&NewMediaItem::film("Middle", 1986))
        .await
        .unwrap();
    let acted = media
        .insert(&NewMediaItem::film("Acted In", 2025))
        .await
        .unwrap();
    let show = media
        .insert(&NewMediaItem::film("A Show", 2024))
        .await
        .unwrap();
    let loved_show = media
        .insert(&NewMediaItem::film("Loved Show", 2020))
        .await
        .unwrap();
    for item in [loved, older, newer, middle] {
        credit(item, maker, "director").await;
    }
    credit(loved, actor, "actor").await;
    credit(acted, actor, "actor").await;
    credit(loved_show, creator, "creator").await;
    credit(show, creator, "creator").await;

    // newest first, at most two each; the loved title itself and an actor's work left out
    let rows = media.made_alike(&[loved, loved_show], 2).await.unwrap();
    let mine: Vec<(i64, i64)> = rows
        .iter()
        .filter(|r| r.0 == loved)
        .map(|r| (r.1, r.3))
        .collect();
    // the director's two newest (Newer, Middle); Older is past the limit
    assert_eq!(mine, vec![(maker, newer), (maker, middle)]);
    assert!(rows.iter().all(|r| r.3 != acted));
    assert!(rows.contains(&(loved_show, creator, "A Creator".to_string(), show)));
    let wider = media.made_alike(&[loved], 4).await.unwrap();
    let titles: Vec<i64> = wider.iter().map(|r| r.3).collect();
    assert_eq!(titles, vec![newer, middle, older]);
    assert_eq!(wider[0].2, "A Director");
    assert!(media.made_alike(&[], 4).await.unwrap().is_empty());
}

#[tokio::test]
async fn rising_surface() {
    // ADR-0054 step 6: what gained most in its last change, lately.
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let mut ids = Vec::new();
    for (k, (votes, previous, when)) in [
        (50_000, Some(40_000), "now"),      // gained 10,000
        (9_000, Some(1_000), "now"),        // gained 8,000
        (80_000, Some(79_000), "now"),      // gained 1,000
        (90_000, Some(10_000), "-30 days"), // gained 80,000, but a month ago
        (30_000, None, "now"),              // first rated: nothing before it
        (700, Some(100), "now"),            // too few votes to count
    ]
    .into_iter()
    .enumerate()
    {
        let id = media
            .insert(&NewMediaItem::film(format!("Film {k}"), 2026))
            .await
            .unwrap();
        sqlx::query(
            "UPDATE media_items SET rating_votes = ?, previous_votes = ?,
                    votes_changed_at = datetime('now', ?) WHERE id = ?",
        )
        .bind(votes)
        .bind(previous)
        .bind(if when == "now" { "+0 days" } else { when })
        .bind(id)
        .execute(db.pool())
        .await
        .unwrap();
        ids.push(id);
    }
    assert_eq!(
        media.rising(2, 1_000, 10).await.unwrap(),
        vec![(ids[0], 10_000), (ids[1], 8_000), (ids[2], 1_000)]
    );
    assert_eq!(media.rising(2, 1_000, 1).await.unwrap().len(), 1);
    assert_eq!(
        media.rising(60, 1_000, 1).await.unwrap(),
        vec![(ids[3], 80_000)]
    );

    // keep_rising / kept_rising: the list kept for Home, best first
    assert!(media.kept_rising().await.unwrap().is_empty());
    assert_eq!(media.keep_rising(2, 1_000, 2).await.unwrap(), 2);
    assert_eq!(
        media.kept_rising().await.unwrap(),
        vec![(ids[0], 10_000), (ids[1], 8_000)]
    );
    assert_eq!(media.keep_rising(2, 1_000_000, 2).await.unwrap(), 0);
    assert!(media.kept_rising().await.unwrap().is_empty());
}

#[tokio::test]
async fn core_ids_for_vectors_surface() {
    // The published graph's titles: core, described at least MIN_SYNOPSIS long, and not
    // described since by the launch's meaning job (ADR-0054: those are the companion's).
    use sinephile_persistence::repositories::{CatalogueRepository, MeaningRepository};
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let long = "a synopsis long enough to be worth a vector. ".repeat(8);
    let mut ids = Vec::new();
    for k in 0..4 {
        let id = media
            .insert(&NewMediaItem::film(format!("Film {k}"), 2000))
            .await
            .unwrap();
        sqlx::query("UPDATE media_items SET in_core = ? WHERE id = ?")
            .bind(k != 3)
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
        ids.push(id);
    }
    sqlx::query("UPDATE media_items SET synopsis = ? WHERE id IN (?, ?)")
        .bind(&long)
        .bind(ids[0])
        .bind(ids[1])
        .execute(db.pool())
        .await
        .unwrap();
    let repo = CatalogueRepository::new(&db);
    // in id order, the core tier only; a title without enough text is a gap
    assert_eq!(
        repo.core_ids_for_vectors().await.unwrap(),
        vec![Some(ids[0]), Some(ids[1]), None]
    );
    // described by the meaning job: still a gap in the published graph
    let meaning = MeaningRepository::new(&db);
    meaning.described(ids[2], &long, "wikipedia").await.unwrap();
    meaning.described(ids[1], &long, "anilist").await.unwrap();
    assert_eq!(
        repo.core_ids_for_vectors().await.unwrap(),
        vec![Some(ids[0]), None, None]
    );
    // described_ids: those of the given the job wrote
    let ours = meaning.described_ids(&ids).await.unwrap();
    assert_eq!(ours.len(), 2);
    assert!(ours.contains(&ids[1]) && ours.contains(&ids[2]));
}

#[tokio::test]
async fn discovery_repository_surface() {
    // Phase 18 (migration 0034): which arm showed what, and what came of it.
    use sinephile_persistence::repositories::{DiscoveryRepository, Happened};
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let mut f = Vec::new();
    for k in 0..6 {
        let mut item = NewMediaItem::film(format!("Film {k}"), 2000 + k);
        item.runtime_minutes = Some(100);
        f.push(media.insert(&item).await.unwrap());
    }
    let profiles = ProfileRepository::new(&db);
    let me = profiles.create("me", true).await.unwrap();
    let them = profiles.create("them", false).await.unwrap();
    let repo = DiscoveryRepository::new(&db);

    // Viewed before it was shown: not the arm's doing.
    sqlx::query(
        "INSERT INTO watch_events (profile_id, media_item_id, started_at, completed)
         VALUES (?, ?, '2020-01-01 10:00:00', 1)",
    )
    .bind(me)
    .bind(f[5])
    .execute(db.pool())
    .await
    .unwrap();

    // record_shown: the first arm to show a title keeps it
    repo.record_shown(
        me,
        &[
            (f[0], "deep_cut"),
            (f[1], "canon"),
            (f[2], "familiar"),
            (f[3], "stretch"),
            (f[4], "blind_spot"),
            (f[5], "bridge"),
        ],
        "evening",
    )
    .await
    .unwrap();
    repo.record_shown(me, &[(f[0], "canon")], "day")
        .await
        .unwrap();

    // What happened after: finished, stopped in the first fifth, saved, rated, dismissed.
    profiles
        .record_viewing(me, f[0], 6_000, true, 6_000)
        .await
        .unwrap();
    profiles
        .record_viewing(me, f[1], 600, false, 600)
        .await
        .unwrap();
    profiles.add_to_watchlist(me, f[2], None).await.unwrap();
    profiles.rate(me, f[3], Some(2)).await.unwrap();
    // Another profile's doings are not this profile's.
    profiles
        .record_viewing(them, f[4], 6_000, true, 6_000)
        .await
        .unwrap();
    // completed_titles: finished by any profile, never one stopped part-way
    let done = profiles.completed_titles().await.unwrap();
    assert!(done.contains(&f[0]) && done.contains(&f[4]), "{done:?}");
    assert!(!done.contains(&f[1]));
    // dismiss: the latest kept, with the part of the day it was said in
    repo.dismiss(me, f[4], "not_for_me", "late").await.unwrap();
    repo.dismiss(me, f[4], "not_right_now", "late")
        .await
        .unwrap();

    // happened
    let mut got: Vec<(i64, String, String, String)> = repo
        .happened(me)
        .await
        .unwrap()
        .into_iter()
        .map(
            |Happened {
                 media_item_id,
                 arm,
                 context,
                 event,
                 ..
             }| (media_item_id, arm, context, event),
        )
        .collect();
    got.sort();
    let s = |x: &str| x.to_string();
    assert_eq!(
        got,
        vec![
            (f[0], s("deep_cut"), s("evening"), s("completed")),
            (f[1], s("canon"), s("evening"), s("abandoned")),
            (f[2], s("familiar"), s("evening"), s("watchlisted")),
            (f[3], s("stretch"), s("evening"), s("not_for_me")),
            (f[4], s("blind_spot"), s("late"), s("not_right_now")),
        ]
    );
    assert!(repo.happened(them).await.unwrap().is_empty());

    // dismissed / undismiss
    let dismissed = repo.dismissed(me).await.unwrap();
    assert_eq!(dismissed.len(), 1);
    assert_eq!(
        (dismissed[0].0, dismissed[0].1.as_str()),
        (f[4], "not_right_now")
    );
    assert!(repo.undismiss(me, f[4]).await.unwrap());
    assert!(!repo.undismiss(me, f[4]).await.unwrap());
    assert!(repo.dismissed(me).await.unwrap().is_empty());
}

/// `SearchRepository::person_named` and `works_of` (ADR-0057), on a database of their own:
/// the shared one above counts its searchable titles.
#[tokio::test]
async fn search_person_surface() {
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let search = SearchRepository::new(&db);
    let probe = media
        .insert(&NewMediaItem::film("Probe Title", 1970))
        .await
        .unwrap();
    // person_named / works_of (ADR-0057: a search for Zendaya found none of her films) —
    // a person named exactly, case and accents aside, and their work best known first
    let mut known = NewMediaItem::film("Known Film", 2021);
    known.rating_votes = Some(900_000);
    let known = media.insert(&known).await.unwrap();
    let mut show = NewMediaItem::film("Known Show", 2019);
    show.kind = Some(MediaKind::Series);
    show.rating_votes = Some(300_000);
    let show = media.insert(&show).await.unwrap();
    let mut chat = NewMediaItem::film("A Talk Show", 2015);
    chat.kind = Some(MediaKind::Series);
    chat.rating_votes = Some(5_000_000);
    let chat = media.insert(&chat).await.unwrap();
    for (id, name) in [(9001, "Timothée Chalamet"), (9002, "Timothée Chalamet")] {
        sqlx::query("INSERT INTO people (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(name)
            .execute(db.pool())
            .await
            .unwrap();
    }
    for (item, person, role) in [
        (known, 9001, "actor"),
        (show, 9001, "director"),
        (chat, 9001, "producer"),
        (probe, 9002, "actor"),
    ] {
        sqlx::query(
            "INSERT INTO credits (media_item_id, person_id, role, billing) VALUES (?, ?, ?, 1)",
        )
        .bind(item)
        .bind(person)
        .bind(role)
        .execute(db.pool())
        .await
        .unwrap();
    }
    for (item, title) in [
        (known, "Known Film"),
        (show, "Known Show"),
        (chat, "A Talk Show"),
    ] {
        search
            .index_item(item, title, "", "Timothée Chalamet", "drama")
            .await
            .unwrap();
    }
    search
        .index_item(
            probe,
            "Probe Title",
            "Alt Probe",
            "A Person Timothée Chalamet",
            "drama",
        )
        .await
        .unwrap();
    let person = search
        .person_named("timothee chalamet")
        .await
        .expect("person_named")
        .expect("named, without the accent");
    assert_eq!(person.id, 9001, "of two with the name, the better known");
    assert!(
        search.person_named("timothee").await.unwrap().is_none(),
        "a whole name only"
    );
    assert!(search.person_named("probe title").await.unwrap().is_none());
    let works = search.works_of(person.id, 10).await.expect("works_of");
    assert_eq!(
        works
            .iter()
            .map(|h| (h.media_item_id, h.why))
            .collect::<Vec<_>>(),
        vec![
            (known, MatchReason::Starring),
            (show, MatchReason::Directed)
        ],
        "best known first; directing, writing and acting only, never producing"
    );
}

#[tokio::test]
async fn browse_repository_surface() {
    // Phase 19 (I79): what the Films and TV Shows index is read from, above the votes floor only.
    use sinephile_persistence::repositories::{BrowseRepository, RegionRepository, Regions};
    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let mut known = NewMediaItem::film("In the Mood for Love", 2000);
    known.rating_votes = Some(180_000);
    let known = media.insert(&known).await.unwrap();
    let mut show = NewMediaItem::film("Twin Peaks", 1990);
    show.kind = Some(MediaKind::Series);
    show.rating_votes = Some(250_000);
    let show = media.insert(&show).await.unwrap();
    let mut obscure = NewMediaItem::film("A Home Video", 2011);
    obscure.rating_votes = Some(12);
    let obscure = media.insert(&obscure).await.unwrap();
    for (id, genre) in [(known, "Romance"), (known, "Drama"), (show, "Mystery")] {
        sqlx::query("INSERT INTO genres (name) VALUES (?) ON CONFLICT DO NOTHING")
            .bind(genre)
            .execute(db.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO media_genres (media_item_id, genre_id) SELECT ?, id FROM genres WHERE name = ?")
            .bind(id)
            .bind(genre)
            .execute(db.pool())
            .await
            .unwrap();
    }
    for (id, name, role) in [
        (known, "Wong Kar-wai", "director"),
        (show, "David Lynch", "creator"),
        (show, "Kyle MacLachlan", "actor"),
    ] {
        let person: i64 = sqlx::query_scalar("INSERT INTO people (name) VALUES (?) RETURNING id")
            .bind(name)
            .fetch_one(db.pool())
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO credits (media_item_id, person_id, role, character) VALUES (?, ?, ?, '')",
        )
        .bind(id)
        .bind(person)
        .bind(role)
        .execute(db.pool())
        .await
        .unwrap();
    }
    sqlx::query("UPDATE media_items SET rating = 81 WHERE id = ?")
        .bind(known)
        .execute(db.pool())
        .await
        .unwrap();
    RegionRepository::new(&db)
        .record(&[Regions {
            media_item_id: known,
            countries: vec!["Hong Kong".into()],
            movements: vec!["Hong Kong Second Wave".into()],
        }])
        .await
        .unwrap();

    // rows — the titles at or over the floor, their genres, regions and makers (actors are not makers)
    let rows = BrowseRepository::new(&db).rows().await.expect("rows");
    let mut titles = rows.titles.clone();
    titles.sort_by_key(|t| t.0);
    assert_eq!(
        titles,
        vec![
            (
                known,
                MediaKind::Film,
                Some(2000),
                180_000,
                Some(81),
                "In the Mood for Love".to_string()
            ),
            (
                show,
                MediaKind::Series,
                Some(1990),
                250_000,
                None,
                "Twin Peaks".to_string()
            ),
        ],
        "the home video under the floor is left out"
    );
    let mut genres = rows.genres.clone();
    genres.sort();
    assert_eq!(
        genres,
        vec![
            (known, "Drama".to_string()),
            (known, "Romance".to_string()),
            (show, "Mystery".to_string())
        ]
    );
    let mut regions = rows.regions.clone();
    regions.sort();
    assert_eq!(
        regions,
        vec![
            (known, "country".to_string(), "Hong Kong".to_string()),
            (
                known,
                "movement".to_string(),
                "Hong Kong Second Wave".to_string()
            ),
        ]
    );
    let mut makers: Vec<(i64, String)> = rows
        .makers
        .iter()
        .map(|(id, _, name)| (*id, name.clone()))
        .collect();
    makers.sort();
    assert_eq!(
        makers,
        vec![
            (known, "Wong Kar-wai".to_string()),
            (show, "David Lynch".to_string())
        ]
    );
    assert!(
        rows.titles.iter().all(|t| t.0 != obscure),
        "12 votes: under the floor, as the index's own WHERE says"
    );
}

#[tokio::test]
async fn playable_repository_surface() {
    // Appendix F, I41 (migration 0036): the films the built-in Internet Archive source serves whole.
    use sinephile_persistence::repositories::PlayableRepository;
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let mut f = Vec::new();
    for k in 0..3 {
        f.push(
            media
                .insert(&NewMediaItem::film(format!("Film {k}"), 1920 + k))
                .await
                .unwrap(),
        );
    }
    let repo = PlayableRepository::new(&db);
    assert!(repo.list(10).await.unwrap().is_empty());
    assert_eq!(repo.fetched_at().await.unwrap(), None);

    // replace: rank order kept, a repeat keeps its first place
    repo.replace(&[f[2], f[0], f[2]], "2026-12-25T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(repo.list(10).await.unwrap(), vec![f[2], f[0]]);
    assert_eq!(repo.list(1).await.unwrap(), vec![f[2]]);
    assert_eq!(
        repo.fetched_at().await.unwrap().as_deref(),
        Some("2026-12-25T00:00:00Z")
    );

    // a refresh replaces the whole list
    repo.replace(&[f[1]], "2027-01-01T00:00:00Z").await.unwrap();
    assert_eq!(repo.list(10).await.unwrap(), vec![f[1]]);
    assert_eq!(
        repo.fetched_at().await.unwrap().as_deref(),
        Some("2027-01-01T00:00:00Z")
    );
}

#[tokio::test]
async fn library_extras_surface() {
    // Appendix F, I15 (migration 0037): a release's extras, kept with their title.
    use sinephile_persistence::repositories::LibraryRepository;
    let db = Db::in_memory().await.expect("open");
    let film = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Sunrise", 1927))
        .await
        .unwrap();
    let repo = LibraryRepository::new(&db);
    let folder = repo.add_folder("D:/Films").await.unwrap();
    assert!(repo.extras_of(film).await.unwrap().is_empty());
    repo.replace_extras(
        folder,
        &[
            (
                "D:/Films/Sunrise/Extras/b.mkv".into(),
                film,
                "Making of".into(),
            ),
            (
                "D:/Films/Sunrise/Extras/a.mkv".into(),
                film,
                "an interview".into(),
            ),
        ],
    )
    .await
    .unwrap();
    // By label, whatever its case.
    assert_eq!(
        repo.extras_of(film).await.unwrap(),
        vec![
            (
                "D:/Films/Sunrise/Extras/a.mkv".to_string(),
                "an interview".to_string()
            ),
            (
                "D:/Films/Sunrise/Extras/b.mkv".to_string(),
                "Making of".to_string()
            ),
        ]
    );
    // A rescan replaces the folder's extras.
    repo.replace_extras(folder, &[]).await.unwrap();
    assert!(repo.extras_of(film).await.unwrap().is_empty());
}

#[tokio::test]
async fn list_repository_surface() {
    // Phase 20, 20.1 (migration 0038): named lists, an order, priority, notes and tags.
    use sinephile_persistence::repositories::{ListRef, ListRepository};
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let a = media
        .insert(&NewMediaItem::film("Sunrise", 1927))
        .await
        .unwrap();
    let b = media
        .insert(&NewMediaItem::film("L'Atalante", 1934))
        .await
        .unwrap();
    let c = media
        .insert(&NewMediaItem::film("Ordet", 1955))
        .await
        .unwrap();
    let profiles = ProfileRepository::new(&db);
    let me = profiles.create("Ada", true).await.unwrap();
    let them = profiles.create("Jon", false).await.unwrap();
    let repo = ListRepository::new(&db);

    // create_list, lists
    let list = repo
        .create_list(me, " Silent ", Some("before 1930"))
        .await
        .unwrap();
    let lists = repo.lists(me).await.unwrap();
    assert_eq!(
        (lists[0].id, lists[0].name.as_str(), lists[0].count),
        (list, "Silent", 0)
    );
    assert!(repo.lists(them).await.unwrap().is_empty());

    // add_to_list (twice: ON CONFLICT), and never into another profile's list
    assert!(repo.add_to_list(me, list, a).await.unwrap());
    assert!(!repo.add_to_list(me, list, a).await.unwrap());
    assert!(repo.add_to_list(me, list, b).await.unwrap());
    assert!(!repo.add_to_list(them, list, c).await.unwrap());

    // entries: a named list appends
    let ids = |v: Vec<sinephile_persistence::repositories::ListEntry>| {
        v.into_iter().map(|e| e.media_item_id).collect::<Vec<_>>()
    };
    assert_eq!(
        ids(repo.entries(me, ListRef::Named(list)).await.unwrap()),
        vec![a, b]
    );
    assert!(repo
        .entries(them, ListRef::Named(list))
        .await
        .unwrap()
        .is_empty());

    // the Watchlist: newest at the top (the trigger places what any writer adds)
    profiles.add_to_watchlist(me, a, None).await.unwrap();
    profiles.add_to_watchlist(me, b, None).await.unwrap();
    profiles.add_to_watchlist(me, c, None).await.unwrap();
    assert_eq!(
        ids(repo.entries(me, ListRef::Watchlist).await.unwrap()),
        vec![c, b, a]
    );
    assert_eq!(profiles.watchlist(me).await.unwrap(), vec![c, b, a]);

    // move_entry, on both kinds; a moved watchlist title moves Home's fingerprint (its rail's order)
    let home = profiles.home_fingerprint(me).await.unwrap();
    assert!(repo.move_entry(me, ListRef::Watchlist, a, 0).await.unwrap());
    assert_ne!(
        profiles.home_fingerprint(me).await.unwrap(),
        home,
        "a reorder moves Home"
    );
    assert_eq!(profiles.watchlist(me).await.unwrap(), vec![a, c, b]);
    assert!(repo
        .move_entry(me, ListRef::Named(list), a, 9)
        .await
        .unwrap());
    assert_eq!(
        ids(repo.entries(me, ListRef::Named(list)).await.unwrap()),
        vec![b, a]
    );
    assert!(!repo
        .move_entry(me, ListRef::Watchlist, 999, 0)
        .await
        .unwrap());

    // set_entry: priority clamped, a blank note is none
    assert!(repo
        .set_entry(me, ListRef::Watchlist, a, 7, Some(" with Mia "))
        .await
        .unwrap());
    assert!(repo
        .set_entry(me, ListRef::Named(list), b, 2, Some("  "))
        .await
        .unwrap());
    assert!(!repo
        .set_entry(them, ListRef::Named(list), b, 1, None)
        .await
        .unwrap());
    let top = &repo.entries(me, ListRef::Watchlist).await.unwrap()[0];
    assert_eq!((top.priority, top.note.as_deref()), (3, Some("with Mia")));
    let first = &repo.entries(me, ListRef::Named(list)).await.unwrap()[0];
    assert_eq!((first.priority, first.note.as_deref()), (2, None));
    assert!(first.added_at.is_some());

    // set_tags, tags_of, all_tags: one tag regardless of case, carried onto every list
    repo.set_tags(
        me,
        a,
        &[
            "Noir".into(),
            "noir".into(),
            " ".into(),
            "date night".into(),
        ],
    )
    .await
    .unwrap();
    repo.set_tags(me, b, &["Noir".into()]).await.unwrap();
    repo.set_tags(them, b, &["mine".into()]).await.unwrap();
    assert_eq!(
        repo.tags_of(me, &[a, b]).await.unwrap().get(&a).cloned(),
        Some(vec!["date night".to_string(), "Noir".to_string()])
    );
    assert_eq!(repo.all_tags(me).await.unwrap()[0], ("Noir".to_string(), 2));
    assert_eq!(
        repo.entries(me, ListRef::Named(list)).await.unwrap()[1].tags,
        vec!["date night".to_string(), "Noir".to_string()]
    );

    // list_named: by name, any case, only one's own
    assert_eq!(repo.list_named(me, "silent").await.unwrap(), Some(list));
    assert_eq!(repo.list_named(them, "Silent").await.unwrap(), None);

    // rate_at and ratings_stored: a dated rating; an older one never replaces a newer
    profiles
        .rate_at(me, a, 7, "2026-12-01T00:00:00Z", "2026-12-01T00:00:00Z")
        .await
        .unwrap();
    profiles
        .rate_at(me, a, 3, "2026-11-01T00:00:00Z", "2026-11-01T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(
        profiles.ratings_stored(me).await.unwrap(),
        vec![(a, 7, "2026-12-01T00:00:00Z".to_string())]
    );
    profiles
        .rate_at(me, a, 9, "2026-12-02T00:00:00Z", "2026-12-10T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(profiles.ratings_stored(me).await.unwrap()[0].1, 9);
    // Migration 0042: what the taste model reads (ratings) dates a rating by the later of the day it was given and
    // the day this app learnt it; ratings_stored keeps the day it was given. The same rating sent again keeps the day
    // it was first learnt (a re-import must not make an old rating fresh); a changed one is learnt anew.
    assert_eq!(
        profiles.ratings(me).await.unwrap()[0].2,
        "2026-12-10T00:00:00Z"
    );
    assert_eq!(
        profiles.ratings_stored(me).await.unwrap()[0].2,
        "2026-12-02T00:00:00Z"
    );
    profiles
        .rate_at(me, a, 9, "2026-12-02T00:00:00Z", "2026-12-20T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(
        profiles.ratings(me).await.unwrap()[0].2,
        "2026-12-10T00:00:00Z"
    );
    profiles
        .rate_at(me, a, 8, "2026-12-02T00:00:00Z", "2026-12-20T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(
        profiles.ratings(me).await.unwrap()[0].2,
        "2026-12-20T00:00:00Z"
    );
    assert!(profiles
        .rate_at(me, a, 11, "2026-12-03T00:00:00Z", "2026-12-03T00:00:00Z")
        .await
        .is_err());

    // add_to_watchlist_at: saved on a day; saved again later keeps the earlier day
    profiles
        .add_to_watchlist_at(them, c, "2026-10-05 00:00:00")
        .await
        .unwrap();
    profiles
        .add_to_watchlist_at(them, c, "2026-11-05 00:00:00")
        .await
        .unwrap();
    assert_eq!(
        repo.entries(them, ListRef::Watchlist).await.unwrap()[0]
            .added_at
            .as_deref(),
        Some("2026-10-05 00:00:00")
    );

    // lists_with
    assert_eq!(repo.lists_with(me, a).await.unwrap(), vec![list]);
    assert!(repo.lists_with(me, c).await.unwrap().is_empty());

    // remove_from_list
    assert!(repo.remove_from_list(me, list, a).await.unwrap());
    assert!(!repo.remove_from_list(them, list, b).await.unwrap());

    // rename_list, delete_list: only one's own
    assert!(repo.rename_list(me, list, "Silents", None).await.unwrap());
    assert!(!repo.rename_list(them, list, "Theirs", None).await.unwrap());
    assert_eq!(repo.lists(me).await.unwrap()[0].name, "Silents");
    assert!(!repo.delete_list(them, list).await.unwrap());
    assert!(repo.delete_list(me, list).await.unwrap());
    assert!(repo.lists(me).await.unwrap().is_empty());
}

#[tokio::test]
async fn availability_repository_surface() {
    // Phase 20, 20.2 (migration 0039): what the sources offered for a title, and when.
    use sinephile_persistence::repositories::{AvailabilityRepository, ListRepository};
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let a = media
        .insert(&NewMediaItem::film("Sunrise", 1927))
        .await
        .unwrap();
    let b = media
        .insert(&NewMediaItem::film("Tabu", 1931))
        .await
        .unwrap();
    let c = media
        .insert(&NewMediaItem::film("City Girl", 1930))
        .await
        .unwrap();
    let profiles = ProfileRepository::new(&db);
    let me = profiles.create("Ada", true).await.unwrap();
    profiles.add_to_watchlist(me, a, None).await.unwrap();
    let lists = ListRepository::new(&db);
    let silent = lists.create_list(me, "Silent", None).await.unwrap();
    lists.add_to_list(me, silent, b).await.unwrap();
    let repo = AvailabilityRepository::new(&db);

    // due: listed titles never asked first (c is on no list)
    assert_eq!(
        repo.due("2026-12-25 00:00:00", 10).await.unwrap(),
        vec![a, b]
    );

    // record and of: a first answer is never "newly available"
    repo.record(a, 3, "2026-12-01 10:00:00").await.unwrap();
    repo.record(b, 0, "2026-12-20 10:00:00").await.unwrap();
    let got = repo.of(&[a, b, c]).await.unwrap();
    assert_eq!(got[&a].streams, 3);
    assert_eq!(got[&a].became_available_at, None);
    assert!(!got.contains_key(&c));

    // none, then some: newly available from then; some again keeps it; none clears it
    repo.record(b, 2, "2026-12-22 10:00:00").await.unwrap();
    assert_eq!(
        repo.of(&[b]).await.unwrap()[&b]
            .became_available_at
            .as_deref(),
        Some("2026-12-22 10:00:00")
    );
    repo.record(b, 4, "2026-12-24 10:00:00").await.unwrap();
    assert_eq!(
        repo.of(&[b]).await.unwrap()[&b]
            .became_available_at
            .as_deref(),
        Some("2026-12-22 10:00:00")
    );
    repo.record(b, 0, "2026-12-25 10:00:00").await.unwrap();
    assert_eq!(repo.of(&[b]).await.unwrap()[&b].became_available_at, None);

    // newly_listed: what became available on this profile's lists since a time, the newest first
    repo.record(c, 0, "2026-12-20 10:00:00").await.unwrap();
    repo.record(c, 1, "2026-12-23 10:00:00").await.unwrap(); // on no list
    let home = profiles.home_fingerprint(me).await.unwrap();
    repo.record(b, 3, "2026-12-26 10:00:00").await.unwrap(); // on the named list, found after none
    assert_ne!(
        profiles.home_fingerprint(me).await.unwrap(),
        home,
        "a title found moves Home (its rail)"
    );
    assert_eq!(
        repo.newly_listed(me, "2026-12-21 00:00:00").await.unwrap(),
        vec![b]
    );
    assert!(repo
        .newly_listed(me, "2026-12-27 00:00:00")
        .await
        .unwrap()
        .is_empty());
    repo.record(b, 0, "2026-12-25 10:00:00").await.unwrap();

    // due again: only what is older than the cut, the oldest first
    assert_eq!(repo.due("2026-12-25 00:00:00", 10).await.unwrap(), vec![a]);
    assert!(repo
        .due("2026-11-01 00:00:00", 10)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn anime_watched_surface() {
    // Phase 20 (MyAnimeList's export): each anime watched, its episodes seen and known, and whether watched whole.
    use sinephile_persistence::repositories::EpisodeRepository;
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let kind = |t: &str, k: MediaKind| NewMediaItem {
        kind: Some(k),
        ..NewMediaItem::film(t, 1998)
    };
    let bebop = media
        .insert(&kind("Cowboy Bebop", MediaKind::AnimeSeries))
        .await
        .unwrap();
    let akira = media
        .insert(&kind("Akira", MediaKind::AnimeFilm))
        .await
        .unwrap();
    let heat = media
        .insert(&NewMediaItem::film("Heat", 1995))
        .await
        .unwrap();
    let episodes = EpisodeRepository::new(&db);
    episodes.create_series(bebop, true).await.unwrap();
    let mut eps = Vec::new();
    for n in 1..=2 {
        let ep = media
            .insert(&kind(&format!("Session {n}"), MediaKind::Episode))
            .await
            .unwrap();
        episodes
            .create_episode(ep, bebop, None, Some(1), Some(n), None)
            .await
            .unwrap();
        eps.push(ep);
    }
    let repo = ProfileRepository::new(&db);
    let me = repo.create("Ada", true).await.unwrap();
    for (id, at) in [
        (eps[0], "2024-01-01 20:00:00"),
        (eps[0], "2024-01-02 20:00:00"),
        (akira, "2024-02-02 20:00:00"),
        (heat, "2024-02-03 20:00:00"),
    ] {
        repo.record_watch_at(me, id, 1_000, true, at).await.unwrap();
    }
    // An abandoned viewing (completed false) is not a watch.
    repo.record_viewing(me, eps[1], 60, false, 60)
        .await
        .unwrap();
    assert_eq!(
        repo.anime_watched(me).await.unwrap(),
        vec![(bebop, 1, 2, false), (akira, 0, 0, true)]
    );
    // watch_started_at: a recorded viewing's start, as stored
    let ev = repo
        .record_viewing(me, akira, 7_000, true, 7_000)
        .await
        .unwrap();
    assert!(repo
        .watch_started_at(ev)
        .await
        .unwrap()
        .is_some_and(|t| t.len() >= 19));
    assert_eq!(repo.watch_started_at(-1).await.unwrap(), None);
}

#[tokio::test]
async fn sync_repository_surface() {
    // Phase 20, 20.4 (migration 0040): links, the queue, conflicts, unplaced, state; and remove_watch_at.
    use sinephile_persistence::repositories::{SyncRepository, SyncState};
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let a = media
        .insert(&NewMediaItem::film("Sunrise", 1927))
        .await
        .unwrap();
    let b = media
        .insert(&NewMediaItem::film("Tabu", 1931))
        .await
        .unwrap();
    let profiles = ProfileRepository::new(&db);
    let me = profiles.create("Ada", true).await.unwrap();
    let them = profiles.create("Jon", false).await.unwrap();
    let repo = SyncRepository::new(&db);
    const T: &str = "trakt";

    // link, links: a second link keeps a remote id learnt earlier when given none
    repo.link(
        me,
        T,
        "watch",
        a,
        "2024-03-01 21:00:00",
        "991",
        Some("2024-03-01T21:00:00Z"),
        "2026-12-25T10:00:00Z",
    )
    .await
    .unwrap();
    repo.link(
        me,
        T,
        "watch",
        a,
        "2024-03-01 21:00:00",
        "",
        None,
        "2026-12-26T10:00:00Z",
    )
    .await
    .unwrap();
    repo.link(
        me,
        T,
        "rating",
        b,
        "",
        "",
        Some("2024-01-01T00:00:00Z"),
        "2026-12-25T10:00:00Z",
    )
    .await
    .unwrap();
    let watches = repo.links(me, T, "watch").await.unwrap();
    assert_eq!(watches.len(), 1);
    assert_eq!(
        (watches[0].remote_id.as_str(), watches[0].synced_at.as_str()),
        ("991", "2026-12-26T10:00:00Z")
    );
    assert!(repo.links(them, T, "watch").await.unwrap().is_empty());
    // unlink
    assert!(repo.unlink(me, T, "rating", b, "").await.unwrap());
    assert!(!repo.unlink(me, T, "rating", b, "").await.unwrap());

    // enqueue (the same write once), queue, queue_failed, dequeue
    assert!(repo
        .enqueue(me, T, "rate", b, "2026-12-25T09:00:00Z", Some(8), None)
        .await
        .unwrap());
    assert!(!repo
        .enqueue(me, T, "rate", b, "2026-12-25T09:00:00Z", Some(8), None)
        .await
        .unwrap());
    assert!(repo
        .enqueue(
            me,
            T,
            "remove_watch",
            a,
            "2024-03-01 21:00:00",
            None,
            Some("991")
        )
        .await
        .unwrap());
    let q = repo.queue(me, T).await.unwrap();
    assert_eq!(q.len(), 2);
    assert_eq!(
        (q[0].op.as_str(), q[0].value, q[1].remote_id.as_deref()),
        ("rate", Some(8), Some("991"))
    );
    repo.queue_failed(q[0].id, "Trakt answered 503")
        .await
        .unwrap();
    let q2 = repo.queue(me, T).await.unwrap();
    assert_eq!(
        (q2[0].attempts, q2[0].last_error.as_deref()),
        (1, Some("Trakt answered 503"))
    );
    repo.dequeue(q[1].id).await.unwrap();
    assert_eq!(repo.queue(me, T).await.unwrap().len(), 1);

    // add_conflict, conflicts, conflict, resolve_conflict
    let c = repo
        .add_conflict(
            me,
            T,
            "rating",
            b,
            "8",
            "6",
            "2026-12-24T08:00:00Z",
            "service",
            "2026-12-25T10:00:00Z",
        )
        .await
        .unwrap();
    assert_eq!(repo.conflicts(me, T).await.unwrap()[0].other, "6");
    assert_eq!(
        repo.conflict(me, c).await.unwrap().unwrap().other_side,
        "service"
    );
    assert!(repo.conflict(them, c).await.unwrap().is_none());
    assert!(!repo.resolve_conflict(them, c).await.unwrap());
    assert!(repo.resolve_conflict(me, c).await.unwrap());
    assert!(repo.conflicts(me, T).await.unwrap().is_empty());

    // put_unplaced (twice: said again), unplaced, drop_unplaced
    repo.put_unplaced(
        me,
        T,
        "watch",
        "imdb:tt9999999",
        "Unknown Film",
        Some(2030),
        "{}",
        "2026-12-25T10:00:00Z",
    )
    .await
    .unwrap();
    repo.put_unplaced(
        me,
        T,
        "watch",
        "imdb:tt9999999",
        "Unknown Film",
        Some(2030),
        "{}",
        "2026-12-26T10:00:00Z",
    )
    .await
    .unwrap();
    let un = repo.unplaced(me, T).await.unwrap();
    assert_eq!(
        (un.len(), un[0].seen_at.as_str()),
        (1, "2026-12-26T10:00:00Z")
    );
    assert!(repo
        .drop_unplaced(me, T, "watch", "imdb:tt9999999")
        .await
        .unwrap());

    // state, set_state: an error keeps what the last good run recorded
    assert_eq!(repo.state(me, T).await.unwrap(), SyncState::default());
    let good = SyncState {
        activities: Some("{}".into()),
        synced_at: Some("2026-12-25T10:00:00Z".into()),
        moved: Some("{\"in\":3}".into()),
        last_error: None,
    };
    repo.set_state(me, T, &good).await.unwrap();
    repo.set_state(
        me,
        T,
        &SyncState {
            last_error: Some("Trakt answered 503".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let st = repo.state(me, T).await.unwrap();
    assert_eq!(
        (st.synced_at, st.last_error.as_deref()),
        (good.synced_at.clone(), Some("Trakt answered 503"))
    );

    // forget
    repo.forget(me, T).await.unwrap();
    assert!(
        repo.links(me, T, "watch").await.unwrap().is_empty()
            && repo.queue(me, T).await.unwrap().is_empty()
    );
    assert_eq!(repo.state(me, T).await.unwrap(), SyncState::default());

    // remove_watch_at: one watch, by its start
    profiles
        .record_watch_at(me, a, 5_000, true, "2024-03-01 21:00:00")
        .await
        .unwrap();
    profiles
        .record_watch_at(me, a, 5_000, true, "2025-06-02 20:00:00")
        .await
        .unwrap();
    assert!(profiles
        .remove_watch_at(me, a, "2024-03-01 21:00:00")
        .await
        .unwrap());
    assert!(!profiles
        .remove_watch_at(me, a, "2024-03-01 21:00:00")
        .await
        .unwrap());
    assert_eq!(profiles.viewings(me).await.unwrap().len(), 1);
}

#[tokio::test]
async fn library_file_shapes_surface() {
    // Phase 20, I32: each present file's height, codec, size and length; missing and ignored files left out.
    use sinephile_persistence::repositories::library::{NewLocalFile, Probe};
    use sinephile_persistence::repositories::LibraryRepository;
    let db = Db::in_memory().await.expect("open");
    let repo = LibraryRepository::new(&db);
    let folder = repo.add_folder("D:/Films").await.unwrap();
    let mut ids = Vec::new();
    for (path, size) in [
        ("D:/Films/a.mkv", 4_000),
        ("D:/Films/b.mkv", 3_000),
        ("D:/Films/c.mkv", 2_000),
    ] {
        let up = repo
            .upsert_file(&NewLocalFile {
                folder_id: folder,
                path,
                size_bytes: size,
                modified_at: None,
            })
            .await
            .unwrap();
        ids.push(repo.file_by_path(path).await.unwrap().unwrap().id);
        let _ = up;
    }
    repo.set_probe(
        ids[0],
        &Probe {
            duration_seconds: Some(6_000),
            video_codec: Some("hevc".into()),
            audio_codec: None,
            width: Some(1920),
            height: Some(1080),
            audio_languages: vec![],
            container_title: None,
        },
    )
    .await
    .unwrap();
    repo.mark_missing(ids[1]).await.unwrap();
    repo.set_ignored(ids[2], true).await.unwrap();
    assert_eq!(
        repo.file_shapes().await.unwrap(),
        vec![(Some(1080), Some("hevc".to_string()), 4_000, Some(6_000))]
    );
}

#[tokio::test]
async fn hide_from_history_surface() {
    // Phase 20, I59: a title's watches, place and signals go (a show's episodes' too); its rating stays.
    use sinephile_persistence::repositories::profiles::PlaybackPosition;
    use sinephile_persistence::repositories::EpisodeRepository;
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let film = media
        .insert(&NewMediaItem::film("Sunrise", 1927))
        .await
        .unwrap();
    let show = media
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Series),
            ..NewMediaItem::film("Twin Peaks", 1990)
        })
        .await
        .unwrap();
    let ep = media
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Episode),
            ..NewMediaItem::film("Pilot", 1990)
        })
        .await
        .unwrap();
    EpisodeRepository::new(&db)
        .create_series(show, true)
        .await
        .unwrap();
    EpisodeRepository::new(&db)
        .create_episode(ep, show, None, Some(1), Some(1), None)
        .await
        .unwrap();
    let repo = ProfileRepository::new(&db);
    let me = repo.create("Ada", true).await.unwrap();
    repo.record_watch_at(me, film, 5_000, true, "2026-01-01 20:00:00")
        .await
        .unwrap();
    repo.record_watch_at(me, ep, 3_000, true, "2026-01-02 20:00:00")
        .await
        .unwrap();
    repo.save_position(
        me,
        &PlaybackPosition {
            media_item_id: ep,
            position_seconds: 60,
            duration_seconds: Some(3_000),
            audio_language: None,
            subtitle_language: None,
        },
    )
    .await
    .unwrap();
    repo.record_signal(me, film, "detail").await.unwrap();
    repo.rate(me, film, Some(8)).await.unwrap();
    assert_eq!(repo.hide_from_history(me, show).await.unwrap(), 1);
    assert!(repo.position(me, ep).await.unwrap().is_none());
    assert_eq!(repo.hide_from_history(me, film).await.unwrap(), 1);
    assert!(repo.viewings(me).await.unwrap().is_empty());
    assert_eq!(
        repo.rating(me, film).await.unwrap(),
        Some(8),
        "a rating was said, not watched"
    );
}

#[tokio::test]
async fn follows_and_upcoming_surface() {
    // Phase 20, I47: following a show, and the next airings of what a profile follows, soonest first.
    use sinephile_persistence::repositories::EpisodeRepository;
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let series = |t: &str| NewMediaItem {
        kind: Some(MediaKind::AnimeSeries),
        ..NewMediaItem::film(t, 2024)
    };
    let frieren = media.insert(&series("Frieren")).await.unwrap();
    let dandadan = media.insert(&series("Dandadan")).await.unwrap();
    let other = media.insert(&series("Not followed")).await.unwrap();
    let episodes = EpisodeRepository::new(&db);
    for (id, ep, at) in [
        (frieren, 12, 2_000),
        (dandadan, 3, 1_500),
        (other, 1, 1_200),
    ] {
        episodes.set_next_airing(id, ep, at).await.unwrap();
    }
    let repo = ProfileRepository::new(&db);
    let me = repo.create("Ada", true).await.unwrap();
    // follow, follows
    assert!(repo.follow(me, frieren, true).await.unwrap());
    assert!(!repo.follow(me, frieren, true).await.unwrap());
    assert!(repo.follows(me, frieren).await.unwrap());
    repo.add_to_watchlist(me, dandadan, None).await.unwrap();
    // upcoming: the followed and the saved, soonest first; what aired before `since` is past
    assert_eq!(
        episodes.upcoming(me, 1_000, 10).await.unwrap(),
        vec![(dandadan, 3, 1_500), (frieren, 12, 2_000)]
    );
    assert_eq!(
        episodes.upcoming(me, 1_600, 10).await.unwrap(),
        vec![(frieren, 12, 2_000)]
    );
    assert!(repo.follow(me, frieren, false).await.unwrap());
    assert!(!repo.follows(me, frieren).await.unwrap());
    assert_eq!(episodes.upcoming(me, 1_600, 10).await.unwrap(), vec![]);
    // keep_next / kept_shows: keeping follows; 0 keeps none and follows still; unfollowed, nothing is kept (I13)
    repo.keep_next(me, frieren, 3, Some("ja"), Some("full_hd"))
        .await
        .expect("keep_next");
    assert!(repo.follows(me, frieren).await.unwrap());
    let kept = repo.kept_shows().await.expect("kept_shows");
    assert_eq!(kept.len(), 1);
    assert_eq!(
        (kept[0].profile_id, kept[0].series_id, kept[0].episodes),
        (me, frieren, 3)
    );
    assert_eq!(
        (kept[0].audio.as_deref(), kept[0].quality.as_deref()),
        (Some("ja"), Some("full_hd"))
    );
    repo.keep_next(me, frieren, 0, None, None).await.unwrap();
    assert!(repo.kept_shows().await.unwrap().is_empty());
    assert!(repo.follows(me, frieren).await.unwrap());
    repo.keep_next(me, frieren, 1, None, None).await.unwrap();
    repo.follow(me, frieren, false).await.unwrap();
    assert!(repo.kept_shows().await.unwrap().is_empty());
}

/// Phase 24, I12 and I13: a show's episodes in the order they are watched, each with what decides whether to fetch it.
#[tokio::test]
async fn a_shows_run_says_what_is_out_seen_here_and_coming() {
    use sinephile_persistence::repositories::{
        DownloadRepository, DownloadState, FileMatch, LibraryRepository, MatchMethod, NewDownload,
        NewLocalFile, RunEpisode,
    };
    let db = Db::in_memory().await.expect("open");
    let media = MediaRepository::new(&db);
    let repo = EpisodeRepository::new(&db);
    let show = media
        .insert(&NewMediaItem {
            kind: Some(MediaKind::AnimeSeries),
            ..NewMediaItem::film("Frieren", 2023)
        })
        .await
        .unwrap();
    repo.create_series(show, false).await.unwrap();
    let mut ids = Vec::new();
    for (season, number, year, aired) in [
        (Some(0), Some(1), 2023, None),
        (Some(2), Some(2), 2024, None),
        (Some(1), Some(2), 2023, Some("2023-10-06")),
        (Some(1), Some(1), 2023, None),
        (Some(2), Some(1), 2024, None),
        (Some(1), Some(3), 2023, Some("2999-01-01")),
        (Some(1), Some(4), 2999, None),
        (None, None, 2023, None),
    ] {
        let id = media
            .insert(&NewMediaItem {
                kind: Some(MediaKind::Episode),
                ..NewMediaItem::film("An Episode", year)
            })
            .await
            .unwrap();
        repo.create_episode(id, show, None, season, number, None)
            .await
            .unwrap();
        sqlx::query("UPDATE episodes SET air_date = ? WHERE media_item_id = ?")
            .bind(aired)
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
        ids.push(id);
    }
    let me = ProfileRepository::new(&db).ensure_default().await.unwrap();
    let other = ProfileRepository::new(&db)
        .create("Ada", false)
        .await
        .unwrap();
    // Seen by one profile, begun by the other.
    let profiles = ProfileRepository::new(&db);
    profiles
        .record_viewing(me, ids[3], 1400, true, 1440)
        .await
        .unwrap();
    profiles
        .record_viewing(other, ids[2], 300, false, 300)
        .await
        .unwrap();
    // The season still running: its second episode airs in the far future, and season 1 is untouched by that.
    repo.set_next_airing(show, 2, 4_102_444_800).await.unwrap();
    // One here, one queued, and one that was cancelled and then queued again: its newest download is what counts.
    let library = LibraryRepository::new(&db);
    let folder = library.add_folder("D:/TV").await.unwrap();
    let file = library
        .upsert_file(&NewLocalFile {
            folder_id: folder,
            path: "D:/TV/Frieren S01E02.mkv",
            size_bytes: 1,
            modified_at: None,
        })
        .await
        .unwrap()
        .id();
    library
        .set_match(
            file,
            &FileMatch {
                media_item_id: ids[2],
                confidence: 1.0,
                method: MatchMethod::Metadata,
                covers: 1,
                confirmed: true,
            },
        )
        .await
        .unwrap();
    let downloads = DownloadRepository::new(&db);
    let queue = |id| NewDownload {
        media_item_id: Some(id),
        title: "Frieren",
        source: "infohash:0",
        torrent: None,
        backend: "librqbit",
        priority: 0,
        limit_kib: None,
        not_before: None,
        reason: None,
        file_index: None,
    };
    let first = downloads.add(&queue(ids[4])).await.unwrap();
    downloads
        .set_state(first, DownloadState::Cancelled)
        .await
        .unwrap();
    downloads.add(&queue(ids[4])).await.unwrap();

    let run = repo.run(me, show).await.expect("run");
    let placed: Vec<_> = run
        .iter()
        .map(|e| (e.season, e.number, e.aired, e.watched, e.here))
        .collect();
    assert_eq!(
        placed,
        [
            (Some(1), Some(1), true, true, false),
            (Some(1), Some(2), true, false, true),
            (Some(1), Some(3), false, false, false),
            (Some(1), Some(4), false, false, false),
            (Some(2), Some(1), true, false, false),
            (Some(2), Some(2), false, false, false),
            (None, None, true, false, false),
            (Some(0), Some(1), true, false, false),
        ]
    );
    let played = |run: &[RunEpisode]| -> Vec<i64> {
        run.iter()
            .filter(|e| e.played_at.is_some())
            .map(|e| e.media_item_id)
            .collect()
    };
    assert_eq!(played(&run), [ids[3]]);
    assert_eq!(run[4].download.as_deref(), Some("queued"));
    assert!(run
        .iter()
        .all(|e| e.media_item_id == ids[4] || e.download.is_none()));
    // Each profile has its own.
    let theirs = repo.run(other, show).await.unwrap();
    assert!(theirs.iter().all(|e| !e.watched));
    assert_eq!(played(&theirs), [ids[2]]);
}

/// Appendix F, I27: accepted_files lists what each present, accepted file is, with an episode's place; not a guess
/// waiting in the review queue, an ignored file or a missing one.
#[tokio::test]
async fn accepted_files_are_what_the_library_holds() {
    use sinephile_persistence::repositories::{
        FileMatch, LibraryRepository, MatchMethod, NewLocalFile, Upserted,
    };
    let db = Db::in_memory().await.expect("open");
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
    let s2 = episodes.create_season(series, 2, None).await.unwrap();
    let ep = media
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Episode),
            primary_title: "S2E4".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    episodes
        .create_episode(ep, series, Some(s2), Some(2), Some(4), None)
        .await
        .unwrap();
    let repo = LibraryRepository::new(&db);
    let folder = repo.add_folder(r"D:\Films").await.unwrap();
    let add = |path: &'static str, item: i64, confidence: f64| {
        let repo = &repo;
        async move {
            let Upserted::New(id) = repo
                .upsert_file(&NewLocalFile {
                    folder_id: folder,
                    path,
                    size_bytes: 10,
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
                    confidence,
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
    let tabu = add(r"D:\Films\Tabu.mkv", film, 1.0).await;
    add(r"D:\Films\Tabu.guess.mkv", film, 0.1).await;
    let ignored = add(r"D:\Films\Tabu.sample.mkv", film, 1.0).await;
    repo.set_ignored(ignored, true).await.unwrap();
    let gone = add(r"D:\Films\Tabu.old.mkv", film, 1.0).await;
    repo.mark_missing(gone).await.unwrap();
    let episode = add(r"D:\Films\Twin.Peaks.S02E04.mkv", ep, 1.0).await;

    let held = repo.accepted_files().await.unwrap();
    let ids: Vec<i64> = held.iter().map(|a| a.file.id).collect();
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert!(ids.contains(&tabu) && ids.contains(&episode));
    let e = held.iter().find(|a| a.file.id == episode).unwrap();
    assert_eq!(
        (e.series_id, e.season, e.episode, e.covers),
        (Some(series), Some(2), Some(4), 1)
    );
    let f = held.iter().find(|a| a.file.id == tabu).unwrap();
    assert_eq!(
        (f.media_item_id, f.series_id, f.kind.as_str()),
        (film, None, "film")
    );
    assert_eq!(e.kind, "episode");
}

/// Appendix F, I82 (migration 0046): TMDB's address for a title's picture, kept and replaced; "none" kept as such.
#[tokio::test]
async fn artwork_repository_surface() {
    use sinephile_persistence::repositories::{Address, ArtworkRepository};
    let db = Db::in_memory().await.expect("open");
    let film = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Tabu", 1931))
        .await
        .unwrap();
    let art = ArtworkRepository::new(&db);
    assert_eq!(art.address(film, "poster").await.unwrap(), None);
    art.set_address(
        film,
        "poster",
        Some("https://example.org/p.jpg"),
        "2026-12-26T00:00:00Z",
    )
    .await
    .unwrap();
    art.set_address(film, "backdrop", None, "2026-12-26T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(
        art.address(film, "poster").await.unwrap(),
        Some(Address {
            url: Some("https://example.org/p.jpg".into()),
            fetched_at: "2026-12-26T00:00:00Z".into()
        })
    );
    assert_eq!(
        art.address(film, "backdrop").await.unwrap().unwrap().url,
        None,
        "none is remembered as none"
    );
    art.set_address(
        film,
        "poster",
        Some("https://example.org/q.jpg"),
        "2027-01-02T00:00:00Z",
    )
    .await
    .unwrap();
    assert_eq!(
        art.address(film, "poster")
            .await
            .unwrap()
            .unwrap()
            .fetched_at,
        "2027-01-02T00:00:00Z"
    );
    assert!(
        art.set_address(film, "logo", None, "2026-12-26T00:00:00Z")
            .await
            .is_err(),
        "only poster or backdrop"
    );
}

#[tokio::test]
async fn segment_repository_surface() {
    // Phase 24 (migration 0051): where a copy's openings, recap, credits and chapters are, what a person does when
    // offered a skip, and how they watch each show.
    use sinephile_persistence::repositories::{
        FileMatch, LibraryRepository, MatchMethod, NewLocalFile, SegmentRead, SegmentRepository,
        SegmentRow, SeriesPlayback, SkipHabit, Upserted,
    };
    let db = Db::in_memory().await.expect("open");
    let (media, episodes, library) = (
        MediaRepository::new(&db),
        EpisodeRepository::new(&db),
        LibraryRepository::new(&db),
    );
    let item = |kind, title: &'static str| NewMediaItem {
        kind: Some(kind),
        primary_title: title.into(),
        ..Default::default()
    };
    let film = media
        .insert(&NewMediaItem::film("Sunrise", 1927))
        .await
        .unwrap();
    let series = media
        .insert(&item(MediaKind::Series, "A Show"))
        .await
        .unwrap();
    episodes.create_series(series, false).await.unwrap();
    let season = episodes.create_season(series, 1, None).await.unwrap();
    let mut ep = Vec::new();
    for n in 1..=3 {
        let id = media
            .insert(&item(MediaKind::Episode, "An Episode"))
            .await
            .unwrap();
        episodes
            .create_episode(id, series, Some(season), Some(1), Some(n), None)
            .await
            .unwrap();
        ep.push(id);
    }
    let folder = library.add_folder("D:/TV").await.unwrap();
    let mut files = Vec::new();
    for (path, id, confidence) in [
        ("D:/TV/e2.mkv", ep[1], 0.95),
        ("D:/TV/e1.mkv", ep[0], 0.95),
        ("D:/TV/Sunrise.mkv", film, 0.95),
        ("D:/TV/unsure.mkv", ep[2], 0.3),
    ] {
        let Upserted::New(file) = library
            .upsert_file(&NewLocalFile {
                path,
                size_bytes: 10,
                modified_at: Some("2026-01-01"),
                folder_id: folder,
            })
            .await
            .unwrap()
        else {
            panic!("a new file is added");
        };
        library
            .set_match(
                file,
                &FileMatch {
                    media_item_id: id,
                    confidence,
                    method: MatchMethod::Filename,
                    covers: 1,
                    confirmed: false,
                },
            )
            .await
            .unwrap();
        files.push(file);
    }
    let repo = SegmentRepository::new(&db);

    // local_titles: the episodes in order, then the films; a guess waiting for review is neither.
    let here = repo.local_titles().await.unwrap();
    assert_eq!(
        here.iter().map(|t| t.media_item_id).collect::<Vec<_>>(),
        [ep[0], ep[1], film]
    );
    assert_eq!(
        (here[0].series_id, here[0].season, here[0].episode),
        (Some(series), Some(1), Some(1))
    );
    assert_eq!((here[2].series_id, here[2].season), (None, None));

    // season_of: the whole season in order, whichever is asked about; a film has none.
    assert_eq!(repo.season_of(ep[1]).await.unwrap(), ep);
    assert!(repo.season_of(film).await.unwrap().is_empty());

    // keep, of, reads
    let read = |source, beside| SegmentRead {
        source,
        media_item_id: ep[0],
        local_file_id: Some(files[1]),
        rules: 1,
        beside,
    };
    assert_eq!(repo.of("file:1").await.unwrap(), None, "never read");
    let part = |kind: &str, from, to| SegmentRow {
        kind: kind.into(),
        from,
        to,
    };
    let found = [
        part("opening", 1.5, Some(31.0)),
        part("credits", 1300.0, None),
        part("chapter", 600.0, None),
    ];
    repo.keep(&read("file:1", ""), &found).await.unwrap();
    let kept = repo.of("file:1").await.unwrap().expect("read");
    assert_eq!(
        kept,
        [found[0].clone(), found[2].clone(), found[1].clone()],
        "in order"
    );
    // Read again beside a new episode: what was known of it is replaced, and nothing found is an answer too.
    repo.keep(&read("file:1", "a,b"), &[]).await.unwrap();
    assert_eq!(repo.of("file:1").await.unwrap(), Some(vec![]));
    assert_eq!(
        repo.reads().await.unwrap()["file:1"],
        (1, "a,b".to_string())
    );
    // A stream belongs to no file, and a file taken out of the library takes its own with it.
    let stream = SegmentRead {
        local_file_id: None,
        ..read("torrent:1", "")
    };
    repo.keep(&stream, &found[..1]).await.unwrap();
    library.delete_file(files[1]).await.unwrap();
    assert_eq!(repo.of("file:1").await.unwrap(), None);
    assert_eq!(
        repo.of("torrent:1").await.unwrap().map(|s| s.len()),
        Some(1)
    );

    // shows_watched: the shows with a position, by anyone
    let profiles = ProfileRepository::new(&db);
    let viewer = profiles.ensure_default().await.unwrap();
    assert!(repo.shows_watched().await.unwrap().is_empty());
    let position = PlaybackPosition {
        media_item_id: ep[0],
        position_seconds: 10,
        duration_seconds: Some(100),
        audio_language: None,
        subtitle_language: None,
    };
    profiles.save_position(viewer, &position).await.unwrap();
    assert_eq!(repo.shows_watched().await.unwrap(), [series]);

    // habit, note_offer, choose_skip: a run of one ends a run of the other, and choosing starts them over
    assert_eq!(
        repo.habit(viewer, "opening").await.unwrap(),
        SkipHabit::default()
    );
    for taken in [false, false, true] {
        repo.note_offer(viewer, "opening", taken).await.unwrap();
    }
    let habit = |passed, taken, chosen: Option<&str>| SkipHabit {
        passed,
        taken,
        chosen: chosen.map(Into::into),
    };
    assert_eq!(
        repo.habit(viewer, "opening").await.unwrap(),
        habit(0, 1, None)
    );
    repo.note_offer(viewer, "opening", false).await.unwrap();
    assert_eq!(
        repo.habit(viewer, "opening").await.unwrap(),
        habit(1, 0, None)
    );
    repo.choose_skip(viewer, "opening", Some("always"))
        .await
        .unwrap();
    assert_eq!(
        repo.habit(viewer, "opening").await.unwrap(),
        habit(0, 0, Some("always"))
    );
    repo.choose_skip(viewer, "opening", None).await.unwrap();
    assert_eq!(
        repo.habit(viewer, "opening").await.unwrap(),
        habit(0, 0, None)
    );
    assert!(repo
        .choose_skip(viewer, "opening", Some("sometimes"))
        .await
        .is_err());

    // playback_of, set_playback (Appendix F, I05)
    assert_eq!(
        repo.playback_of(viewer, series).await.unwrap(),
        SeriesPlayback::default()
    );
    let chosen = SeriesPlayback {
        audio_language: Some("ja".into()),
        audio_title: None,
        subtitle_language: Some("".into()),
        subtitle_title: None,
        subtitle_delay_ms: -250,
    };
    repo.set_playback(viewer, series, &SeriesPlayback::default())
        .await
        .unwrap();
    repo.set_playback(viewer, series, &chosen).await.unwrap();
    assert_eq!(repo.playback_of(viewer, series).await.unwrap(), chosen);
}

#[tokio::test]
async fn live_repository_surface() {
    // Phase 25 (migration 0052): playlists, channels, the guide, favourites, what was watched, recordings.
    use sinephile_persistence::repositories::live::{
        ChannelsAsked, ChannelsOf, GuideName, ListedChannel, LiveProgramme, LiveRepository,
        NewLiveSource, NewRecording, OnAir,
    };
    use std::collections::{HashMap, HashSet};
    let db = Db::in_memory().await.expect("open");
    let repo = LiveRepository::new(&db);
    let profiles = ProfileRepository::new(&db);
    let me = profiles.create("One", true).await.unwrap();
    let them = profiles.create("Two", false).await.unwrap();
    let film = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Sunrise", 1927))
        .await
        .unwrap();

    // add_source, sources, rename_source, set_guide, move_source, set_standing, set_trouble
    let secret: &[u8] = b"wrapped";
    let source = repo
        .add_source(&NewLiveSource {
            kind: "account",
            name: "Mine",
            address: None,
            secret: Some(secret),
            ..Default::default()
        })
        .await
        .unwrap();
    let other = repo
        .add_source(&NewLiveSource {
            kind: "file",
            name: "A file",
            address: Some("C:/tv.m3u"),
            ..Default::default()
        })
        .await
        .unwrap();
    repo.rename_source(source, "Ours").await.unwrap();
    repo.set_guide(source, Some("https://tv.example/guide.xml"), None)
        .await
        .unwrap();
    repo.set_guide(other, None, Some(secret)).await.unwrap();
    repo.move_source(other, Some("D:/tv.m3u"), None)
        .await
        .unwrap();
    repo.set_standing(source, Some(1), Some(9_000))
        .await
        .unwrap();
    repo.set_trouble(source, false, Some("It did not answer."))
        .await
        .unwrap();
    repo.set_trouble(source, true, Some("No guide."))
        .await
        .unwrap();
    let all = repo.sources().await.unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].name, "Ours");
    assert_eq!(all[0].secret.as_deref(), Some(secret));
    assert_eq!(
        all[0].guide.as_deref(),
        Some("https://tv.example/guide.xml")
    );
    assert_eq!(all[1].guide_secret.as_deref(), Some(secret));
    assert_eq!((all[0].at_once, all[0].ends), (Some(1), Some(9_000)));
    assert_eq!(all[0].trouble.as_deref(), Some("It did not answer."));
    assert_eq!(all[0].guide_trouble.as_deref(), Some("No guide."));
    assert_eq!(all[1].address.as_deref(), Some("D:/tv.m3u"));
    assert_eq!(repo.plays(source).await.unwrap(), None);

    // replace_channels, plays, to_match
    let listed = |name: &str, number: i64| ListedChannel {
        known_by: format!("{name}|"),
        name: name.into(),
        number: Some(number),
        category: Some(if number < 3 { "News" } else { "Films" }.into()),
        country: Some("GB".into()),
        given_id: Some(format!("{name}.uk")),
        kept_days: number,
        ..Default::default()
    };
    let first = [
        listed("Alpha", 1),
        listed("Beta 100%", 2),
        listed("Gamma", 3),
    ];
    repo.replace_channels(source, &first, b"plays", 100)
        .await
        .unwrap();
    assert_eq!(
        repo.plays(source).await.unwrap().as_deref(),
        Some(&b"plays"[..])
    );
    let matched = repo.to_match(source).await.unwrap();
    assert_eq!(matched.len(), 3);
    assert_eq!(
        (matched[1].name.as_str(), matched[1].kept_days),
        ("Beta 100%", 2)
    );
    let (alpha, beta, gamma) = (matched[0].id, matched[1].id, matched[2].id);
    let mine = &repo.sources().await.unwrap()[0];
    assert_eq!(
        (mine.channels, mine.read_at, mine.trouble.as_deref()),
        (3, Some(100), None)
    );

    // add_programmes, finish_guide, programmes: a missing end, one no longer said, one long over
    let on = |guide: &str, start: i64, stop: i64, title: &str| LiveProgramme {
        guide_id: guide.into(),
        start,
        stop,
        title: title.into(),
        ..Default::default()
    };
    repo.add_programmes(
        source,
        &[
            on("g1", 100, 200, "Long over"),
            on("g1", 1_000, 0, "Sunrise"),
            on("g1", 2_000, 0, "The News"),
            on("g1", 3_000, 4_000, "Taken out"),
            LiveProgramme {
                category: Some("film".into()),
                year: Some(1927),
                ..on("g3", 1_500, 7_500, "Sunrise")
            },
        ],
    )
    .await
    .unwrap();
    let starts = HashMap::from([
        ("g1".to_owned(), HashSet::from([100, 1_000, 2_000])),
        ("g3".to_owned(), HashSet::from([1_500])),
    ]);
    let known = [(alpha, "g1".to_owned()), (gamma, "g3".to_owned())];
    repo.finish_guide(source, &known, &starts, 500, 600)
        .await
        .unwrap();
    let g1 = ["g1".to_owned()];
    let shown = repo.programmes(source, &g1, 0, 10_000).await.unwrap();
    let times: Vec<_> = shown.iter().map(|p| (p.start, p.stop)).collect();
    assert_eq!(times, [(1_000, 2_000), (2_000, 5_600)]);
    assert_eq!(
        repo.programmes(source, &g1, 2_000, 2_001)
            .await
            .unwrap()
            .len(),
        1,
        "only what is still on"
    );
    let mine = &repo.sources().await.unwrap()[0];
    assert_eq!(
        (
            mine.guide_read_at,
            mine.guide_until,
            mine.guide_trouble.as_deref()
        ),
        (Some(600), Some(7_500), None)
    );

    // unplaced, place, on_air; and a programme that changes its name is nobody's film any more
    let mut names = repo.unplaced(1_200).await.unwrap();
    names.sort_by_key(|n| (n.title.clone(), n.year));
    assert_eq!(names.len(), 3, "the year tells two of one name apart");
    assert_eq!(
        names[1],
        GuideName {
            title: "Sunrise".into(),
            year: Some(1927),
            category: Some("film".into()),
            episodic: false,
            seconds: 6_000,
        }
    );
    repo.place(&[("Sunrise".into(), Some(1927), film)])
        .await
        .unwrap();
    assert_eq!(
        repo.on_air(1_600, 9_000).await.unwrap(),
        [OnAir {
            media_item_id: film,
            channel_id: gamma,
            channel: "Gamma".into(),
            start: 1_500,
            stop: 7_500,
        }]
    );
    repo.add_programmes(source, &[on("g3", 1_500, 7_500, "Sunset")])
        .await
        .unwrap();
    assert_eq!(repo.on_air(1_600, 9_000).await.unwrap(), []);

    // set_favourite, order_favourites, watched, mark, channel, channels, channel_order, channel_counts
    for id in [alpha, gamma, beta] {
        repo.set_favourite(me, id, true).await.unwrap();
    }
    repo.set_favourite(me, beta, false).await.unwrap();
    repo.set_favourite(me, beta, true).await.unwrap();
    repo.order_favourites(me, &[gamma, beta]).await.unwrap();
    repo.watched(me, beta, 50).await.unwrap();
    repo.watched(me, alpha, 60).await.unwrap();
    repo.mark(beta, Some(("It is not there.", 5_000)))
        .await
        .unwrap();
    let everything = ChannelsAsked {
        profile_id: me,
        now: 1_200,
        ..Default::default()
    };
    let ids = |r: (
        i64,
        Vec<sinephile_persistence::repositories::live::LiveChannel>,
    )| { (r.0, r.1.iter().map(|c| c.id).collect::<Vec<_>>()) };
    let asked = |of, text| ChannelsAsked {
        of,
        text,
        ..everything.clone()
    };
    let favourites = asked(ChannelsOf::Favourites, None);
    assert_eq!(
        ids(repo.channels(&favourites, 0, 9).await.unwrap()),
        (3, vec![gamma, beta, alpha])
    );
    let theirs = ChannelsAsked {
        profile_id: them,
        ..favourites.clone()
    };
    assert_eq!(repo.channels(&theirs, 0, 9).await.unwrap().0, 0);
    let recent = asked(ChannelsOf::Recent, None);
    assert_eq!(
        ids(repo.channels(&recent, 0, 9).await.unwrap()),
        (2, vec![alpha, beta])
    );
    assert_eq!(
        ids(repo.channels(&everything, 1, 1).await.unwrap()),
        (3, vec![beta])
    );
    for (text, found) in [
        ("0%", vec![beta]),
        ("sunset", vec![gamma]),
        ("_", vec![]),
        (" ", vec![alpha, beta, gamma]),
    ] {
        let asked = asked(ChannelsOf::All, Some(text));
        assert_eq!(
            ids(repo.channels(&asked, 0, 9).await.unwrap()).1,
            found,
            "{text}"
        );
    }
    let narrowed = ChannelsAsked {
        category: Some("News"),
        country: Some("GB"),
        source_id: Some(source),
        hide_dead_since: Some(4_000),
        ..everything.clone()
    };
    assert_eq!(
        repo.channel_order(&narrowed).await.unwrap(),
        [(alpha, Some(1))]
    );
    let one = repo.channel(me, beta).await.unwrap().unwrap();
    assert!(one.favourite && one.dead_why.as_deref() == Some("It is not there."));
    assert!(!repo.channel(them, beta).await.unwrap().unwrap().favourite);
    repo.mark(beta, None).await.unwrap();
    assert_eq!(repo.channel(me, beta).await.unwrap().unwrap().dead_at, None);
    let counts = repo.channel_counts(me).await.unwrap();
    assert_eq!((counts.all, counts.favourites, counts.recent), (3, 3, 2));
    assert_eq!(
        counts.categories,
        [("News".to_owned(), 2), ("Films".to_owned(), 1)]
    );
    assert_eq!(counts.countries, [("GB".to_owned(), 3)]);
    assert_eq!((counts.kept_days, counts.guide_until), (3, Some(7_500)));

    // A new reading: Alpha moved, Beta went but was chosen, Gamma went and was let go.
    repo.set_favourite(me, gamma, false).await.unwrap();
    repo.replace_channels(
        source,
        &[listed("Delta", 1), listed("Alpha", 7)],
        b"again",
        200,
    )
    .await
    .unwrap();
    let (total, now) = repo.channels(&everything, 0, 9).await.unwrap();
    assert_eq!((total, now[1].id, now[1].number), (2, alpha, Some(7)));
    assert!(now[1].favourite, "a favourite stays one");
    assert!(repo.channel(me, beta).await.unwrap().unwrap().gone);
    assert!(repo.channel(me, gamma).await.unwrap().is_none());
    repo.set_favourite(me, beta, false).await.unwrap();
    assert!(
        repo.channel(me, beta).await.unwrap().is_none(),
        "it was only there because it was chosen"
    );

    // add_recording, recordings, recording, note_recording, move_recording, remove_recording
    let new = |title: &str, start: i64| NewRecording {
        channel_id: alpha,
        title: title.into(),
        media_item_id: Some(film),
        start,
        stop: start + 100,
        ..Default::default()
    };
    let later = repo.add_recording(&new("Later", 9_000)).await.unwrap();
    let over = repo.add_recording(&new("Over", 1_000)).await.unwrap();
    let soon = repo.add_recording(&new("Soon", 5_000)).await.unwrap();
    assert!(repo
        .add_recording(&NewRecording {
            channel_id: gamma,
            ..new("Nowhere", 1)
        })
        .await
        .is_err());
    let files = ["C:/a.mkv".to_owned(), "C:/a 2.mkv".to_owned()];
    repo.note_recording(over, "short", Some("The channel broke off."), &files, 77)
        .await
        .unwrap();
    repo.move_recording(later, 9_100, 9_300).await.unwrap();
    let list = repo.recordings().await.unwrap();
    let titles: Vec<_> = list.iter().map(|r| r.what.title.as_str()).collect();
    assert_eq!(titles, ["Soon", "Later", "Over"]);
    assert_eq!(list[2].files, files);
    assert_eq!((list[2].bytes, list[2].state.as_str()), (77, "short"));
    assert_eq!((list[1].what.start, list[1].what.stop), (9_100, 9_300));
    repo.remove_recording(soon).await.unwrap();
    assert!(repo.recording(soon).await.unwrap().is_none());

    // remove_source: its channels go, what was recorded from them stays under their name.
    repo.remove_source(source).await.unwrap();
    assert_eq!(repo.sources().await.unwrap().len(), 1);
    let kept = repo.recording(over).await.unwrap().unwrap();
    assert_eq!((kept.channel_id, kept.channel.as_str()), (None, "Alpha"));
    assert_eq!(repo.channel_counts(me).await.unwrap().all, 0);
}

/// Every method of `WorkRepository` (Phase 26): what is read, in the tables made for what is watched.
#[tokio::test]
async fn work_repository_surface() {
    use sinephile_persistence::repositories::{
        LibraryRepository, Maker, MeaningRepository, NewLocalFile, NewWork, Numbers, Pair,
        WorkRepository, MAKERS_FROM,
    };
    use sinephile_persistence::Form;

    let db = Db::in_memory().await.expect("open");
    let me = ProfileRepository::new(&db)
        .create("Reader", true)
        .await
        .unwrap();
    let repo = WorkRepository::new(&db);
    let writer = Maker {
        person_id: Some(175),
        name: "A. Writer".into(),
        drew: false,
    };
    let artist = Maker {
        person_id: Some(MAKERS_FROM + 12),
        name: "B. Artist".into(),
        drew: true,
    };
    let manga = NewWork {
        form: Form::Manga,
        title: "Harbour Lights".into(),
        names: vec![
            (TitleVariant::Native, "港の灯".into()),
            (TitleVariant::Alternative, "Minato no Akari".into()),
            (TitleVariant::Alternative, "Lights of the Harbour".into()),
        ],
        makers: vec![writer.clone(), artist.clone()],
        genres: vec!["Drama".into(), "Mystery".into()],
        audience: Some("seinen".into()),
        year: Some(1998),
        ended: Some(2004),
        volumes: Some(18),
        language: Some("ja".into()),
        known: Some(40),
        anilist: Some(30_021),
        article: Some("Harbour Lights (manga)".into()),
        synopsis: None,
        adult: false,
    };
    let novel = NewWork {
        form: Form::Book,
        title: "The Return".into(),
        names: vec![],
        makers: vec![Maker {
            person_id: None,
            name: "C. Novelist".into(),
            drew: false,
        }],
        genres: vec![],
        audience: None,
        year: Some(1954),
        ended: None,
        volumes: None,
        language: None,
        known: None,
        // Somebody else has this one already.
        anilist: Some(30_021),
        article: None,
        synopsis: Some("x".repeat(80)),
        adult: false,
    };

    // add, by_article, is_work, set_known, set_length, works, work
    let ids = repo.add(&[manga.clone(), novel.clone()]).await.unwrap();
    let (lights, back) = (ids[0], ids[1]);
    assert_eq!(
        repo.by_article().await.unwrap(),
        [("Harbour Lights (manga)".to_owned(), lights)].into()
    );
    assert!(repo.is_work(lights).await.unwrap() && !repo.is_work(9_999).await.unwrap());
    repo.set_known(&[(lights, 41)]).await.unwrap();
    repo.set_length(lights, Some(120), Some("ended"))
        .await
        .unwrap();
    let work = repo.work(lights).await.unwrap().unwrap();
    assert_eq!(work.form, Form::Manga);
    assert_eq!(work.makers, [writer.clone(), artist]);
    assert_eq!(work.genres, ["Drama", "Mystery"]);
    assert_eq!((work.known, work.anilist), (Some(41), Some(30_021)));
    assert_eq!(
        (work.chapters, work.status.as_deref()),
        (Some(120), Some("ended"))
    );
    assert_eq!((work.ended, work.volumes), (Some(2004), Some(18)));
    assert_eq!(work.audience.as_deref(), Some("seinen"));
    let other = repo.works(&[back, 9_999]).await.unwrap();
    assert_eq!((other.len(), other[0].anilist), (1, None));
    // One only a file names is the same person the next time a file names them.
    let again = repo.add(std::slice::from_ref(&novel)).await.unwrap()[0];
    assert_eq!(
        repo.work(again).await.unwrap().unwrap().makers,
        other[0].makers
    );
    assert!(other[0].makers[0].person_id.unwrap() < MAKERS_FROM);

    // names, counts, unread_articles, without_meaning, forget_meaning
    let names = repo.names().await.unwrap();
    let found = names.iter().find(|n| n.id == lights).unwrap();
    assert_eq!((found.names.len(), found.makers.len()), (4, 2));
    assert_eq!(found.audience.as_deref(), Some("seinen"));
    assert_eq!(repo.counts().await.unwrap(), (3, 2, 0));
    assert_eq!(
        repo.unread_articles(9).await.unwrap(),
        [(lights, "Harbour Lights (manga)".to_owned())]
    );
    assert_eq!(repo.without_meaning(9).await.unwrap(), [back, again]);
    let film = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Harbour Lights", 2003))
        .await
        .unwrap();
    let meaning = MeaningRepository::new(&db);
    meaning.embedded(&[back, film]).await.unwrap();
    assert_eq!(repo.without_meaning(9).await.unwrap(), [again]);
    assert_eq!(repo.forget_meaning().await.unwrap(), 1);
    assert_eq!(meaning.counts().await.unwrap().embedded, 1, "the film's");

    // describe: read, and read again after a while if there was no story in it.
    repo.describe(&[(lights, None)]).await.unwrap();
    assert!(repo.unread_articles(9).await.unwrap().is_empty());
    sqlx::query("UPDATE wikipedia_article SET fetched_at = datetime('now', '-91 days')")
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(repo.unread_articles(9).await.unwrap().len(), 1);
    let story = "A keeper of the last lamp. ".repeat(4);
    repo.describe(&[(lights, Some(story.clone()))])
        .await
        .unwrap();
    assert_eq!(
        repo.without_meaning(9).await.unwrap(),
        [lights, back, again]
    );

    // of_screen: the neighbours of a manga are manga, and no film rail holds one.
    use sinephile_persistence::repositories::{NeighbourRepository, NeighbourSource};
    let beside = NeighbourRepository::new(&db);
    let other = MediaRepository::new(&db)
        .insert(&NewMediaItem::film("Night Ferry", 2005))
        .await
        .unwrap();
    for (of, to) in [(lights, back), (film, other)] {
        let row = [(to, 0.5)];
        let kept = beside.replace_for(of, NeighbourSource::AniList, &row);
        kept.await.unwrap();
    }
    assert_eq!(beside.of_many(&[lights, film]).await.unwrap().len(), 2);
    let seen = beside.of_screen(&[lights, film]).await.unwrap();
    assert_eq!(seen, [(film, other, 0.5)]);

    // tell_again: what is told now is in the place of what was, and the story stays.
    let longer = NewWork {
        genres: vec!["Drama".into()],
        ended: None,
        volumes: Some(19),
        makers: vec![writer.clone()],
        audience: None,
        ..manga.clone()
    };
    repo.tell_again(&[(lights, longer)]).await.unwrap();
    let now = repo.work(lights).await.unwrap().unwrap();
    assert_eq!((now.ended, now.volumes), (None, Some(19)));
    assert_eq!((now.genres.len(), now.makers.len()), (1, 1));
    assert_eq!((now.form, now.audience), (Form::Manga, None));
    assert_eq!((now.synopsis, now.anilist), (Some(story), Some(30_021)));
    let adult = NewWork {
        adult: true,
        ..manga.clone()
    };
    repo.tell_again(&[(lights, adult)]).await.unwrap();
    assert_eq!(repo.names().await.unwrap().len(), 2, "not listed");
    assert!(!repo.without_meaning(9).await.unwrap().contains(&lights));
    repo.tell_again(&[(lights, manga)]).await.unwrap();

    // keep_on_screen, on_screen
    MediaRepository::new(&db)
        .add_external_id(film, IdSource::Imdb, "tt0000001", 1.0)
        .await
        .unwrap();
    let pairs = [
        (lights, "tt0000001".to_owned()),
        (lights, "tt0000001".to_owned()),
        (lights, "tt0000002".to_owned()),
    ];
    assert_eq!(repo.keep_on_screen(&pairs).await.unwrap(), 1);
    assert_eq!(
        repo.on_screen().await.unwrap(),
        [Pair {
            work: lights,
            title: film
        }]
    );
    // The most seen of what was made of it first, whatever its number is.
    let mut remade = NewMediaItem::film("Made Again", 2020);
    remade.rating_votes = Some(9_000);
    let media = MediaRepository::new(&db);
    let remade = media.insert(&remade).await.unwrap();
    media
        .add_external_id(remade, IdSource::Imdb, "tt0000002", 1.0)
        .await
        .unwrap();
    assert_eq!(repo.keep_on_screen(&pairs).await.unwrap(), 2);
    let made = repo.on_screen().await.unwrap();
    assert_eq!(
        made.iter().map(|p| p.title).collect::<Vec<_>>(),
        [remade, film]
    );

    // part, parts, work_of
    let n = |volume, chapter| Numbers { volume, chapter };
    let tenth = repo
        .part(lights, n(None, Some(10.5)), "Chapter 10.5")
        .await
        .unwrap();
    let first = repo
        .part(lights, n(Some(1.0), None), "Volume 1")
        .await
        .unwrap();
    let extra = repo
        .part(lights, Numbers::default(), "Annual")
        .await
        .unwrap();
    assert_eq!(
        repo.part(lights, n(None, Some(10.5)), "10.5")
            .await
            .unwrap(),
        tenth
    );
    assert_ne!(
        repo.part(lights, Numbers::default(), "Another extra")
            .await
            .unwrap(),
        extra
    );
    let library = LibraryRepository::new(&db);
    let folder = library.add_folder("C:\\Books").await.unwrap();
    let file = library
        .upsert_file(&NewLocalFile {
            folder_id: folder,
            path: "C:\\Books\\Harbour Lights v01.cbz",
            size_bytes: 9,
            modified_at: None,
        })
        .await
        .unwrap()
        .id();
    let matched = |id| sinephile_persistence::repositories::FileMatch {
        media_item_id: id,
        confidence: 1.0,
        method: sinephile_persistence::repositories::MatchMethod::Filename,
        covers: 1,
        confirmed: false,
    };
    library.set_match(file, &matched(first)).await.unwrap();
    let profiles = ProfileRepository::new(&db);
    let place = |part, at| PlaybackPosition {
        media_item_id: part,
        position_seconds: at,
        duration_seconds: Some(200),
        audio_language: None,
        subtitle_language: None,
    };
    profiles.save_position(me, &place(first, 12)).await.unwrap();
    let parts = repo.parts(me, lights).await.unwrap();
    let list: Vec<_> = parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        list,
        ["Volume 1", "Chapter 10.5", "Annual", "Another extra"]
    );
    assert_eq!(parts[0].file.as_ref().map(|f| f.id), Some(file));
    assert_eq!(
        parts[0].place.as_ref().map(|p| (p.at, p.of)),
        Some((12, 200))
    );
    assert_eq!(parts[1].numbers, n(None, Some(10.5)));
    assert_eq!(repo.work_of(tenth).await.unwrap(), Some(lights));
    assert_eq!(repo.work_of(film).await.unwrap(), None);

    // last_read, shelf: a film's place is not a book's.
    profiles.save_position(me, &place(film, 60)).await.unwrap();
    let last = repo.last_read(me, 9).await.unwrap();
    assert_eq!(last.len(), 1);
    assert_eq!(
        (last[0].work, last[0].part, last[0].finished),
        (lights, first, false)
    );
    let shelf = repo.shelf().await.unwrap();
    assert_eq!((shelf.len(), shelf[0].work, shelf[0].files), (1, lights, 1));

    // read_elsewhere, read_through: read at the time a service gives, once, and gone on from its last; a place kept here
    // since then stands.
    let long_ago = "2020-05-01 10:00:00";
    let read = |parts: Vec<i64>, last| {
        let repo = &repo;
        async move { repo.read_elsewhere(me, &parts, last, long_ago).await }
    };
    assert_eq!(read(vec![first, tenth], Some(tenth)).await.unwrap(), 2);
    assert_eq!(read(vec![first, tenth], Some(tenth)).await.unwrap(), 0);
    let through = repo.read_through(me).await.unwrap();
    let expected = |part| (lights, part, long_ago.to_owned());
    assert_eq!(through, [expected(tenth), expected(first)]);
    let parts = repo.parts(me, lights).await.unwrap();
    let place_of = |i: usize| parts[i].place.as_ref().map(|p| (p.at, p.of));
    assert_eq!((place_of(0), place_of(1)), (Some((12, 200)), Some((1, 1))));
    assert_eq!(repo.last_read(me, 9).await.unwrap()[0].part, first);
    profiles
        .set_watched(
            me,
            sinephile_persistence::repositories::WatchScope::Series(lights),
            false,
        )
        .await
        .unwrap();
    assert!(repo.read_through(me).await.unwrap().is_empty());

    // files: each with its work and its part
    let files = repo.files().await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(
        (files[0].0, files[0].1, files[0].2.id),
        (lights, first, file)
    );

    // untold: a file's own work, until somebody places it.
    assert!(repo.untold().await.unwrap().is_empty());
    let alone = repo
        .part(again, Numbers::default(), "The Return")
        .await
        .unwrap();
    library.set_match(file, &matched(alone)).await.unwrap();
    assert_eq!(repo.untold().await.unwrap(), [again]);
    let by_hand = sinephile_persistence::repositories::FileMatch {
        confirmed: true,
        ..matched(alone)
    };
    library.set_match(file, &by_hand).await.unwrap();
    assert!(repo.untold().await.unwrap().is_empty());
    library.clear_match(file).await.unwrap();
    library.set_match(file, &matched(first)).await.unwrap();

    // tidy: parts nobody has or read go, and works of files that have none left. `lights` is the catalogue's.
    assert_eq!(repo.tidy().await.unwrap(), 4 + 2);
    assert_eq!(repo.parts(me, lights).await.unwrap().len(), 1);
    assert!(repo.work(again).await.unwrap().is_none());
    repo.add(std::slice::from_ref(&novel)).await.unwrap();

    // by_last_read: one folder's files, each with its part.
    let of_folder = repo.by_last_read(folder).await.unwrap();
    assert!(of_folder
        .iter()
        .any(|(part, f)| (*part, f.id) == (first, file)));
    assert!(repo.by_last_read(0).await.unwrap().is_empty());

    // What the app fetched is there to be read, and is not among the person's own; a part that has both opens theirs.
    let second = repo
        .part(lights, n(Some(2.0), None), "Volume 2")
        .await
        .unwrap();
    let mut lent = Vec::new();
    for (part, path) in [(first, "C:\\A\\1.cbz"), (second, "C:\\A\\2.cbz")] {
        let found = NewLocalFile {
            folder_id: sinephile_persistence::repositories::FETCHED,
            path,
            size_bytes: 7,
            modified_at: None,
        };
        let id = library.upsert_file(&found).await.unwrap().id();
        library.set_match(id, &matched(part)).await.unwrap();
        lent.push(id);
    }
    let parts = repo.parts(me, lights).await.unwrap();
    let opens = |i: usize| parts[i].file.as_ref().map(|f| (f.id, f.fetched));
    assert_eq!(
        (opens(0), opens(1)),
        (Some((file, false)), Some((lent[1], true)))
    );
    assert_eq!(repo.files().await.unwrap().len(), 1);
    assert_eq!(repo.shelf().await.unwrap()[0].files, 1);
    let fetched = repo.by_last_read(0).await.unwrap();
    assert!(fetched.len() == 2 && fetched.iter().all(|(_, f)| f.fetched));
    for id in lent {
        library.delete_file(id).await.unwrap();
    }
    assert_eq!(repo.tidy().await.unwrap(), 1 + 1);
    let again = repo.add(std::slice::from_ref(&novel)).await.unwrap()[0];

    // by_hand_in: only what somebody placed, and only directly in the folder.
    let path = library.file(file).await.unwrap().unwrap().path;
    let folder = path.rsplit_once('\\').unwrap().0;
    let by_hand = sinephile_persistence::repositories::FileMatch {
        confirmed: true,
        ..matched(first)
    };
    library.set_match(file, &by_hand).await.unwrap();
    assert_eq!(
        repo.by_hand_in(folder).await.unwrap(),
        [(path.clone(), lights)]
    );
    assert!(repo.by_hand_in("D:").await.unwrap().is_empty());
    library.clear_match(file).await.unwrap();
    library.set_match(file, &matched(first)).await.unwrap();

    // become_work: what a file told of becomes the work the catalogue knows, with its places and what was said of it.
    let theirs = repo
        .part(again, n(Some(1.0), None), "Volume 1")
        .await
        .unwrap();
    let second = repo
        .part(again, n(Some(2.0), None), "Volume 2")
        .await
        .unwrap();
    library.set_match(file, &matched(theirs)).await.unwrap();
    profiles.save_position(me, &place(second, 5)).await.unwrap();
    profiles.rate(me, again, Some(9)).await.unwrap();
    repo.become_work(again, lights).await.unwrap();
    assert!(repo.work(again).await.unwrap().is_none());
    let parts = repo.parts(me, lights).await.unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].id, first);
    assert_eq!(parts[0].file.as_ref().map(|f| f.id), Some(file));
    assert_eq!((parts[1].id, parts[1].place.is_some()), (second, true));
    assert!(profiles.rating(me, lights).await.unwrap().is_some());
}

/// Phase 26: what is read has shelves of its own, and is on none of the ones of what is watched.
#[tokio::test]
async fn nothing_to_read_is_among_what_is_watched() {
    use sinephile_persistence::repositories::{
        CatalogueRepository, FileMatch, LibraryRepository, ListRef, ListRepository, MatchMethod,
        NewLocalFile, NewWork, Numbers, Viewing, WorkRepository,
    };
    use sinephile_persistence::Form;

    let db = Db::in_memory().await.expect("open");
    let profiles = ProfileRepository::new(&db);
    let me = profiles.create("Reader", true).await.unwrap();
    let works = WorkRepository::new(&db);
    let media = MediaRepository::new(&db);
    let search = SearchRepository::new(&db);
    let library = LibraryRepository::new(&db);
    let of = |form, title: &str| NewWork {
        form,
        title: title.into(),
        names: vec![],
        makers: vec![],
        genres: vec![],
        audience: None,
        year: Some(1998),
        ended: None,
        volumes: None,
        language: None,
        known: Some(40),
        anilist: None,
        article: Some(title.into()),
        synopsis: None,
        adult: false,
    };
    let lights = works
        .add(&[of(Form::Manga, "Harbour Lights")])
        .await
        .unwrap()[0];
    assert_eq!(
        CatalogueRepository::new(&db)
            .searchable_titles()
            .await
            .unwrap(),
        0
    );
    let film = media
        .insert(&NewMediaItem::film("Harbour Lights", 2003))
        .await
        .unwrap();
    media
        .add_title(film, "Harbour Lights", TitleVariant::Primary, None)
        .await
        .unwrap();
    // As the catalogue's normalising step leaves it.
    sqlx::query("UPDATE titles SET normalised = 'harbour lights'")
        .execute(db.pool())
        .await
        .unwrap();
    let volume = Numbers {
        volume: Some(1.0),
        chapter: None,
    };
    let part = works.part(lights, volume, "Volume 1").await.unwrap();
    let folder = library.add_folder("C:/Books").await.unwrap();
    for (path, id) in [("C:/Books/a.cbz", part), ("C:/Books/a.mkv", film)] {
        let file = library
            .upsert_file(&NewLocalFile {
                folder_id: folder,
                path,
                size_bytes: 9,
                modified_at: None,
            })
            .await
            .unwrap()
            .id();
        let matched = FileMatch {
            media_item_id: id,
            confidence: 1.0,
            method: MatchMethod::Filename,
            covers: 1,
            confirmed: false,
        };
        library.set_match(file, &matched).await.unwrap();
        profiles
            .save_position(
                me,
                &PlaybackPosition {
                    media_item_id: id,
                    position_seconds: 10,
                    duration_seconds: Some(200),
                    audio_language: None,
                    subtitle_language: None,
                },
            )
            .await
            .unwrap();
    }

    let films = |hits: Vec<sinephile_persistence::repositories::Hit>| {
        hits.iter().map(|h| h.media_item_id).collect::<Vec<_>>()
    };
    assert_eq!(
        films(search.exact_title("harbour lights", 9).await.unwrap()),
        [film]
    );
    assert_eq!(
        films(
            search
                .by_filters(Some((1990, 2010)), None, None, None, 9)
                .await
                .unwrap()
        ),
        [film]
    );
    let named = media.by_exact_title("Harbour Lights").await.unwrap();
    assert_eq!((named.len(), named[0].id), (1, film));
    assert_eq!(library.recently_added(9).await.unwrap(), [film]);
    assert_eq!(library.library_titles(false).await.unwrap(), [film]);
    assert!(library.library_titles(true).await.unwrap().is_empty());
    assert_eq!(library.file_shapes().await.unwrap().len(), 1);
    assert_eq!(library.accepted_files().await.unwrap().len(), 1);
    assert_eq!(library.review_count(0.9).await.unwrap(), 0);
    let recent = profiles.recent_positions(me, 9).await.unwrap();
    assert_eq!((recent.len(), recent[0].media_item_id), (1, film));
    let going = profiles.continue_watching(me, 9).await.unwrap();
    for id in [part, film] {
        profiles.record_viewing(me, id, 60, true, 10).await.unwrap();
    }
    for id in [lights, film] {
        profiles.add_to_watchlist(me, id, None).await.unwrap();
    }
    let of = |log: Vec<Viewing>| log.iter().map(|v| v.media_item_id).collect::<Vec<_>>();
    assert_eq!(of(profiles.viewings(me).await.unwrap()), [film]);
    assert_eq!(of(profiles.readings(me).await.unwrap()), [part]);
    assert_eq!(profiles.watchlist(me).await.unwrap(), [film]);
    assert_eq!(profiles.to_read(me).await.unwrap(), [lights]);
    let saved = ListRepository::new(&db)
        .entries(me, ListRef::Watchlist)
        .await
        .unwrap();
    assert_eq!((saved.len(), saved[0].media_item_id), (1, film));
    assert_eq!((going.len(), going[0].media_item_id), (1, film));
    for id in [lights, film] {
        profiles.rate(me, id, Some(9)).await.unwrap();
    }
    assert_eq!(profiles.rated_count(me).await.unwrap(), 1);
}

#[tokio::test]
async fn anime_repository_surface() {
    // ADR-0072 (migration 0053): what is anime, by its numbers. What each does in full: crates/catalogue/tests/anime.rs.
    use sinephile_persistence::repositories::{AnimeEntry, AnimeRepository, ListedAnime};
    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let show = media
        .insert(&NewMediaItem::film("Harbour", 2013))
        .await
        .unwrap();
    let other = media
        .insert(&NewMediaItem::film("Low Tide", 1998))
        .await
        .unwrap();
    for (item, imdb) in [(show, "tt9000001"), (other, "tt9000002")] {
        sqlx::query(
            "INSERT INTO external_ids (media_item_id, source, external_id) VALUES (?, 'imdb', ?)",
        )
        .bind(item)
        .bind(imdb)
        .execute(db.pool())
        .await
        .unwrap();
    }
    sqlx::query("INSERT INTO genres (name) VALUES ('Animation')")
        .execute(db.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO media_genres (media_item_id, genre_id) SELECT ?, id FROM genres")
        .bind(other)
        .execute(db.pool())
        .await
        .unwrap();

    let repo = AnimeRepository::new(&db);
    let listed = ListedAnime {
        imdb_id: "tt9000001".into(),
        language: Some("ja".into()),
        names: vec![(TitleVariant::Native, "港".into())],
        seasons: vec![
            AnimeEntry {
                anilist: 7,
                mal: Some(8),
                part: Some(1),
            },
            AnimeEntry {
                anilist: 9,
                mal: None,
                part: None,
            },
        ],
        ..ListedAnime::default()
    };
    let did = repo
        .mark(std::slice::from_ref(&listed), true)
        .await
        .unwrap();
    assert_eq!((did.held, did.numbered, did.gained, did.lost), (1, 1, 1, 0));
    assert_eq!(
        repo.numbers(&[show, other]).await.unwrap(),
        [(show, 7), (show, 9)]
    );
    assert_eq!(
        repo.shapes().await.unwrap(),
        [("tt9000001".to_string(), show, "anime_film".to_string())]
    );
    repo.reshape(&[(show, "anime_series")]).await.unwrap();
    assert_eq!(repo.shapes().await.unwrap()[0].2, "anime_series");

    let unmet = repo.unmet(other).await.unwrap().unwrap();
    assert_eq!(
        (unmet.title.as_str(), unmet.year, unmet.kind.as_str()),
        ("Low Tide", Some(1998), "film")
    );
    assert!(repo.unmet(show).await.unwrap().is_none(), "known already");
    // A season of another show is not this title's number.
    let said = |anilist| ListedAnime {
        anilist: Some(anilist),
        ..ListedAnime::default()
    };
    assert!(!repo.meet(other, &said(9)).await.unwrap());
    assert!(repo.meet(other, &said(12)).await.unwrap());
    assert_eq!(repo.numbers(&[other]).await.unwrap(), [(other, 12)]);
}
