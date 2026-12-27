//! A chapter from an add-on, from the question to the open book (Phase 26): a real server on this PC speaking the
//! protocol, the real client, and the real reader opening what came.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use sinephile_downloads::chapters::{ask, bring, client, sweep, Coming, Told, Trouble};
use sinephile_library::books;
use sinephile_metadata_api::HttpTransport;
use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::{NewWork, Numbers, ProfileRepository, WorkRepository};
use sinephile_persistence::Db;
use sinephile_reading::Book;
use sinephile_sources::backends::addon::AddonBackend;
use sinephile_sources::parts::{language, of, together, Offered};
use sinephile_sources::resolver::Entry;
use sinephile_sources::Resolver;
use source_protocol::Manifest;

type Answers = Arc<Mutex<HashMap<String, (u16, Vec<u8>)>>>;

/// A server that has what it is given, counts what it is asked for, and keeps what was said to it.
struct Server {
    base: String,
    answers: Answers,
    asked: Arc<AtomicUsize>,
    said: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = Self {
            base,
            answers: Answers::default(),
            asked: Arc::default(),
            said: Arc::default(),
        };
        let (answers, asked, said) = (
            server.answers.clone(),
            server.asked.clone(),
            server.said.clone(),
        );
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (answers, asked, said) = (answers.clone(), asked.clone(), said.clone());
                std::thread::spawn(move || answer(stream, &answers, &asked, &said));
            }
        });
        server
    }

    fn has(&self, path: &str, body: impl Into<Vec<u8>>) -> String {
        self.answers(path, 200, body)
    }

    fn answers(&self, path: &str, status: u16, body: impl Into<Vec<u8>>) -> String {
        let mut answers = self.answers.lock().unwrap();
        answers.insert(path.into(), (status, body.into()));
        format!("{}{path}", self.base)
    }

    fn resolver(&self) -> Resolver {
        let json = serde_json::json!({
            "protocol": 1, "id": "com.example.reading", "name": "Reading", "version": "1",
            "media": ["chapter"], "transports": ["http"],
            "endpoints": { "find": format!("{}/find", self.base), "resolve": format!("{}/resolve", self.base) }
        });
        let address = url::Url::parse(&format!("{}/manifest.json", self.base)).unwrap();
        let manifest = Manifest::parse(json.to_string().as_bytes(), &address).unwrap();
        let http = Arc::new(HttpTransport::untrusted());
        Resolver::new(vec![Entry::new(Arc::new(AddonBackend::new(
            manifest, http,
        )))])
    }
}

fn answer(
    mut stream: TcpStream,
    answers: &Answers,
    asked: &AtomicUsize,
    said: &Mutex<Vec<String>>,
) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let path = line.split(' ').nth(1).unwrap_or("/").to_string();
    let mut length = 0;
    loop {
        let mut h = String::new();
        reader.read_line(&mut h).unwrap();
        if h.trim().is_empty() {
            break;
        }
        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    let _ = reader.read_exact(&mut body);
    if length > 0 {
        said.lock().unwrap().push(String::from_utf8(body).unwrap());
    }
    asked.fetch_add(1, Ordering::SeqCst);
    let (status, body) = answers
        .lock()
        .unwrap()
        .get(&path)
        .cloned()
        .unwrap_or((404, Vec::new()));
    let head = format!(
        "HTTP/1.1 {status} x\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
}

fn png(width: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::GrayImage::new(width, 60)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

async fn a_work(db: &Db) -> i64 {
    let work = NewWork {
        year: Some(1988),
        anilist: Some(77),
        ..NewWork::named(Form::Manga, "Harbour Lights")
    };
    WorkRepository::new(db).add(&[work]).await.unwrap()[0]
}

async fn asked(db: &Db, resolver: &Resolver, work: i64) -> Told {
    let work = WorkRepository::new(db).work(work).await.unwrap().unwrap();
    ask(db, resolver, &work).await.unwrap()
}

const FOUND: &str = r#"{"candidates":[
    {"key":"one","title":"The Ferry","transport":"http","volume":1,"chapter":1,"languages":["en"]},
    {"key":"two","title":"The Pier","transport":"http","chapter":2,"languages":["en"]},
    {"key":"zwei","title":"Der Pier","transport":"http","chapter":2,"languages":["de"]}
]}"#;

/// The part made for what was offered, as it is when somebody opens it.
async fn part_for(db: &Db, work: i64, offer: &Offered) -> i64 {
    let works = WorkRepository::new(db);
    works.part(work, offer.numbers, &offer.name).await.unwrap()
}

async fn fetch(
    db: &Db,
    server: &Server,
    offer: &Offered,
    part: i64,
    dir: &Path,
) -> Result<std::path::PathBuf, Trouble> {
    let scratch = dir.join("scratch");
    let resolver = server.resolver();
    bring(
        db,
        &resolver,
        &client(),
        (offer, part),
        (&dir.join("kept"), &scratch),
        &|_| (),
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chapter_given_as_pages_is_a_book_on_the_shelf() {
    let (dir, db, server) = (
        tempfile::tempdir().unwrap(),
        Db::in_memory().await.unwrap(),
        Server::new(),
    );
    let work = a_work(&db).await;
    server.has("/find", FOUND);
    let urls: Vec<String> = (1..=9)
        .map(|n| server.has(&format!("/{n}.png"), png(n)))
        .collect();
    let stream = serde_json::json!({ "stream": { "kind": "pages", "urls": urls } });
    server.has("/resolve", stream.to_string());

    let found = asked(&db, &server.resolver(), work).await.offered;
    // It was asked by the work's name, year and number, and told what kind of thing it is.
    let question: serde_json::Value =
        serde_json::from_str(&server.said.lock().unwrap()[0]).unwrap();
    assert_eq!(
        (
            &question["kind"],
            &question["title"],
            &question["form"],
            &question["ids"]["anilist"]
        ),
        (
            &"chapter".into(),
            &"Harbour Lights".into(),
            &"manga".into(),
            &77.into()
        )
    );

    let list = together(Vec::new(), &found, language(&found, None).as_deref());
    let names: Vec<&str> = list.iter().map(|t| t.part.name.as_str()).collect();
    assert_eq!(names, ["Chapter 1: The Ferry", "Chapter 2: The Pier"]);

    let offer = list[1].offered.clone().unwrap();
    let part = part_for(&db, work, &offer).await;
    let told: Mutex<Vec<Coming>> = Mutex::default();
    let (kept, scratch) = (dir.path().join("kept"), dir.path().join("scratch"));
    let coming = |c| told.lock().unwrap().push(c);
    let path = bring(
        &db,
        &server.resolver(),
        &client(),
        (&offer, part),
        (&kept, &scratch),
        &coming,
    )
    .await
    .unwrap();

    // Its pages are in the order they were given, though four are asked for at once.
    let Ok(Book::Pictures(book)) = sinephile_reading::open(&path, &scratch) else {
        panic!("it opens")
    };
    let widths: Vec<u32> = (0..book.len())
        .map(|p| book.shape(p).flatten().unwrap().width)
        .collect();
    assert_eq!(widths, (1..=9).collect::<Vec<_>>());
    let told = told.into_inner().unwrap();
    assert_eq!(told.first().map(|c| (c.done, c.of)), Some((0, Some(9))));
    assert!(told.iter().any(|c| c.done == 9 && c.pages));

    // And it is a part of the work like any other, with a file that is here.
    let me = ProfileRepository::new(&db).ensure_default().await.unwrap();
    let parts = WorkRepository::new(&db).parts(me, work).await.unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(
        parts[0].file.as_ref().map(|f| Path::new(&f.path)),
        Some(path.as_path())
    );
    // Asked again, the same part is the one it is offered as.
    assert_eq!(
        of(&found, &parts[0], Some("en")).map(|o| o.name.as_str()),
        Some("Chapter 2: The Pier")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_volume_given_as_a_file_is_called_by_what_is_in_it() {
    let (dir, db, server) = (
        tempfile::tempdir().unwrap(),
        Db::in_memory().await.unwrap(),
        Server::new(),
    );
    let work = a_work(&db).await;
    server.has("/find", FOUND);
    let source = dir.path().join("source.cbz");
    let mut pack = sinephile_reading::pack::Pack::new(&source).unwrap();
    pack.add(&png(5)).unwrap();
    pack.finish().unwrap();
    let url = server.has("/get.php", std::fs::read(&source).unwrap());
    server.has(
        "/resolve",
        serde_json::json!({ "stream": { "kind": "http", "url": url } }).to_string(),
    );
    let found = asked(&db, &server.resolver(), work).await.offered;
    let part = part_for(&db, work, &found[0]).await;
    let path = fetch(&db, &server, &found[0], part, dir.path())
        .await
        .unwrap();
    assert_eq!(path.extension().unwrap(), "cbz");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_does_not_come_is_said_and_leaves_nothing_behind() {
    let (dir, db, server) = (
        tempfile::tempdir().unwrap(),
        Db::in_memory().await.unwrap(),
        Server::new(),
    );
    let work = a_work(&db).await;
    server.has("/find", FOUND);
    let found = asked(&db, &server.resolver(), work).await.offered;
    let part = part_for(&db, work, &found[0]).await;
    let (good, lost) = (
        server.has("/1.png", png(3)),
        server.answers("/2.png", 403, ""),
    );
    let (busy, web) = (
        server.answers("/3.png", 503, ""),
        server.has("/4.png", "<html>"),
    );
    let pages = |urls: &[&String]| {
        serde_json::json!({ "stream": { "kind": "pages", "urls": urls } }).to_string()
    };
    let file =
        |url: &str| serde_json::json!({ "stream": { "kind": "http", "url": url } }).to_string();
    let torrent = serde_json::json!({
        "stream": { "kind": "torrent", "info_hash": "a".repeat(40) }
    });
    let cases = [
        (
            pages(&[&good, &lost]),
            "Page 2 of 2 did not come: the server answered 403",
        ),
        (
            pages(&[&busy]),
            "Page 1 of 1 did not come: the server answered 503",
        ),
        (
            pages(&[&good, &good, &web]),
            "Page 3 of 3 did not come: what came is not a picture",
        ),
        (
            file(&web),
            "What came is not something to read. This file is not a book the app can read.",
        ),
        (file(&lost), "It did not come: the server answered 403"),
        (
            torrent.to_string(),
            "The source answered with a torrent, and a chapter is only read from the web.",
        ),
    ];
    for (stream, said) in cases {
        server.has("/resolve", stream);
        let e = fetch(&db, &server, &found[0], part, dir.path())
            .await
            .unwrap_err();
        assert_eq!(e.to_string(), said);
        let left = std::fs::read_dir(dir.path().join("kept")).unwrap().count();
        assert_eq!(left, 0, "after: {said}");
    }
    // Refused is asked for once, and busy three times.
    server.asked.store(0, Ordering::SeqCst);
    server.has("/resolve", pages(&[&lost]));
    fetch(&db, &server, &found[0], part, dir.path())
        .await
        .unwrap_err();
    assert_eq!(server.asked.swap(0, Ordering::SeqCst), 2);
    server.has("/resolve", pages(&[&busy]));
    fetch(&db, &server, &found[0], part, dir.path())
        .await
        .unwrap_err();
    assert_eq!(server.asked.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn a_source_that_does_not_answer_is_named_and_one_for_films_is_not_asked() {
    let (db, server) = (Db::in_memory().await.unwrap(), Server::new());
    let work = a_work(&db).await;
    let nobody = Resolver::new(Vec::new());
    assert_eq!(asked(&db, &nobody, work).await, Told::default());
    server.answers("/find", 500, "");
    let told = asked(&db, &server.resolver(), work).await;
    assert_eq!((told.asked, told.offered.len()), (1, 0));
    assert_eq!(told.silent, ["addon:com.example.reading"]);
}

#[tokio::test]
async fn what_was_half_fetched_when_the_app_closed_does_not_stay_for_ever() {
    let (dir, db) = (tempfile::tempdir().unwrap(), Db::in_memory().await.unwrap());
    let work = a_work(&db).await;
    let part = WorkRepository::new(&db)
        .part(work, Numbers::default(), "Whole")
        .await
        .unwrap();
    let put = |name: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, vec![0; 100]).unwrap();
        path
    };
    let kept = put(&format!("Whole [{part}].cbz"));
    books::keep(&db, &kept, part).await.unwrap();
    let (half, unknown) = (put("7.part"), put("Gone [9].cbz"));
    let hour = std::time::Duration::from_secs(3600);
    // One written a moment ago is still coming.
    assert_eq!(sweep(&db, dir.path(), hour).await.unwrap(), 0);
    assert_eq!(
        sweep(&db, dir.path(), std::time::Duration::ZERO)
            .await
            .unwrap(),
        2
    );
    assert!(kept.exists() && !half.exists() && !unknown.exists());
    // Nothing was ever fetched.
    let none = dir.path().join("none");
    assert_eq!(sweep(&db, &none, hour).await.unwrap(), 0);
}

#[tokio::test]
async fn the_chapters_least_recently_read_go_first_and_where_somebody_was_stays() {
    let (dir, db) = (tempfile::tempdir().unwrap(), Db::in_memory().await.unwrap());
    let work = a_work(&db).await;
    let me = ProfileRepository::new(&db).ensure_default().await.unwrap();
    let works = WorkRepository::new(&db);
    let mut parts = Vec::new();
    for n in 1..=4 {
        let numbers = Numbers {
            volume: None,
            chapter: Some(f64::from(n)),
        };
        let part = works
            .part(work, numbers, &format!("Chapter {n}"))
            .await
            .unwrap();
        let path = dir.path().join(format!("{n}.cbz"));
        std::fs::write(&path, vec![0; 100]).unwrap();
        // All made long ago, the first first.
        let made = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + n as u64);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(made)
            .unwrap();
        books::keep(&db, &path, part).await.unwrap();
        parts.push(part);
    }
    // The first was read just now, so the second is the one least recently read.
    sinephile_library::reading::keep_place(&db, me, parts[0], 5, 9)
        .await
        .unwrap();
    let here = || async {
        let parts = works.parts(me, work).await.unwrap();
        parts.iter().map(|p| p.file.is_some()).collect::<Vec<_>>()
    };
    assert_eq!(books::trim(&db, 400, Some(parts[3])).await.unwrap(), 0);
    assert_eq!(books::trim(&db, 300, Some(parts[3])).await.unwrap(), 1);
    assert_eq!(here().await, [true, false, true, true]);
    assert_eq!(books::trim(&db, 0, Some(parts[3])).await.unwrap(), 2);
    assert_eq!(here().await, [false, false, false, true]);
    assert!(!dir.path().join("1.cbz").exists() && dir.path().join("4.cbz").exists());
    let parts = works.parts(me, work).await.unwrap();
    assert_eq!(parts[0].place.as_ref().map(|p| p.at), Some(5));
    // One somebody deleted is not here either.
    std::fs::remove_file(dir.path().join("4.cbz")).unwrap();
    assert_eq!(books::trim(&db, 400, None).await.unwrap(), 1);
    assert_eq!(here().await, [false; 4]);
}
