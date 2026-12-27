//! Books and comics in a library (Phase 26): found among films, read for what they say, and put on the right shelf.

use std::io::Write;
use std::path::Path;

use sinephile_library::books::{adopt, choose, index, reading_folders, set_reading_folder};
use sinephile_library::covers::Covers;
use sinephile_library::identify::Cache;
use sinephile_library::reading::{being_read, put_down, to_open};
use sinephile_library::scan::{scan, Progress, ScanReport};
use sinephile_library::watch::{apply, Applied, Change};
use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::{
    LibraryRepository, Maker, NewWork, Numbers, Part, PartFile, Place, Probe, ProfileRepository,
    WorkRepository,
};
use sinephile_persistence::Db;

fn quiet(_: Progress) {}

fn no_probe(_: &Path) -> Option<Probe> {
    None
}

/// A small grey picture.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x06, 0x08, 0x00, 0x00, 0x00, 0x00, 0xc1, 0x52, 0x60,
    0xa9, 0x00, 0x00, 0x00, 0x0e, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0x01, 0x04, 0x0c,
    0xb8, 0x08, 0x00, 0x19, 0x6d, 0x12, 0xc1, 0xeb, 0x05, 0xa0, 0x17, 0x00, 0x00, 0x00, 0x00, 0x49,
    0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn zip(path: &Path, files: &[(&str, &[u8])]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, bytes) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

/// A comic, with what is said of it inside when there is anything.
fn comic(path: &Path, info: &str) {
    let xml = format!("<ComicInfo>{info}</ComicInfo>");
    let mut files: Vec<(&str, &[u8])> = vec![("01.png", PNG), ("02.png", PNG)];
    if !info.is_empty() {
        files.push(("ComicInfo.xml", xml.as_bytes()));
    }
    zip(path, &files);
}

fn novel(path: &Path, title: &str, author: &str, more: &str) {
    let opf = format!(
        "<package version=\"3.0\"><metadata><title>{title}</title><creator>{author}</creator>{more}</metadata>\
         <manifest><item id=\"a\" href=\"a.xhtml\" media-type=\"application/xhtml+xml\"/></manifest>\
         <spine><itemref idref=\"a\"/></spine></package>"
    );
    zip(
        path,
        &[
            ("mimetype", b"application/epub+zip"),
            (
                "META-INF/container.xml",
                b"<container><rootfiles><rootfile full-path=\"b.opf\" \
                  media-type=\"application/oebps-package+xml\"/></rootfiles></container>",
            ),
            ("b.opf", opf.as_bytes()),
            (
                "a.xhtml",
                b"<html><body><h1>One</h1><p>She lit the lamp.</p></body></html>",
            ),
        ],
    );
}

struct Shelf {
    db: Db,
    me: i64,
    folder: i64,
    dir: tempfile::TempDir,
}

impl Shelf {
    async fn new() -> Self {
        let db = Db::in_memory().await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let me = ProfileRepository::new(&db)
            .create("Me", true)
            .await
            .unwrap();
        let folder = LibraryRepository::new(&db)
            .add_folder(&dir.path().to_string_lossy())
            .await
            .unwrap();
        Self {
            db,
            me,
            folder,
            dir,
        }
    }

    async fn scan(&self) -> ScanReport {
        scan(&self.db, self.folder, self.dir.path(), no_probe, &quiet)
            .await
            .unwrap()
    }

    /// Each work with files, by title, and what its parts are called.
    async fn shelves(&self) -> Vec<(String, Form, Vec<String>)> {
        let works = WorkRepository::new(&self.db);
        let mut out = Vec::new();
        for shelved in works.shelf().await.unwrap() {
            let work = works.work(shelved.work).await.unwrap().unwrap();
            let parts = works.parts(self.me, work.id).await.unwrap();
            let names: Vec<String> = parts
                .into_iter()
                .filter(|p: &Part| p.file.is_some())
                .map(|p| p.name)
                .collect();
            out.push((work.title, work.form, names));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        out
    }

    fn at(&self, name: &str) -> std::path::PathBuf {
        self.dir.path().join(name)
    }
}

fn listed(form: Form, title: &str, maker: &str) -> NewWork {
    NewWork {
        form,
        title: title.into(),
        names: vec![],
        makers: vec![Maker {
            person_id: Some(1_900_000_000 + maker.len() as i64),
            name: maker.into(),
            drew: false,
        }],
        genres: vec![],
        audience: None,
        year: Some(1990),
        ended: None,
        volumes: None,
        language: None,
        known: Some(30),
        anilist: None,
        article: Some(title.into()),
        synopsis: None,
        adult: false,
    }
}

#[tokio::test]
async fn books_among_films_go_on_shelves_of_their_own() {
    let s = Shelf::new().await;
    let works = WorkRepository::new(&s.db);
    let known = works
        .add(&[
            listed(Form::Manga, "Harbour Lights", "Hana Mori"),
            listed(Form::Book, "The Lamp", "Ada Novelist"),
        ])
        .await
        .unwrap();
    comic(&s.at("Harbour Lights/Harbour Lights v02.cbz"), "");
    comic(&s.at("Harbour Lights/Harbour Lights v01.cbz"), "");
    comic(
        &s.at("x_final.cbz"),
        "<Series>Night Ferry</Series><Number>4</Number><Title>Fog</Title><Writer>Bo Drawn</Writer>",
    );
    novel(&s.at("a.epub"), "The Lamp", "Ada Novelist", "");
    novel(
        &s.at("b.epub"),
        "The Lamp",
        "Somebody Else",
        "<meta name=\"calibre:series\" content=\"The Coast\"/><meta name=\"calibre:series_index\" content=\"2\"/>",
    );
    // Not books here: this is a folder of films.
    std::fs::write(s.at("bill.pdf"), b"%PDF-1.4").unwrap();
    zip(&s.at("backup.zip"), &[("1.png", PNG), ("2.png", PNG)]);
    std::fs::write(s.at("broken.cbz"), b"nothing").unwrap();

    let report = s.scan().await;
    assert_eq!((report.books, report.shelved, report.asked), (6, 6, 0));
    let of = |title: &str, form, parts: &[&str]| {
        let parts = parts.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
        (title.to_owned(), form, parts)
    };
    assert_eq!(
        s.shelves().await,
        [
            of("Harbour Lights", Form::Manga, &["Volume 1", "Volume 2"]),
            of("Night Ferry", Form::Comic, &["Issue 4: Fog"]),
            of("The Coast", Form::Book, &["The Lamp"]),
            of("The Lamp", Form::Book, &["The Lamp"]),
            of("broken", Form::Comic, &["broken"]),
        ]
    );
    let shelf = works.shelf().await.unwrap();
    assert!(known.iter().all(|k| shelf.iter().any(|w| w.work == *k)));

    // Again: nothing is read twice.
    let again = s.scan().await;
    assert_eq!((again.unchanged, again.shelved), (6, 0));

    // One taken away: its work goes with it once it is forgotten, and the catalogue's stays in the catalogue.
    std::fs::remove_file(s.at("x_final.cbz")).unwrap();
    s.scan().await;
    assert_eq!(s.shelves().await.len(), 4);
}

#[tokio::test]
async fn a_novel_of_a_series_is_the_work_the_catalogue_has_or_a_volume_of_its_series() {
    let s = Shelf::new().await;
    let works = WorkRepository::new(&s.db);
    works
        .add(&[
            listed(Form::Book, "The Lamp", "Ada Novelist"),
            listed(Form::Book, "The Coast", "Ada Novelist"),
        ])
        .await
        .unwrap();
    let second = "<meta name=\"calibre:series\" content=\"The Coast\"/><meta name=\"calibre:series_index\" content=\"2\"/>";
    let third = "<meta name=\"calibre:series\" content=\"The Coast\"/><meta name=\"calibre:series_index\" content=\"3\"/>";
    novel(&s.at("a.epub"), "The Lamp", "Ada Novelist", second);
    novel(&s.at("b.epub"), "Low Water", "Ada Novelist", third);
    comic(&s.at("Harbour Lights c010.5.cbz"), "");
    s.scan().await;
    let mut found = Vec::new();
    for on in works.shelf().await.unwrap() {
        let work = works.work(on.work).await.unwrap().unwrap();
        for part in works.parts(s.me, on.work).await.unwrap() {
            found.push((
                work.title.clone(),
                part.name,
                part.numbers.volume,
                part.numbers.chapter,
            ));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let of = |title: &str, part: &str, volume, chapter| {
        (title.to_owned(), part.to_owned(), volume, chapter)
    };
    assert_eq!(
        found,
        [
            of("Harbour Lights", "Chapter 10.5", None, Some(10.5)),
            of("The Coast", "Low Water", Some(3.0), None),
            of("The Lamp", "The Lamp", None, None),
        ]
    );
}

#[tokio::test]
async fn a_folder_is_one_of_books_until_somebody_says_it_is_not() {
    let db = Db::in_memory().await.unwrap();
    for (folder, reading, left) in [
        (3, true, vec![3]),
        (5, true, vec![3, 5]),
        (3, true, vec![5, 3]),
        (5, false, vec![3]),
        (9, false, vec![3]),
        (3, false, vec![]),
    ] {
        set_reading_folder(&db, folder, reading).await.unwrap();
        assert_eq!(reading_folders(&db).await.unwrap(), left);
    }
}

#[tokio::test]
async fn in_a_folder_of_books_folders_of_pictures_are_books_too() {
    let s = Shelf::new().await;
    set_reading_folder(&s.db, s.folder, true).await.unwrap();
    for chapter in ["Chapter 1", "Chapter 2"] {
        for page in ["1.png", "2.png", "3.png"] {
            let path = s.at(&format!("Harbour Lights/{chapter}/{page}"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, PNG).unwrap();
        }
    }
    zip(
        &s.at("Night Ferry 07.zip"),
        &[("1.png", PNG), ("2.png", PNG)],
    );
    // Covers beside a book are not a book.
    for cover in ["a.jpg", "b.jpg", "c.jpg"] {
        std::fs::write(s.at(cover), PNG).unwrap();
    }
    std::fs::write(s.at("film.mkv"), b"x").unwrap();

    let report = s.scan().await;
    assert_eq!((report.files, report.books), (3, 3));
    let names: Vec<_> = s.shelves().await;
    assert_eq!(names[0].0, "Harbour Lights");
    assert_eq!(names[0].2, ["Chapter 1", "Chapter 2"]);
    assert_eq!(
        (names[1].0.as_str(), names[1].2[0].as_str()),
        ("Night Ferry", "Issue 7")
    );

    // A page more, seen by the watcher, is a change to its book.
    let page = s.at("Harbour Lights/Chapter 2/4.png");
    std::fs::write(&page, PNG).unwrap();
    let s = &s;
    let change = |c: Change| async move {
        let cache = Cache::default();
        let root = s.dir.path();
        apply(&s.db, s.folder, root, &c, no_probe, &cache)
            .await
            .unwrap()
    };
    assert_eq!(
        change(Change::Upsert(page)).await,
        Applied::Added { accepted: true }
    );
    assert_eq!(s.shelves().await[0].2.len(), 2);

    // One that arrives, and one that goes.
    comic(&s.at("Harbour Lights/Harbour Lights c003.cbz"), "");
    let new = s.at("Harbour Lights/Harbour Lights c003.cbz");
    change(Change::Upsert(new.clone())).await;
    assert_eq!(s.shelves().await[0].2.len(), 3);
    let moved = s.at("Harbour Lights/c3.cbz");
    std::fs::rename(&new, &moved).unwrap();
    let whole = Change::Rename {
        from: new,
        to: moved.clone(),
    };
    assert_eq!(change(whole).await, Applied::Moved);
    std::fs::remove_file(&moved).unwrap();
    assert_eq!(change(Change::Remove(moved)).await, Applied::Missing(1));
    assert_eq!(s.shelves().await[0].2.len(), 2);
}

/// A picture that says it is 800 by 5,000: only its first bytes are read to know that.
fn tall() -> Vec<u8> {
    let mut png = PNG.to_vec();
    png[16..20].copy_from_slice(&800u32.to_be_bytes());
    png[20..24].copy_from_slice(&5000u32.to_be_bytes());
    png[29..33].copy_from_slice(&0x6c8a56f9u32.to_be_bytes());
    png
}

#[tokio::test]
async fn one_long_strip_is_a_webtoon_when_nothing_says_what_it_is() {
    let s = Shelf::new().await;
    let strip = tall();
    let pages: &[(&str, &[u8])] = &[("1.png", &strip), ("2.png", &strip)];
    zip(&s.at("Night Ferry 01.cbz"), pages);
    zip(
        &s.at("The Long Water 01.cbz"),
        &[
            ("1.png", &strip),
            ("2.png", &strip),
            (
                "ComicInfo.xml",
                b"<ComicInfo><Manga>Yes</Manga></ComicInfo>",
            ),
        ],
    );
    comic(&s.at("Harbour Lights 01.cbz"), "");
    s.scan().await;
    let mut forms: Vec<_> = WorkRepository::new(&s.db)
        .names()
        .await
        .unwrap()
        .into_iter()
        .map(|w| (w.title, w.form))
        .collect();
    forms.sort();
    assert_eq!(
        forms,
        [
            ("Harbour Lights".to_owned(), Form::Comic),
            ("Night Ferry".to_owned(), Form::Webtoon),
            ("The Long Water".to_owned(), Form::Manga),
        ]
    );
}

#[tokio::test]
async fn a_work_only_a_file_told_of_becomes_the_catalogues_when_it_has_one() {
    let s = Shelf::new().await;
    comic(&s.at("Harbour Lights v01.cbz"), "");
    comic(&s.at("Night Ferry v01.cbz"), "");
    s.scan().await;
    let works = WorkRepository::new(&s.db);
    let own = works.shelf().await.unwrap();
    assert_eq!(own.len(), 2);

    let known = works
        .add(&[
            listed(Form::Manga, "Harbour Lights", "Hana Mori"),
            listed(Form::Manga, "Night Ferry", "Hana Mori"),
        ])
        .await
        .unwrap();
    // Somebody has said the ferry is its own.
    let library = LibraryRepository::new(&s.db);
    let ferry = library
        .file_by_path(&s.at("Night Ferry v01.cbz").to_string_lossy())
        .await
        .unwrap()
        .unwrap();
    let mut by_hand = library.match_of(ferry.id).await.unwrap().unwrap();
    by_hand.confirmed = true;
    library.set_match(ferry.id, &by_hand).await.unwrap();

    let index = index(&s.db).await.unwrap();
    assert_eq!(adopt(&s.db, &index).await.unwrap(), 1);
    let shelf: Vec<i64> = works
        .shelf()
        .await
        .unwrap()
        .iter()
        .map(|w| w.work)
        .collect();
    assert!(shelf.contains(&known[0]) && !shelf.contains(&known[1]));
    let parts = works.parts(s.me, known[0]).await.unwrap();
    assert_eq!(
        parts[0].numbers,
        Numbers {
            volume: Some(1.0),
            chapter: None
        }
    );
    assert_eq!(adopt(&s.db, &index).await.unwrap(), 0);
}

#[tokio::test]
async fn a_wrong_match_put_right_stays_right() {
    let s = Shelf::new().await;
    let works = WorkRepository::new(&s.db);
    let known = works
        .add(&[
            listed(Form::Manga, "Harbour Lights", "Hana Mori"),
            listed(Form::Comic, "The Lamp", "Ada Novelist"),
        ])
        .await
        .unwrap();
    comic(&s.at("Harbour Lights v01.cbz"), "");
    comic(&s.at("Harbour Lights v02.cbz"), "");
    s.scan().await;
    let parts = |work: i64| {
        let works = WorkRepository::new(&s.db);
        async move { works.parts(s.me, work).await.unwrap().len() }
    };
    assert_eq!(parts(known[0]).await, 2);

    // Another work's: what comes later under the same name follows, and what does not, does not.
    let lamp = choose(&s.db, known[0], Some(known[1])).await.unwrap();
    assert_eq!(
        (lamp, parts(known[0]).await, parts(lamp).await),
        (known[1], 0, 2)
    );
    comic(&s.at("Harbour Lights v03.cbz"), "");
    comic(&s.at("more/Harbour Lights v04.cbz"), "");
    s.scan().await;
    assert_eq!((parts(known[0]).await, parts(lamp).await), (1, 3));

    // None the catalogue has: one of their own, by their own name, which the catalogue does not take back.
    let own = choose(&s.db, lamp, None).await.unwrap();
    assert!(!known.contains(&own));
    let told = works.work(own).await.unwrap().unwrap();
    assert_eq!(
        (told.title.as_str(), parts(own).await),
        ("Harbour Lights", 3)
    );
    assert!(
        works.work(lamp).await.unwrap().is_some(),
        "the catalogue keeps its own"
    );
    let index = index(&s.db).await.unwrap();
    assert_eq!(adopt(&s.db, &index).await.unwrap(), 0);
    s.scan().await;
    assert_eq!(parts(own).await, 3);
    // Said again of one that is its own already, it stays.
    assert_eq!(choose(&s.db, own, None).await.unwrap(), own);
}

#[tokio::test]
async fn a_place_is_kept_and_the_next_part_follows_the_last_page() {
    let s = Shelf::new().await;
    for n in 1..=3 {
        comic(&s.at(&format!("Harbour Lights v0{n}.cbz")), "");
    }
    s.scan().await;
    let works = WorkRepository::new(&s.db);
    let work = works.shelf().await.unwrap()[0].work;
    let ids: Vec<i64> = works
        .parts(s.me, work)
        .await
        .unwrap()
        .iter()
        .map(|p| p.id)
        .collect();
    let next = || async {
        to_open(&s.db, s.me, work)
            .await
            .unwrap()
            .map(|g| (g.part.id, g.begun))
    };
    assert!(being_read(&s.db, s.me, 9).await.unwrap().is_empty());
    assert_eq!(next().await, Some((ids[0], false)));

    let place = |at| Place {
        at,
        of: 2,
        read_at: String::new(),
    };
    // Looked into, and put down at once: the place is kept, and it was not read.
    assert!(!put_down(&s.db, s.me, ids[0], &place(1), 5).await.unwrap());
    let profiles = ProfileRepository::new(&s.db);
    assert!(profiles.readings(s.me).await.unwrap().is_empty());
    assert_eq!(next().await, Some((ids[0], true)));
    // A good while in the middle of it was read, and did not finish it.
    assert!(!put_down(&s.db, s.me, ids[0], &place(1), 400).await.unwrap());
    assert!(put_down(&s.db, s.me, ids[0], &place(2), 600).await.unwrap());
    let mut log: Vec<_> = profiles
        .readings(s.me)
        .await
        .unwrap()
        .iter()
        .map(|r| (r.watched_seconds, r.completed))
        .collect();
    log.sort_unstable();
    assert_eq!(log, [(400, false), (600, true)]);
    assert_eq!(next().await, Some((ids[1], true)));
    let reading = being_read(&s.db, s.me, 9).await.unwrap();
    assert_eq!((reading.len(), reading[0].part.id), (1, ids[1]));

    // Taken off the shelf of what is being read, until it is read again.
    profiles.hide_from_continue(s.me, work).await.unwrap();
    assert!(being_read(&s.db, s.me, 9).await.unwrap().is_empty());
    for id in &ids[1..] {
        // However quickly its last page came.
        put_down(&s.db, s.me, *id, &place(2), 5).await.unwrap();
    }
    assert_eq!(
        profiles.readings(s.me).await.unwrap().len(),
        2 + ids.len() - 1
    );
    // All of it read: its first part again.
    assert_eq!(next().await, Some((ids[0], false)));
}

#[tokio::test]
async fn a_comic_that_says_it_is_for_everyone_is_for_children() {
    let s = Shelf::new().await;
    for (name, said) in [
        (
            "Harbour Lights",
            "<AgeRating>Everyone</AgeRating><Genre>Comedy</Genre>",
        ),
        (
            "Night Ferry",
            "<AgeRating>Everyone</AgeRating><Genre>Family</Genre>",
        ),
        (
            "The Long Water",
            "<AgeRating>Mature 17+</AgeRating><Genre>Comedy</Genre>",
        ),
        ("Low Tide", "<Genre>Comedy</Genre>"),
    ] {
        comic(&s.at(&format!("{name}/{name} v01.cbz")), said);
    }
    s.scan().await;
    let works = WorkRepository::new(&s.db);
    let mut suited = Vec::new();
    for on in works.shelf().await.unwrap() {
        let work = works.work(on.work).await.unwrap().unwrap();
        let family = work.genres.iter().filter(|g| *g == "Family").count();
        assert!(family <= 1, "{:?}", work.genres);
        if sinephile_works::browse::suits_children(&work.genres) {
            suited.push(work.title);
        }
    }
    suited.sort();
    assert_eq!(suited, ["Harbour Lights", "Night Ferry"]);
}

#[tokio::test]
async fn a_cover_is_made_once_and_forgotten_with_its_file() {
    let s = Shelf::new().await;
    comic(&s.at("Harbour Lights v01.cbz"), "");
    std::fs::write(s.at("Night Ferry v01.cbz"), b"nothing").unwrap();
    s.scan().await;
    let mut files: Vec<PartFile> = WorkRepository::new(&s.db)
        .files()
        .await
        .unwrap()
        .into_iter()
        .map(|(_, _, f)| f)
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let kept = tempfile::tempdir().unwrap();
    let covers = Covers::new(kept.path().join("covers"));
    assert_eq!(covers.kept(&files[0]), None);
    let made = covers.of(&files[0]).unwrap();
    assert_eq!(covers.kept(&files[0]), Some(Some(made)));
    // A broken one is looked at once.
    assert_eq!(covers.of(&files[1]), None);
    assert_eq!(covers.kept(&files[1]), Some(None));
    assert_eq!(covers.sweep(&files[..1]), 1);
    assert_eq!(covers.kept(&files[1]), None);
    assert!(covers.kept(&files[0]).is_some());
}
