//! What is anime (ADR-0072): Wikidata's list put on the catalogue by number, what was matched by name before it put right,
//! and AniList asked only about what was opened or is followed.
//!
//! Every statement of `AnimeRepository` runs against a migrated database here (ADR-0026).

use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use sinephile_catalogue::{anime, repair};
use sinephile_metadata_api::transport::ResponseFuture;
use sinephile_metadata_api::wikipedia::Wikipedia;
use sinephile_metadata_api::{AniList, FakeTransport, Request, Response, Transport};
use sinephile_persistence::repositories::EpisodeRepository;
use sinephile_persistence::Db;

/// Wikidata, answering each of the five questions with the rows it is given.
#[derive(Default)]
struct Wikidata {
    /// (imdb, anilist, mal, language)
    numbered: Vec<(&'static str, &'static str, &'static str, &'static str)>,
    classed: Vec<&'static str>,
    /// (imdb, anilist, part)
    seasons: Vec<(&'static str, &'static str, &'static str)>,
    /// (imdb, is, name)
    names: Vec<(&'static str, &'static str, &'static str)>,
    asked: Mutex<usize>,
}

fn row(said: &[(&str, &str)]) -> serde_json::Value {
    said.iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| ((*k).to_owned(), serde_json::json!({ "value": v })))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

impl Transport for Wikidata {
    fn send(&self, request: Request) -> ResponseFuture<'_> {
        *self.asked.lock().unwrap() += 1;
        let url = url::Url::parse(&request.url).unwrap();
        let query = url.query_pairs().find(|(k, _)| k == "query").unwrap().1;
        let rows: Vec<_> = if query.contains("?part") {
            let of =
                |(i, a, p): &(&str, &str, &str)| row(&[("imdb", i), ("anilist", a), ("part", p)]);
            self.seasons.iter().map(of).collect()
        } else if query.contains("?is") && !query.contains("NOT EXISTS") {
            let of =
                |(i, is, n): &(&str, &str, &str)| row(&[("imdb", i), ("is", is), ("value", n)]);
            self.names.iter().map(of).collect()
        } else if query.contains("?is") {
            Vec::new()
        } else if query.contains("?class") {
            self.classed.iter().map(|i| row(&[("imdb", i)])).collect()
        } else {
            let of = |(i, a, m, l): &(&str, &str, &str, &str)| {
                row(&[("imdb", i), ("anilist", a), ("mal", m), ("language", l)])
            };
            self.numbered.iter().map(of).collect()
        };
        let body = serde_json::json!({ "results": { "bindings": rows } }).to_string();
        Box::pin(async move { Ok(Response::new(200, body)) })
    }
}

async fn title(db: &Db, kind: &str, name: &str, year: i64, imdb: &str, drawn: bool) -> i64 {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO media_items (kind, primary_title, sort_title, release_year) VALUES (?, ?, ?, ?) RETURNING id",
    )
    .bind(kind)
    .bind(name)
    .bind(name)
    .bind(year)
    .fetch_one(db.pool())
    .await
    .unwrap();
    let run = |sql: &'static str, value: String| {
        let pool = db.pool();
        async move {
            sqlx::query(sql)
                .bind(id)
                .bind(value)
                .execute(pool)
                .await
                .unwrap();
        }
    };
    run(
        "INSERT INTO external_ids (media_item_id, source, external_id) VALUES (?, 'imdb', ?)",
        imdb.into(),
    )
    .await;
    run("INSERT INTO titles (media_item_id, variant, title, normalised) VALUES (?1, 'primary', ?2, lower(?2))", name.into()).await;
    if drawn {
        sqlx::query("INSERT OR IGNORE INTO genres (name) VALUES ('Animation')")
            .execute(db.pool())
            .await
            .unwrap();
        run("INSERT INTO media_genres (media_item_id, genre_id) SELECT ?1, id FROM genres WHERE name = ?2", "Animation".into()).await;
    }
    id
}

async fn number(db: &Db, item: i64, source: &str, number: &str) {
    sqlx::query("INSERT INTO external_ids (media_item_id, source, external_id, confidence) VALUES (?, ?, ?, 0.8)")
        .bind(item)
        .bind(source)
        .bind(number)
        .execute(db.pool())
        .await
        .unwrap();
}

/// (kind, number at AniList, number at MyAnimeList)
async fn known(db: &Db, item: i64) -> (String, Option<String>, Option<String>) {
    sqlx::query_as(
        "SELECT m.kind, (SELECT external_id FROM external_ids WHERE media_item_id = m.id AND source = 'anilist'),
                (SELECT external_id FROM external_ids WHERE media_item_id = m.id AND source = 'mal')
           FROM media_items m WHERE m.id = ?",
    )
    .bind(item)
    .fetch_one(db.pool())
    .await
    .unwrap()
}

fn is(
    kind: &str,
    anilist: Option<&str>,
    mal: Option<&str>,
) -> (String, Option<String>, Option<String>) {
    (
        kind.into(),
        anilist.map(str::to_owned),
        mal.map(str::to_owned),
    )
}

fn basics(dir: &Path, rows: &[(&str, &str)]) {
    let file = std::fs::File::create(dir.join("title.basics.tsv.gz")).unwrap();
    let mut out = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
    writeln!(out, "tconst\ttitleType\tprimaryTitle").unwrap();
    for (imdb, kind) in rows {
        writeln!(out, "{imdb}\t{kind}\tSomething").unwrap();
    }
    out.finish().unwrap();
}

#[tokio::test]
async fn a_title_is_anime_by_its_number_and_never_by_its_name() {
    let (dir, db) = (tempfile::tempdir().unwrap(), Db::in_memory().await.unwrap());
    let drawn = title(&db, "series", "Harbour", 2013, "tt9000001", true).await;
    let acted = title(&db, "film", "Harbour", 2013, "tt9000002", false).await;
    let film = title(&db, "film", "Night Ferry", 2001, "tt9000003", true).await;
    let episode = title(&db, "episode", "Harbour, part one", 2014, "tt9000004", true).await;
    let there = Wikidata {
        numbered: vec![
            ("tt9000003", "70", "71", "ko"),
            ("tt9000004", "80", "", ""),
            ("tt9999999", "90", "", ""),
        ],
        classed: vec!["tt9000001"],
        seasons: vec![("tt9000001", "502", "2"), ("tt9000001", "501", "1")],
        names: vec![
            ("tt9000001", "native", "港"),
            ("tt9000001", "also", "Minato"),
            ("tt9000001", "english", "HARBOUR"),
        ],
        ..Wikidata::default()
    };
    let wiki = Wikipedia::unhurried(&there);
    let did = anime::list(&db, dir.path(), &wiki, 20_000).await.unwrap();
    assert_eq!((did.held, did.numbered, did.gained, did.lost), (2, 2, 2, 0));

    // A show whose seasons are apart there takes the first one's number, and a film stays a film.
    assert_eq!(
        known(&db, drawn).await,
        is("anime_series", Some("501"), None)
    );
    assert_eq!(
        known(&db, film).await,
        is("anime_film", Some("70"), Some("71"))
    );
    assert_eq!(known(&db, acted).await, is("film", None, None));
    assert_eq!(known(&db, episode).await, is("episode", None, None));
    let language: Option<String> =
        sqlx::query_scalar("SELECT original_language FROM media_items WHERE id = ?")
            .bind(film)
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(language.as_deref(), Some("ko"));

    // Its names are left to be made searchable, and one it has already is not there twice.
    let names: Vec<(String, String)> = sqlx::query_as(
        "SELECT variant, title FROM titles WHERE media_item_id = ? AND normalised IS NULL ORDER BY id",
    )
    .bind(drawn)
    .fetch_all(db.pool())
    .await
    .unwrap();
    let said: Vec<(&str, &str)> = names
        .iter()
        .map(|(v, t)| (v.as_str(), t.as_str()))
        .collect();
    assert_eq!(said, [("native", "港"), ("alternative", "Minato")]);
}

#[tokio::test]
async fn the_first_list_puts_right_what_names_had_matched() {
    let (dir, db) = (tempfile::tempdir().unwrap(), Db::in_memory().await.unwrap());
    // A film everybody knows, taken for a cartoon of its name; a drawn film that was made a series, and is not in the list;
    // an anime with somebody else's number; and a manga, whose number is not of this.
    let famous = title(&db, "anime_series", "Rhapsody", 2018, "tt9000001", false).await;
    let drawn = title(&db, "anime_series", "The Egg", 1985, "tt9000002", true).await;
    let listed = title(&db, "anime_series", "Low Tide", 2003, "tt9000003", false).await;
    let manga = title(&db, "manga_chapter", "Low Tide", 2001, "tt9000004", false).await;
    for (item, anilist) in [(famous, "10"), (drawn, "20"), (listed, "30"), (manga, "40")] {
        number(&db, item, "anilist", anilist).await;
        number(&db, item, "mal", anilist).await;
    }
    basics(
        dir.path(),
        &[
            ("tt9000001", "movie"),
            ("tt9000002", "video"),
            ("tt9000003", "tvMiniSeries"),
            ("tt9000005", "movie"),
        ],
    );
    let there = Wikidata {
        numbered: vec![("tt9000003", "33", "", "ja")],
        ..Wikidata::default()
    };
    let wiki = Wikipedia::unhurried(&there);
    let did = anime::list(&db, dir.path(), &wiki, 20_000).await.unwrap();
    assert_eq!((did.held, did.gained, did.lost), (1, 0, 1));
    assert_eq!(known(&db, famous).await, is("film", None, None));
    assert_eq!(known(&db, drawn).await, is("anime_film", None, None));
    assert_eq!(
        known(&db, listed).await,
        is("anime_series", Some("33"), None)
    );
    assert_eq!(
        known(&db, manga).await,
        is("manga_chapter", Some("40"), Some("40"))
    );

    // Afterwards what AniList itself said of a title stands, and nothing reads IMDb's file again.
    number(&db, drawn, "anilist", "21").await;
    std::fs::write(
        dir.path().join("title.basics.tsv.gz"),
        b"not a file to read",
    )
    .unwrap();
    let did = anime::list(&db, dir.path(), &wiki, 20_007).await.unwrap();
    assert_eq!((did.gained, did.lost), (0, 0));
    assert_eq!(known(&db, drawn).await, is("anime_film", Some("21"), None));
}

#[tokio::test]
async fn nothing_is_read_again_where_there_is_no_anime_to_put_right() {
    let (dir, db) = (tempfile::tempdir().unwrap(), Db::in_memory().await.unwrap());
    title(&db, "film", "Rhapsody", 2018, "tt9000001", false).await;
    // No file is there, and none is fetched.
    assert_eq!(repair::anime_shapes(&db, dir.path()).await.unwrap(), 0);
}

#[tokio::test]
async fn one_number_is_the_first_made_title_s_and_goes_where_the_list_says() {
    let (dir, db) = (tempfile::tempdir().unwrap(), Db::in_memory().await.unwrap());
    let abroad = title(&db, "series", "Ferry Z", 1996, "tt9000001", true).await;
    let at_home = title(&db, "series", "Ferry Z", 1989, "tt9000002", true).await;
    let there = Wikidata {
        numbered: vec![("tt9000001", "813", "", ""), ("tt9000002", "813", "", "")],
        ..Wikidata::default()
    };
    let wiki = Wikipedia::unhurried(&there);
    let did = anime::list(&db, dir.path(), &wiki, 20_000).await.unwrap();
    assert_eq!((did.held, did.numbered), (2, 1));
    assert_eq!(
        known(&db, at_home).await,
        is("anime_series", Some("813"), None)
    );
    assert_eq!(known(&db, abroad).await, is("anime_series", None, None));

    // Wikidata thinks again: the number is another's, whoever holds it.
    let there = Wikidata {
        numbered: vec![("tt9000001", "813", "", "")],
        ..Wikidata::default()
    };
    let wiki = Wikipedia::unhurried(&there);
    anime::list(&db, dir.path(), &wiki, 20_007).await.unwrap();
    assert_eq!(
        known(&db, abroad).await,
        is("anime_series", Some("813"), None)
    );
    assert_eq!(known(&db, at_home).await, is("anime_series", None, None));
}

#[tokio::test]
async fn the_list_is_asked_for_once_a_week_and_an_empty_one_is_none() {
    let (dir, db) = (tempfile::tempdir().unwrap(), Db::in_memory().await.unwrap());
    let harbour = title(&db, "anime_series", "Harbour", 2013, "tt9000001", false).await;
    number(&db, harbour, "anilist", "5").await;
    basics(dir.path(), &[("tt9000001", "tvSeries")]);
    let nothing = Wikidata::default();
    let wiki = Wikipedia::unhurried(&nothing);
    assert!(anime::keep_current(&db, dir.path(), &wiki, 20_000)
        .await
        .is_err());
    assert_eq!(
        known(&db, harbour).await,
        is("anime_series", Some("5"), None)
    );
    assert!(
        anime::due(&db, 20_000).await.unwrap(),
        "asked again at the next check"
    );

    let there = Wikidata {
        numbered: vec![("tt9000001", "7", "", "")],
        ..Wikidata::default()
    };
    let wiki = Wikipedia::unhurried(&there);
    let run = |today| anime::keep_current(&db, dir.path(), &wiki, today);
    assert!(run(20_000).await.unwrap().is_some());
    assert_eq!(*there.asked.lock().unwrap(), 5);
    assert!(run(20_006).await.unwrap().is_none());
    assert_eq!(
        *there.asked.lock().unwrap(),
        5,
        "nothing is asked in between"
    );
    assert!(run(20_007).await.unwrap().is_some());
    // A clock that was put back does not stop it for years.
    assert!(run(19_000).await.unwrap().is_some());
}

fn found(id: i64, name: &str, year: impl std::fmt::Display, format: &str) -> Response {
    Response::new(
        200,
        format!(
            r#"{{"data":{{"Media":{{"id":{id},"idMal":{},"title":{{"romaji":"{name}","english":null,"native":"港の灯"}},"format":"{format}","status":"RELEASING","episodes":null,"seasonYear":{year},"nextAiringEpisode":null,"countryOfOrigin":"JP"}}}}}}"#,
            id + 1
        ),
    )
}

#[tokio::test]
async fn a_new_drawn_show_is_asked_about_when_it_is_opened_and_believed_only_if_it_is_the_same() {
    let db = Db::in_memory().await.unwrap();
    let new = title(&db, "series", "Harbour Lights", 2026, "tt9000001", true).await;
    let acted = title(&db, "series", "Harbour Lights", 2026, "tt9000002", false).await;
    let english = title(&db, "series", "Harbour Lights", 2026, "tt9000003", true).await;
    sqlx::query("UPDATE media_items SET original_language = 'en' WHERE id = ?")
        .bind(english)
        .execute(db.pool())
        .await
        .unwrap();

    let there = FakeTransport::new();
    let anilist = AniList::new(&there).await;
    // Not drawn, or made in English: AniList is not even asked.
    assert!(!anime::meet(&db, &anilist, acted).await.unwrap());
    assert!(!anime::meet(&db, &anilist, english).await.unwrap());
    assert!(there.requests.lock().unwrap().is_empty());

    // Something else of a like name, the same name years apart or of no year, and a film of it, are not it.
    for other in [
        found(4, "Harbour Lights Special", 2026, "TV"),
        found(4, "Harbour Lights", 1991, "TV"),
        found(4, "Harbour Lights", "null", "TV"),
        found(4, "Harbour Lights", 2026, "MOVIE"),
    ] {
        there.push(other);
        assert!(!anime::meet(&db, &anilist, new).await.unwrap());
    }
    assert_eq!(known(&db, new).await, is("series", None, None));

    there.push(found(4, "Harbour Lights", 2026, "TV"));
    assert!(anime::meet(&db, &anilist, new).await.unwrap());
    assert_eq!(
        known(&db, new).await,
        is("anime_series", Some("4"), Some("5"))
    );
    let native: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM titles WHERE media_item_id = ? AND variant = 'native' AND title = '港の灯'",
    )
    .bind(new)
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(native, 1);

    // Known now, it is not asked about again; and its number is nobody else's.
    let asked = there.requests.lock().unwrap().len();
    assert!(!anime::meet(&db, &anilist, new).await.unwrap());
    assert_eq!(there.requests.lock().unwrap().len(), asked);
    let twin = title(&db, "series", "Harbour Lights", 2026, "tt9000004", true).await;
    there.push(found(4, "Harbour Lights", 2026, "TV"));
    assert!(!anime::meet(&db, &anilist, twin).await.unwrap());
    assert_eq!(known(&db, twin).await, is("series", None, None));
}

#[tokio::test]
async fn a_show_airs_when_the_soonest_of_its_seasons_does() {
    let (dir, db) = (tempfile::tempdir().unwrap(), Db::in_memory().await.unwrap());
    let show = title(&db, "series", "Harbour", 2013, "tt9000001", true).await;
    let ended = title(&db, "series", "Low Tide", 1998, "tt9000002", true).await;
    let there = Wikidata {
        numbered: vec![("tt9000002", "9", "", "")],
        classed: vec!["tt9000001"],
        seasons: vec![
            ("tt9000001", "501", "1"),
            ("tt9000001", "503", "3"),
            ("tt9000001", "504", "4"),
        ],
        ..Wikidata::default()
    };
    let wiki = Wikipedia::unhurried(&there);
    anime::list(&db, dir.path(), &wiki, 20_000).await.unwrap();

    let there = FakeTransport::new();
    there.push(Response::new(
        200,
        r#"{"data":{"Page":{"media":[
            {"id":9,"nextAiringEpisode":null},
            {"id":501,"nextAiringEpisode":null},
            {"id":504,"nextAiringEpisode":{"airingAt":1900000000,"timeUntilAiring":9,"episode":1}},
            {"id":503,"nextAiringEpisode":{"airingAt":1800000000,"timeUntilAiring":5,"episode":7}}
        ]}}}"#,
    ));
    let anilist = AniList::new(&there).await;
    assert_eq!(
        anime::airing(&db, &anilist, &[show, ended]).await.unwrap(),
        1
    );
    let episodes = EpisodeRepository::new(&db);
    assert_eq!(
        episodes.next_airing(show).await.unwrap(),
        Some((7, 1_800_000_000))
    );
    assert_eq!(episodes.next_airing(ended).await.unwrap(), None);
    let asked = there.requests.lock().unwrap();
    assert_eq!(asked.len(), 1, "every show in one question");
    let body = asked[0].body.clone().unwrap_or_default();
    assert!(body.contains("[501,503,504,9]"), "{body}");
}

#[tokio::test]
async fn more_shows_than_one_question_holds_are_asked_about_in_several() {
    let db = Db::in_memory().await.unwrap();
    let mut shows = Vec::new();
    for n in 1..=60 {
        let show = title(
            &db,
            "anime_series",
            "Harbour",
            2000,
            &format!("tt90001{n:02}"),
            true,
        )
        .await;
        number(&db, show, "anilist", &n.to_string()).await;
        shows.push(show);
    }
    let there = FakeTransport::new();
    let airs = |n: i64| {
        Response::new(
            200,
            format!(
                r#"{{"data":{{"Page":{{"media":[{{"id":{n},"nextAiringEpisode":{{"airingAt":1800000000,"timeUntilAiring":5,"episode":{n}}}}}]}}}}}}"#
            ),
        )
    };
    // The last pushed is the first answered.
    there.push(airs(57));
    there.push(airs(3));
    let anilist = AniList::new(&there).await;
    assert_eq!(anime::airing(&db, &anilist, &shows).await.unwrap(), 2);
    let next = EpisodeRepository::new(&db)
        .next_airing(shows[56])
        .await
        .unwrap();
    assert_eq!(next, Some((57, 1_800_000_000)));
}
