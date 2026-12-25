//! A Letterboxd export end to end: read from its `.zip`, matched to a catalogue, recorded
//! for one profile, and imported a second time without adding anything (Phase 14).

use std::io::Write;

use sinephile_imports::{import, read, Format};
use sinephile_persistence::model::{IdSource, NewMediaItem};
use sinephile_persistence::repositories::{MediaRepository, NewProfile, ProfileRepository};
use sinephile_persistence::Db;

fn zip(dir: &std::path::Path, files: &[(&str, &str)]) -> std::path::PathBuf {
    let path = dir.join("letterboxd-someone-2026-11-07.zip");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for (name, text) in files {
        z.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap();
    path
}

const WATCHED: &str = "Date,Name,Year,Letterboxd URI\n\
2024-01-02,Heat,1995,\n\
2024-01-03,\"Crouching Tiger, Hidden Dragon\",2000,\n\
2024-01-04,Thief,1980,\n\
2024-01-05,Solaris,1972,\n\
2024-01-06,A Film Nobody Has Heard Of,2011,\n";

const DIARY: &str = "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date\n\
2024-01-02,Heat,1995,,4.5,,,2019-06-01\n\
2024-01-10,Heat,1995,,5,Yes,,2024-01-09\n";

const RATINGS: &str = "Date,Name,Year,Letterboxd URI,Rating\n\
2024-01-02,Heat,1995,,5\n\
2024-01-03,\"Crouching Tiger, Hidden Dragon\",2000,,3.5\n";

const WATCHLIST: &str = "Date,Name,Year,Letterboxd URI\n2024-02-01,Manhunter,1986,\n";

/// Something deleted from the account: not the person's history.
const DELETED: &str = "Date,Name,Year,Letterboxd URI\n2020-01-01,Collateral,2004,\n";

async fn catalogue(db: &Db) -> Vec<i64> {
    let media = MediaRepository::new(db);
    let mut ids = Vec::new();
    for (title, year, tt) in [
        ("Heat", 1995, "tt0113277"),
        ("Crouching Tiger, Hidden Dragon", 2000, "tt0190332"),
        ("Thief", 1981, "tt0083190"),
        ("Manhunter", 1986, "tt0091474"),
        ("Collateral", 2004, "tt0369339"),
        ("Solaris", 1972, "tt0069293"),
        ("Solaris", 1972, "tt0000001"),
    ] {
        let id = media
            .insert(&NewMediaItem {
                runtime_minutes: Some(120),
                ..NewMediaItem::film(title, year)
            })
            .await
            .unwrap();
        media
            .add_external_id(id, IdSource::Imdb, tt, 1.0)
            .await
            .unwrap();
        ids.push(id);
    }
    ids
}

#[tokio::test]
async fn a_letterboxd_export_is_recorded_and_a_second_import_adds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = zip(
        dir.path(),
        &[
            ("watched.csv", WATCHED),
            ("diary.csv", DIARY),
            ("ratings.csv", RATINGS),
            ("watchlist.csv", WATCHLIST),
            ("deleted/watched.csv", DELETED),
        ],
    );
    let (format, entries) = read(&path).unwrap();
    assert_eq!(format, Format::Letterboxd);
    assert_eq!(
        entries.len(),
        6,
        "five watched (one twice), one on the watchlist, nothing deleted"
    );

    let db = Db::in_memory().await.unwrap();
    let ids = catalogue(&db).await;
    let (heat, tiger, thief, manhunter, collateral) = (ids[0], ids[1], ids[2], ids[3], ids[4]);
    let profiles = ProfileRepository::new(&db);
    let me = profiles
        .create_with(&NewProfile {
            name: "Me",
            ..Default::default()
        })
        .await
        .unwrap();

    let s = import(&db, me, &entries, "2026-11-07 12:00:00")
        .await
        .unwrap();
    assert_eq!(s.entries, 6);
    assert_eq!(s.matched, 4, "{:?}", s.unmatched);
    // Heat's two diary watches (2019, and the rewatch) rather than watched.csv's one;
    // Crouching Tiger and Thief one each.
    assert_eq!(s.watches, 4);
    assert_eq!((s.ratings, s.watchlist), (2, 1));

    // Thief is 1980 on Letterboxd and 1981 here: one year either side, and only one.
    assert!(profiles.finished(me, thief).await.unwrap());
    // ratings.csv's rating beats the diary's; half stars are kept exactly (ADR-0056).
    assert_eq!(profiles.rating(me, heat).await.unwrap(), Some(10));
    assert_eq!(
        profiles.rating(me, tiger).await.unwrap(),
        Some(7),
        "3.5 stays 3.5"
    );
    assert_eq!(profiles.watchlist(me).await.unwrap(), vec![manhunter]);
    assert!(
        !profiles.finished(me, collateral).await.unwrap(),
        "deleted/ is not history"
    );
    let dates: Vec<String> = sqlx::query_scalar(
        "SELECT started_at FROM watch_events WHERE profile_id = ? AND media_item_id = ? ORDER BY started_at",
    )
    .bind(me)
    .bind(heat)
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(dates, ["2019-06-01 00:00:00", "2024-01-09 00:00:00"]);

    // Said in words, never guessed.
    let why: Vec<(&str, &str)> = s
        .unmatched
        .iter()
        .map(|u| (u.title.as_str(), u.why.as_str()))
        .collect();
    assert!(why.contains(&("Solaris", "more than one title by that name from 1972")));
    assert!(why.contains(&(
        "A Film Nobody Has Heard Of",
        "no title by that name in the catalogue"
    )));

    // Again: nothing new.
    let again = import(&db, me, &entries, "2026-11-08 12:00:00")
        .await
        .unwrap();
    assert_eq!(again.watches, 0, "the same watches are not recorded twice");
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM watch_events WHERE profile_id = ?")
        .bind(me)
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(count, 4);
}

#[tokio::test]
async fn one_of_two_same_named_titles_is_taken_only_when_it_is_plainly_the_one() {
    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let famous = media
        .insert(&NewMediaItem {
            rating_votes: Some(100_000),
            ..NewMediaItem::film("Solaris", 1972)
        })
        .await
        .unwrap();
    media
        .insert(&NewMediaItem {
            rating_votes: Some(40),
            ..NewMediaItem::film("Solaris", 1972)
        })
        .await
        .unwrap();
    let me = ProfileRepository::new(&db).ensure_default().await.unwrap();
    let entry = sinephile_imports::Entry {
        title: "Solaris".into(),
        year: Some(1972),
        watches: vec![None],
        ..Default::default()
    };
    let s = import(&db, me, std::slice::from_ref(&entry), "2026-11-07 12:00:00")
        .await
        .unwrap();
    assert_eq!(s.matched, 1);
    assert!(ProfileRepository::new(&db)
        .finished(me, famous)
        .await
        .unwrap());

    // Close in votes: asked about, not guessed.
    media
        .insert(&NewMediaItem {
            rating_votes: Some(30_000),
            ..NewMediaItem::film("Stalker", 1979)
        })
        .await
        .unwrap();
    media
        .insert(&NewMediaItem {
            rating_votes: Some(9_000),
            ..NewMediaItem::film("Stalker", 1979)
        })
        .await
        .unwrap();
    let s = import(
        &db,
        me,
        &[sinephile_imports::Entry {
            title: "Stalker".into(),
            year: Some(1979),
            ..Default::default()
        }],
        "2026-11-07 12:00:00",
    )
    .await
    .unwrap();
    assert_eq!(s.matched, 0);
    assert_eq!(
        s.unmatched[0].why,
        "more than one title by that name from 1979"
    );
}

#[tokio::test]
async fn a_letterboxd_export_imported_and_exported_again_is_the_same_files() {
    // Phase 20 E2 (docs/specs/sync.md, section 5): export -> import into a fresh profile -> export.
    use sinephile_imports::letterboxd::{export, write_zip};
    use sinephile_persistence::model::MediaKind;
    use sinephile_persistence::repositories::{ListRef, ListRepository};

    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let sunrise = media
        .insert(&NewMediaItem::film("Sunrise", 1927))
        .await
        .unwrap();
    let tabu = media
        .insert(&NewMediaItem::film("Tabu", 1931))
        .await
        .unwrap();
    let lock = media
        .insert(&NewMediaItem::film(
            "Lock, Stock and \"Two\" Smoking Barrels",
            1998,
        ))
        .await
        .unwrap();
    let ordet = media
        .insert(&NewMediaItem::film("Ordet", 1955))
        .await
        .unwrap();
    let close = media
        .insert(&NewMediaItem::film("Close-Up", 1990))
        .await
        .unwrap();
    let show = media
        .insert(&NewMediaItem {
            kind: Some(MediaKind::Series),
            ..NewMediaItem::film("Twin Peaks", 1990)
        })
        .await
        .unwrap();
    let profiles = ProfileRepository::new(&db);
    let lists = ListRepository::new(&db);
    let a = profiles
        .create_with(&NewProfile {
            name: "A",
            ..Default::default()
        })
        .await
        .unwrap();
    // Watches: a rewatch, two in one day, and a show (Letterboxd keeps films only).
    for (id, at) in [
        (sunrise, "2024-03-01 21:00:00"),
        (sunrise, "2025-06-02 20:00:00"),
        (tabu, "2024-05-05 19:00:00"),
        (tabu, "2024-05-05 23:00:00"),
        (lock, "2023-01-10 22:00:00"),
        (show, "2024-01-01 20:00:00"),
    ] {
        profiles
            .record_watch_at(a, id, 5_000, true, at)
            .await
            .unwrap();
    }
    // Given up part-way: not a watch, so Letterboxd never hears of it.
    profiles
        .record_viewing(a, ordet, 600, false, 600)
        .await
        .unwrap();
    // Ratings on their days, one for a film never watched here.
    profiles
        .rate_at(
            a,
            sunrise,
            9,
            "2024-03-02T10:00:00Z",
            "2024-03-02T10:00:00Z",
        )
        .await
        .unwrap();
    profiles
        .rate_at(a, lock, 6, "2023-01-11T09:00:00Z", "2023-01-11T09:00:00Z")
        .await
        .unwrap();
    profiles
        .rate_at(a, ordet, 10, "2024-08-08T08:00:00Z", "2024-08-08T08:00:00Z")
        .await
        .unwrap();
    // The Watchlist with its days; tags; a named list in its own order with notes.
    profiles
        .add_to_watchlist_at(a, ordet, "2024-07-01 12:00:00")
        .await
        .unwrap();
    profiles
        .add_to_watchlist_at(a, close, "2024-09-09 12:00:00")
        .await
        .unwrap();
    lists
        .set_tags(a, sunrise, &["silent".into(), "Murnau".into()])
        .await
        .unwrap();
    let silent = lists
        .create_list(a, "Silent, and great", Some("before sound, \"mostly\""))
        .await
        .unwrap();
    for id in [tabu, sunrise, close] {
        lists.add_to_list(a, silent, id).await.unwrap();
    }
    lists
        .move_entry(a, ListRef::Named(silent), close, 0)
        .await
        .unwrap();
    lists
        .set_entry(
            a,
            ListRef::Named(silent),
            sunrise,
            2,
            Some("the lake, at night"),
        )
        .await
        .unwrap();

    let first = export(&db, a).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("letterboxd.zip");
    write_zip(&zip, &first).unwrap();
    let (format, entries) = read(&zip).unwrap();
    assert_eq!(format, Format::Letterboxd);
    let b = profiles
        .create_with(&NewProfile {
            name: "B",
            ..Default::default()
        })
        .await
        .unwrap();
    let summary = import(&db, b, &entries, "2026-12-25 12:00:00")
        .await
        .unwrap();
    assert!(summary.unmatched.is_empty(), "{:?}", summary.unmatched);
    let second = export(&db, b).await.unwrap();
    for ((name, text), (name2, text2)) in first.iter().zip(&second) {
        assert_eq!(name, name2);
        assert_eq!(text, text2, "{name} differs after the round trip");
    }
    assert_eq!(first.len(), second.len());

    // And the files say what the spec says they hold.
    let file = |n: &str| {
        first
            .iter()
            .find(|(name, _)| name == n)
            .map(|(_, t)| t.clone())
            .unwrap()
    };
    assert_eq!(
        file("diary.csv"),
        "Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date\n\
         2023-01-10,\"Lock, Stock and \"\"Two\"\" Smoking Barrels\",1998,,,,,2023-01-10\n\
         2024-03-01,Sunrise,1927,,,,\"Murnau, silent\",2024-03-01\n\
         2024-05-05,Tabu,1931,,,,,2024-05-05\n\
         2025-06-02,Sunrise,1927,,,Yes,\"Murnau, silent\",2025-06-02\n"
    );
    assert!(file("ratings.csv").contains("2024-08-08,Ordet,1955,,5\n"));
    assert!(file("ratings.csv")
        .contains("2023-01-11,\"Lock, Stock and \"\"Two\"\" Smoking Barrels\",1998,,3\n"));
    assert!(
        !file("watched.csv").contains("Ordet"),
        "a rating alone is not a watch"
    );
    assert!(!file("watched.csv").contains("Twin Peaks"), "films only");
    assert_eq!(
        file("watchlist.csv"),
        "Date,Name,Year,Letterboxd URI\n2024-07-01,Ordet,1955,\n2024-09-09,Close-Up,1990,\n"
    );
    assert_eq!(
        file("lists/silent-and-great.csv"),
        "Letterboxd list export v7\nDate,Name,Tags,URL,Description\n,\"Silent, and great\",,,\"before sound, \"\"mostly\"\"\"\n\n\
         Position,Name,Year,URL,Description\n1,Close-Up,1990,,\n2,Tabu,1931,,\n3,Sunrise,1927,,\"the lake, at night\"\n"
    );
}

#[tokio::test]
async fn a_myanimelist_export_maps_each_status_and_reads_back() {
    // Phase 20 (docs/specs/sync.md, section 5): MyAnimeList's XML out, which MAL and AniList import.
    use sinephile_imports::mal;
    use sinephile_persistence::model::MediaKind;
    use sinephile_persistence::repositories::EpisodeRepository;

    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let anime = |t: &str, kind: MediaKind| NewMediaItem {
        kind: Some(kind),
        ..NewMediaItem::film(t, 2009)
    };
    let fma = media
        .insert(&anime(
            "Fullmetal Alchemist: Brotherhood",
            MediaKind::AnimeSeries,
        ))
        .await
        .unwrap();
    let bebop = media
        .insert(&anime("Cowboy Bebop", MediaKind::AnimeSeries))
        .await
        .unwrap();
    let akira = media
        .insert(&anime("Akira & <friends>", MediaKind::AnimeFilm))
        .await
        .unwrap();
    let mononoke = media
        .insert(&anime("Princess Mononoke", MediaKind::AnimeFilm))
        .await
        .unwrap();
    let no_id = media
        .insert(&anime("Unlisted", MediaKind::AnimeFilm))
        .await
        .unwrap();
    let heat = media
        .insert(&NewMediaItem::film("Heat", 1995))
        .await
        .unwrap();
    for (id, mal_id) in [
        (fma, "5114"),
        (bebop, "1"),
        (akira, "47"),
        (mononoke, "164"),
    ] {
        media
            .add_external_id(id, IdSource::Mal, mal_id, 1.0)
            .await
            .unwrap();
    }
    let episodes = EpisodeRepository::new(&db);
    let mut eps = Vec::new();
    for (series, n) in [(fma, 2), (bebop, 3)] {
        episodes.create_series(series, true).await.unwrap();
        for e in 1..=n {
            let ep = media
                .insert(&NewMediaItem {
                    kind: Some(MediaKind::Episode),
                    ..NewMediaItem::film(format!("Episode {e}"), 2009)
                })
                .await
                .unwrap();
            episodes
                .create_episode(ep, series, None, Some(1), Some(e), None)
                .await
                .unwrap();
            eps.push((series, ep));
        }
    }
    let profiles = ProfileRepository::new(&db);
    let me = profiles
        .create_with(&NewProfile {
            name: "A",
            ..Default::default()
        })
        .await
        .unwrap();
    // Every episode of FMA; one of Bebop's three; Akira watched; Mononoke saved; Unlisted watched; Heat not anime.
    for (series, ep) in &eps {
        if *series == fma || *ep == eps.iter().find(|(s, _)| *s == bebop).unwrap().1 {
            profiles
                .record_watch_at(me, *ep, 1_400, true, "2024-01-01 20:00:00")
                .await
                .unwrap();
        }
    }
    for id in [akira, no_id, heat] {
        profiles
            .record_watch_at(me, id, 7_000, true, "2024-02-02 20:00:00")
            .await
            .unwrap();
    }
    profiles
        .rate_at(me, fma, 10, "2024-01-02T00:00:00Z", "2024-01-02T00:00:00Z")
        .await
        .unwrap();
    profiles
        .rate_at(me, akira, 7, "2024-02-03T00:00:00Z", "2024-02-03T00:00:00Z")
        .await
        .unwrap();
    profiles.add_to_watchlist(me, mononoke, None).await.unwrap();

    let xml = mal::export(&db, me).await.unwrap();
    assert!(
        xml.contains("<series_title>Akira &amp; &lt;friends&gt;</series_title>"),
        "{xml}"
    );
    assert!(
        !xml.contains("Unlisted") && !xml.contains("Heat"),
        "only anime with a MAL id"
    );
    let block = |mal_id: &str| {
        let at = xml.find(&format!("<series_animedb_id>{mal_id}<")).unwrap();
        xml[at..xml[at..].find("</anime>").unwrap() + at].to_string()
    };
    assert!(
        block("5114").contains("<my_status>Completed</my_status>")
            && block("5114").contains("<my_watched_episodes>2<")
    );
    assert!(block("5114").contains("<my_score>10<"));
    assert!(
        block("1").contains("<my_status>Watching</my_status>")
            && block("1").contains("<my_watched_episodes>1<")
    );
    assert!(
        block("47").contains("<my_status>Completed</my_status>")
            && block("47").contains("<my_score>7<")
    );
    assert!(block("164").contains("<my_status>Plan to Watch</my_status>"));
    // And the reader takes it back: MAL ids, completed as a watch, plan to watch as the watchlist, scores.
    let back = mal::read(&xml).unwrap();
    let get = |id: i64| back.iter().find(|e| e.mal == Some(id)).unwrap();
    assert_eq!(get(5114).rating, Some(10.0));
    assert!(!get(5114).watches.is_empty());
    assert!(get(164).watchlist);
    assert!(
        get(1).watches.is_empty(),
        "watching is not a finished watch"
    );
}

#[tokio::test]
async fn netflix_viewing_activity_reads_films_and_shows_with_either_date_order() {
    // Phase 20, I60: Netflix's CSV, Title and Date, months or days first as the account's country writes them.
    use sinephile_imports::netflix::show_of;
    assert_eq!(
        show_of("The Crown: Season 2: Misadventure"),
        Some("The Crown")
    );
    assert_eq!(
        show_of("Chernobyl: Limited Series: Episode 1"),
        Some("Chernobyl")
    );
    assert_eq!(show_of("Roma"), None);
    let dir = tempfile::tempdir().unwrap();
    let us = dir.path().join("NetflixViewingHistory.csv");
    std::fs::write(&us, "Title,Date\n\"Roma\",\"12/24/26\"\n\"The Crown: Season 2: Misadventure\",\"11/03/26\"\n\"The Crown: Season 2: Beryl\",\"12/01/26\"\n\"Roma\",\"1/2/25\"\n").unwrap();
    let (format, entries) = read(&us).unwrap();
    assert_eq!(format, Format::Netflix);
    let roma = entries.iter().find(|e| e.title == "Roma").unwrap();
    assert_eq!(
        roma.watches,
        vec![Some("2025-01-02".into()), Some("2026-12-24".into())]
    );
    assert_eq!(roma.year, None);
    let crown = entries.iter().find(|e| e.title == "The Crown").unwrap();
    assert_eq!(
        crown.watches,
        vec![Some("2026-12-01".into())],
        "a show once, on its latest day"
    );
    // A day over 12 first: the whole file is day first.
    let uk = dir.path().join("history.csv");
    std::fs::write(&uk, "Title,Date\nRoma,24/12/2026\nAmélie,02/03/2026\n").unwrap();
    let (_, entries) = read(&uk).unwrap();
    assert_eq!(
        entries
            .iter()
            .find(|e| e.title == "Amélie")
            .unwrap()
            .watches,
        vec![Some("2026-03-02".into())]
    );
}

#[tokio::test]
async fn a_title_with_no_year_is_placed_only_when_it_is_plainly_one() {
    use sinephile_imports::{place, Entry, Kind};
    let db = Db::in_memory().await.unwrap();
    let media = MediaRepository::new(&db);
    let with_votes = |t: &str, y: i64, v: i64| NewMediaItem {
        rating_votes: Some(v),
        ..NewMediaItem::film(t, y)
    };
    let roma = media
        .insert(&with_votes("Roma", 2018, 180_000))
        .await
        .unwrap();
    media
        .insert(&with_votes("Roma", 1972, 1_200))
        .await
        .unwrap();
    media
        .insert(&with_votes("Heat", 1995, 700_000))
        .await
        .unwrap();
    media
        .insert(&with_votes("Heat", 1986, 9_000))
        .await
        .unwrap();
    let film = |t: &str| Entry {
        title: t.into(),
        kind: Some(Kind::Film),
        ..Default::default()
    };
    assert_eq!(
        place(&db, &film("Roma")).await.unwrap(),
        Ok(roma),
        "150 times the votes of the next"
    );
    assert!(
        place(&db, &film("Heat")).await.unwrap().is_err(),
        "78 times is not plainly one"
    );
}

#[tokio::test]
async fn kodi_exported_library_reads_played_and_rated_films() {
    // Phase 20, I60: Kodi's videodb.xml.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("videodb.xml");
    std::fs::write(
        &path,
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>
<videodb>
  <version>1</version>
  <movie>
    <title>Heat</title>
    <year>1995</year>
    <uniqueid type="imdb" default="true">tt0113277</uniqueid>
    <playcount>2</playcount>
    <lastplayed>2025-11-02 21:14:00</lastplayed>
    <userrating>9</userrating>
    <actor><name>Al Pacino</name><role>Vincent Hanna</role></actor>
    <set><name>Michael Mann &amp; friends</name></set>
  </movie>
  <movie>
    <title>Thief</title>
    <year>1981</year>
    <id>tt0083190</id>
    <playcount>0</playcount>
  </movie>
  <tvshow><title>Twin Peaks</title><playcount>3</playcount></tvshow>
</videodb>"#,
    )
    .unwrap();
    let (format, entries) = read(&path).unwrap();
    assert_eq!(format, Format::Kodi);
    assert_eq!(
        entries.len(),
        1,
        "Thief was never played; a show is left out"
    );
    let heat = &entries[0];
    assert_eq!(
        (heat.title.as_str(), heat.year, heat.imdb.as_deref()),
        ("Heat", Some(1995), Some("tt0113277"))
    );
    assert_eq!(heat.watches, vec![Some("2025-11-02".into())]);
    assert_eq!(heat.rating, Some(9.0));
}

#[tokio::test]
async fn jellyfin_watched_state_is_asked_of_the_persons_own_server() {
    // Phase 20, I60. The fake transport answers last-queued first.
    use sinephile_imports::jellyfin;
    use sinephile_metadata_api::{FakeTransport, Response};
    let http = FakeTransport::new();
    http.push(Response::new(
        200,
        r#"{"Items":[
          {"Name":"Heat","ProductionYear":1995,"Type":"Movie","ProviderIds":{"Imdb":"tt0113277","Tmdb":"949"},
           "UserData":{"Played":true,"LastPlayedDate":"2025-11-02T21:14:00.0000000Z","PlayCount":2}},
          {"Name":"Twin Peaks","ProductionYear":1990,"Type":"Series","ProviderIds":{},"UserData":{"Played":true}},
          {"Name":"Thief","ProductionYear":1981,"Type":"Movie","ProviderIds":{},"UserData":{"Played":false}}
        ],"TotalRecordCount":3}"#,
    ));
    http.push(Response::new(
        200,
        r#"[{"Id":"a1","Name":"Ada"},{"Id":"b2","Name":"Jon"}]"#,
    ));
    let entries = jellyfin::read(&http, "http://jellyfin.example:8096/", "k3y", Some("jon"))
        .await
        .unwrap();
    let asked = http.requests.lock().unwrap().clone();
    assert_eq!(asked[0].url, "http://jellyfin.example:8096/Users");
    assert!(asked[1]
        .url
        .starts_with("http://jellyfin.example:8096/Users/b2/Items?"));
    assert!(asked.iter().all(|r| r
        .headers
        .iter()
        .any(|(k, v)| k == "X-Emby-Token" && v == "k3y")));
    assert_eq!(entries.len(), 2, "what was not played is left out");
    assert_eq!(entries[0].imdb.as_deref(), Some("tt0113277"));
    assert_eq!(entries[0].watches, vec![Some("2025-11-02".into())]);
    assert_eq!(entries[1].title, "Twin Peaks");

    // Two users and none named: it asks which, by name; a refused key says so.
    let http = FakeTransport::new();
    http.push(Response::new(
        200,
        r#"[{"Id":"a1","Name":"Ada"},{"Id":"b2","Name":"Jon"}]"#,
    ));
    let why = jellyfin::read(&http, "http://jellyfin.example:8096", "k3y", None)
        .await
        .unwrap_err()
        .to_string();
    assert!(why.contains("Ada, Jon"), "{why}");
    let http = FakeTransport::new();
    http.push(Response::new(401, ""));
    let why = jellyfin::read(&http, "http://jellyfin.example:8096", "bad", None)
        .await
        .unwrap_err()
        .to_string();
    assert!(why.contains("refused the API key"), "{why}");
}
