//! A reading list as MyAnimeList hands it out: a gzipped XML of manga, put with the works there are to read, and read
//! here as far (Phase 26).

use std::io::Write;

use sinephile_imports::{import, read, Format, Kind, Summary};
use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::{NewProfile, NewWork, ProfileRepository, WorkRepository};
use sinephile_persistence::{Db, TitleVariant};
use sinephile_works::elsewhere;

fn manga(
    title: &str,
    of: (i64, i64),
    read: (i64, i64),
    score: i64,
    status: &str,
    on: &str,
) -> String {
    let ((volumes, chapters), (volume, chapter)) = (of, read);
    format!(
        "<manga><manga_mangadb_id>7</manga_mangadb_id><manga_title><![CDATA[{title}]]></manga_title>\
         <manga_volumes>{volumes}</manga_volumes><manga_chapters>{chapters}</manga_chapters>\
         <my_read_volumes>{volume}</my_read_volumes><my_read_chapters>{chapter}</my_read_chapters>\
         <my_finish_date>{on}</my_finish_date><my_score>{score}</my_score><my_status>{status}</my_status></manga>"
    )
}

const NEVER: &str = "0000-00-00";

fn list() -> String {
    let lines = [
        manga(
            "Minato no Hikari",
            (18, 162),
            (18, 162),
            10,
            "Completed",
            "2021-06-30",
        ),
        manga("Night Ferry", (0, 0), (0, 41), 7, "Reading", NEVER),
        manga("The Long Water", (0, 0), (0, 12), 3, "Dropped", NEVER),
        manga("Tidewater", (4, 20), (0, 0), 0, "Plan to Read", NEVER),
        manga("The Lamp", (3, 0), (1, 0), 0, "On-Hold", NEVER),
        manga("Two of a Name", (0, 0), (0, 9), 0, "Reading", NEVER),
        manga("Nobody Has This", (0, 0), (0, 9), 0, "Reading", NEVER),
        // Its catalogue name is "Yūgure no Tōdai", and it is a web novel with a comic made of it.
        manga("Yuugure no Toudai", (0, 0), (0, 9), 0, "Reading", NEVER),
    ];
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" ?><myanimelist><myinfo><user_export_type>2</user_export_type></myinfo>{}</myanimelist>",
        lines.concat()
    )
}

fn work(form: Form, title: &str, volumes: Option<i64>) -> NewWork {
    NewWork {
        volumes,
        known: Some(20),
        ..NewWork::named(form, title)
    }
}

#[tokio::test]
async fn a_reading_list_is_read_here_as_far_and_twice_adds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mangalist_1766800000_-_7.xml.gz");
    let mut gz = flate2::write::GzEncoder::new(
        std::fs::File::create(&path).unwrap(),
        flate2::Compression::default(),
    );
    gz.write_all(list().as_bytes()).unwrap();
    gz.finish().unwrap();
    let (format, entries) = read(&path).unwrap();
    assert_eq!((format, entries.len()), (Format::Mal, 8));
    assert!(entries.iter().all(|e| e.kind == Some(Kind::Reading)));

    let db = Db::in_memory().await.unwrap();
    let works = WorkRepository::new(&db);
    let harbour = NewWork {
        names: vec![(TitleVariant::Romaji, "Minato no Hikari".into())],
        ..work(Form::Manga, "Harbour Lights", Some(18))
    };
    let ids = works
        .add(&[
            harbour,
            work(Form::Webtoon, "Night Ferry", None),
            work(Form::Manga, "The Long Water", None),
            work(Form::Manga, "Tidewater", Some(4)),
            // A novel a film was made of, and a light novel and a manga by its name: three volumes says which.
            work(Form::Book, "The Lamp", None),
            work(Form::Manga, "The Lamp", Some(9)),
            work(Form::LightNovel, "The Lamp", Some(3)),
            // These two cannot be told apart, and are not guessed at.
            work(Form::Manga, "Two of a Name", None),
            work(Form::LightNovel, "Two of a Name", None),
            // Only a book, which a list of manga does not mean.
            work(Form::Book, "Nobody Has This", None),
            NewWork {
                names: vec![(TitleVariant::Romaji, "Yūgure no Tōdai".into())],
                language: Some("ko".into()),
                ..work(Form::Book, "Lighthouse at Dusk", None)
            },
        ])
        .await
        .unwrap();
    let profiles = ProfileRepository::new(&db);
    let me = profiles
        .create_with(&NewProfile {
            name: "Me",
            ..Default::default()
        })
        .await
        .unwrap();

    // One of its chapters is on this PC, and read when the list says it was.
    let numbers = sinephile_persistence::repositories::Numbers {
        volume: None,
        chapter: Some(40.0),
    };
    let fortieth = works.part(ids[1], numbers, "Chapter 40").await.unwrap();

    let s = import(&db, me, &entries, "2026-12-27 10:00:00")
        .await
        .unwrap();
    let why: Vec<_> = s
        .unmatched
        .iter()
        .map(|u| (u.title.as_str(), u.why.as_str()))
        .collect();
    assert_eq!(
        why,
        [
            ("Two of a Name", "a manga and a light novel have that name"),
            (
                "Nobody Has This",
                "nothing to read by that name in the catalogue"
            ),
        ]
    );
    assert_eq!(
        (s.matched, s.ratings, s.watchlist, s.read, s.watches),
        (6, 3, 1, 4, 0)
    );

    let read = async |work: i64| -> Vec<String> {
        let parts = works.parts(me, work).await.unwrap();
        let parts = parts.into_iter().filter(|p| p.finished);
        parts.map(|p| p.name).collect()
    };
    assert_eq!(read(ids[0]).await, ["Chapter 162"]);
    assert_eq!(read(ids[1]).await, ["Chapter 40", "Chapter 41"]);
    assert_eq!(read(ids[2]).await, Vec::<String>::new(), "put aside");
    assert_eq!(read(ids[6]).await, ["Volume 1"]);
    assert_eq!(read(ids[5]).await, Vec::<String>::new(), "another Lamp");
    assert_eq!(read(ids[10]).await, ["Chapter 9"]);
    assert_eq!(profiles.rating(me, ids[0]).await.unwrap(), Some(10));
    assert_eq!(profiles.rating(me, ids[2]).await.unwrap(), Some(3));
    assert_eq!(profiles.to_read(me).await.unwrap(), [ids[3]]);
    let told = works.work(ids[0]).await.unwrap().unwrap();
    assert_eq!(
        told.chapters,
        Some(162),
        "so that all of it is known to be read"
    );

    // Chapters 1 to 40 are true of whatever an add-on offers, too.
    let far = async |work| {
        let far = elsewhere::reached(&db, me, work).await.unwrap();
        (far.chapter, far.volume)
    };
    assert_eq!(far(ids[1]).await, (41, 0));
    assert_eq!(far(ids[2]).await, (12, 0), "put aside after twelve");
    assert_eq!(far(ids[3]).await, (0, 0));
    let tenth = sinephile_persistence::repositories::Numbers {
        volume: None,
        chapter: Some(10.0),
    };
    // One of those opened, of a work no part of which has a place here.
    let taken = elsewhere::take(&db, me, ids[2], tenth, "Chapter 10", true).await;
    taken.unwrap();
    assert_eq!(read(ids[2]).await, ["Chapter 10"]);
    // "Mark as unread" stands until the list says more: the same one again is no news.
    elsewhere::forget(&db, me, ids[2]).await.unwrap();
    assert_eq!(far(ids[2]).await, (0, 0));
    let further = async |chapter| {
        let work = works.work(ids[2]).await.unwrap().unwrap();
        let to = elsewhere::Reached {
            chapter,
            volume: 0,
            all: false,
            reading: false,
        };
        let (none, at) = (Default::default(), "2026-12-27 11:00:00");
        elsewhere::read(&db, me, &work, &[], to, &none, at)
            .await
            .unwrap();
        far(ids[2]).await
    };
    assert_eq!(further(12).await, (0, 0));
    assert_eq!(further(13).await, (13, 0));
    assert_eq!(further(12).await, (13, 0), "never lowered");

    // When it was finished, where the list says.
    let on: Vec<(i64, String)> = works
        .read_through(me)
        .await
        .unwrap()
        .into_iter()
        .map(|(work, _, at)| (work, at))
        .collect();
    assert!(
        on.contains(&(ids[0], "2021-06-30 00:00:00".into())),
        "{on:?}"
    );
    assert!(on.iter().filter(|(work, _)| *work == ids[1]).count() == 2);
    let dated = on.iter().find(|(work, _)| *work == ids[2]).unwrap();
    assert_eq!(dated.1, "2026-12-27 10:00:00", "as near as the list says");
    let _ = fortieth;

    let again = import(&db, me, &entries, "2026-12-28 10:00:00")
        .await
        .unwrap();
    assert_eq!(
        Summary {
            ratings: 0,
            watchlist: 0,
            ..again
        },
        Summary {
            entries: 8,
            matched: 6,
            unmatched: s.unmatched.clone(),
            ..Summary::default()
        }
    );
}

#[test]
fn a_file_that_is_no_list_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.xml");
    std::fs::write(&path, "<notes><note>milk</note></notes>").unwrap();
    let said = read(&path).unwrap_err().to_string();
    assert!(said.contains("it lists no anime and no manga"), "{said}");
    // Cut short: what does not unpack is not read as text.
    std::fs::write(dir.path().join("cut.xml.gz"), [0x1f, 0x8b, 8, 0, 0]).unwrap();
    assert!(read(&dir.path().join("cut.xml.gz")).is_err());
}
