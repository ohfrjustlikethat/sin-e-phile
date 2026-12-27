//! Every kind of file a book comes in, opened (Phase 26 E1, E6): whole, damaged, locked, misnamed and hostile.

mod made;

use std::sync::Arc;
use std::time::{Duration, Instant};

use made::*;
use rars::ArchiveVersion;
use sinephile_reading::desk::Desk;
use sinephile_reading::info::{Direction, Role};
use sinephile_reading::words::WordBook;
use sinephile_reading::{open, Book, PageError, PictureBook, Refusal};

fn pictures(name: &str, bytes: &[u8]) -> PictureBook {
    let dir = tempfile::tempdir().unwrap();
    match open(&put(dir.path(), name, bytes), &dir.keep().join("scratch")) {
        Ok(Book::Pictures(b)) => b,
        Ok(Book::Words(_)) => panic!("{name}: words"),
        Err(e) => panic!("{name}: {e:?}"),
    }
}

fn read(name: &str, bytes: &[u8]) -> WordBook {
    let dir = tempfile::tempdir().unwrap();
    match open(&put(dir.path(), name, bytes), dir.path()) {
        Ok(Book::Words(b)) => b,
        Ok(Book::Pictures(_)) => panic!("{name}: pictures"),
        Err(e) => panic!("{name}: {e:?}"),
    }
}

fn refused(name: &str, bytes: &[u8]) -> Refusal {
    let dir = tempfile::tempdir().unwrap();
    match open(&put(dir.path(), name, bytes), &dir.path().join("scratch")) {
        Ok(_) => panic!("{name}: opened"),
        Err(e) => e,
    }
}

/// The widths of its pages, which say which each is.
fn widths(book: &PictureBook) -> Vec<u32> {
    (0..book.len())
        .map(|i| {
            image::load_from_memory(&book.page(i, None).unwrap().bytes)
                .unwrap()
                .width()
                - 40
        })
        .collect()
}

#[test]
fn a_comic_in_every_archive_has_its_pages_in_order() {
    let twelve: Vec<u32> = (1..=12).collect();
    for (name, bytes) in [
        ("a.cbz", zip(&comic())),
        ("a.cb7", seven_zip(&comic(), None)),
        (
            "a.cbr",
            rar(&comic(), ArchiveVersion::Rar50, false, None, false),
        ),
        (
            "solid.cbr",
            rar(&comic(), ArchiveVersion::Rar50, true, None, false),
        ),
        (
            "old.cbr",
            rar(&comic(), ArchiveVersion::Rar29, true, None, false),
        ),
        (
            "older.cbr",
            rar(&comic(), ArchiveVersion::Rar20, false, None, false),
        ),
        // Named as another kind, as half of them are.
        ("really a zip.cbr", zip(&comic())),
        (
            "really a rar.cbz",
            rar(&comic(), ArchiveVersion::Rar50, false, None, false),
        ),
    ] {
        let book = pictures(name, &bytes);
        assert_eq!(widths(&book), twelve, "{name}");
        assert_eq!(
            book.shape(4).flatten().map(|s| (s.mime, s.width, s.height)),
            Some(("image/png", 45, 60)),
            "{name}"
        );
        assert_eq!(book.info.series.as_deref(), Some("Some Comic"), "{name}");
        assert_eq!(book.info.direction, Some(Direction::RightToLeft), "{name}");
        assert_eq!(book.page(12, None), Err(PageError::None), "{name}");
    }
}

#[test]
fn a_folder_of_pictures_is_a_book() {
    let dir = tempfile::tempdir().unwrap();
    for (chapter, n) in [
        ("Chapter 2", 3),
        ("Chapter 2", 4),
        ("Chapter 1", 1),
        ("Chapter 1", 2),
        ("Chapter 10", 5),
    ] {
        std::fs::create_dir_all(dir.path().join(chapter)).unwrap();
        put(&dir.path().join(chapter), &format!("{n}.png"), &page(n));
    }
    let Ok(Book::Pictures(book)) = open(dir.path(), dir.path()) else {
        panic!("not opened")
    };
    assert_eq!(widths(&book), [1, 2, 3, 4, 5]);
    let marks: Vec<_> = book
        .marks
        .iter()
        .map(|m| (m.title.as_str(), m.page))
        .collect();
    assert_eq!(
        marks,
        [("Chapter 1", 0), ("Chapter 2", 2), ("Chapter 10", 4)]
    );
    let empty = tempfile::tempdir().unwrap();
    assert!(matches!(
        open(empty.path(), empty.path()),
        Err(Refusal::Empty)
    ));
}

#[test]
fn a_strip_is_told_from_pages_by_most_of_its_pictures() {
    let of = |tall: &[u32]| {
        let files = tall.iter().enumerate().map(|(i, tall)| {
            let mut out = std::io::Cursor::new(Vec::new());
            image::GrayImage::new(100, *tall)
                .write_to(&mut out, image::ImageFormat::Png)
                .unwrap();
            (format!("{i:02}.png"), out.into_inner())
        });
        pictures("strip.cbz", &zip(&files.collect())).is_strip()
    };
    assert!(of(&[900, 900, 900]));
    // Its first is a title and its last what was left over.
    assert!(of(&[140, 900, 221, 900, 60]));
    assert!(!of(&[150, 150, 150]));
    assert!(!of(&[220, 220]));
    assert!(!of(&[150, 900]));
    // One long picture far into a book of pages is a fold-out.
    let mut late = vec![150; 12];
    late.extend([900; 20]);
    assert!(!of(&late));
}

#[test]
fn a_pdf_is_drawn_as_wide_as_it_is_shown() {
    let book = pictures("a.pdf", &pdf(&[(612, 792), (792, 612)]));
    assert_eq!(book.len(), 2);
    assert!(book.is_drawn());
    let shape = |i| {
        book.shape(i)
            .flatten()
            .map(|s| (s.width, s.height))
            .unwrap()
    };
    // In 96ths of an inch, where the file counts in 72nds.
    assert_eq!((shape(0), shape(1)), ((816, 1056), (1056, 816)));
    let drawn = image::load_from_memory(&book.page(0, Some(1000)).unwrap().bytes).unwrap();
    assert_eq!((drawn.width(), drawn.height()), (1000, 1294));
    // However far it is zoomed, not without end.
    let most = image::load_from_memory(&book.page(1, Some(100_000)).unwrap().bytes).unwrap();
    assert_eq!(most.width(), 6000);
    assert_eq!(
        refused("cut.pdf", &pdf(&[(612, 792)])[..120]),
        Refusal::Damaged
    );
}

fn check_words(book: &WordBook, name: &str) {
    assert_eq!(book.parts.len(), 2, "{name}");
    assert_eq!(book.info.year, Some(1987), "{name}");
    assert_eq!(book.info.language.as_deref(), Some("en"), "{name}");
    assert_eq!(
        book.info.people[0],
        (Role::Writer, "Ada Writer".into()),
        "{name}"
    );
    let one = &book.parts[0].html;
    assert!(one.contains("They set"), "{name}: {one}");
    assert!(one.contains(r#"<img src="picture:0""#), "{name}: {one}");
    assert!(
        !one.contains("script") && !one.contains("alert") && !one.contains("http"),
        "{name}: {one}"
    );
    assert!(one.contains("data-to=\"1"), "{name}: {one}");
    assert_eq!(book.picture(0).unwrap(), page(7), "{name}");
    assert_eq!(book.picture(1), Err(PageError::None), "{name}");
    let last = book.chapters.last().unwrap();
    assert_eq!(
        (last.title.as_str(), last.at, last.part),
        ("Two", book.parts[1].start, 1),
        "{name}"
    );
    assert_eq!(
        book.chars,
        book.parts[1].start + book.parts[1].chars,
        "{name}"
    );
}

#[test]
fn a_book_of_words_in_every_kind() {
    let book = read("a.epub", &zip(&epub()));
    check_words(&book, "epub");
    assert_eq!(book.info.title.as_deref(), Some("The Long Way & Back"));
    assert_eq!(book.info.series.as_deref(), Some("The Ways"));
    assert_eq!(book.info.volume, Some(2.0));
    assert_eq!(book.info.people[1], (Role::Artist, "Bo Painter".into()));
    assert_eq!(book.info.summary.as_deref(), Some("Two friends."));
    assert_eq!(book.cover.as_deref(), Some("OEBPS/img/cover one.png"));
    let chapters: Vec<_> = book
        .chapters
        .iter()
        .map(|c| (c.title.as_str(), c.deep))
        .collect();
    assert_eq!(chapters, [("One", 0), ("Later that day", 1), ("Two", 0)]);
    // "One" and "They set out." come before it.
    assert_eq!(book.chapters[1].at, "OneThey set out.".len());

    let book = read("a.mobi", &mobi6(0));
    check_words(&book, "mobi");
    assert_eq!(book.info.title.as_deref(), Some("The Long Way"));
    let book = read("a.azw3", &azw3());
    check_words(&book, "azw3");
    assert!(
        book.parts[0].html.contains("data-s"),
        "its styles are read: {}",
        book.parts[0].html
    );
}

#[test]
fn a_kindle_book_is_the_same_however_it_is_packed() {
    let plain = read("a.mobi", &mobi6(0));
    for packed in [Packed::Palm, Packed::Huff] {
        let bytes = mobi6_as(0, packed);
        let book = read("a.mobi", &bytes);
        check_words(&book, &format!("{packed:?}"));
        for (a, b) in book.parts.iter().zip(&plain.parts) {
            assert_eq!(a.html, b.html, "{packed:?}");
        }
        assert!(book.parts[1]
            .html
            .contains("to the caf\u{e9}, the caf\u{e9}."));
    }
}

#[test]
fn a_comic_bound_as_a_book_is_a_comic() {
    let pages: String = (0..6)
        .map(|i| {
            format!(r#"<item id="p{i}" href="{i}.xhtml" media-type="application/xhtml+xml"/>"#)
        })
        .collect();
    let spine: String = (0..6)
        .map(|i| format!(r#"<itemref idref="p{i}"/>"#))
        .collect();
    let mut files = with(
        epub(),
        "OEBPS/book.opf",
        &format!(
            r#"<package><metadata><dc:title>Bound</dc:title></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>{pages}</manifest><spine page-progression-direction="rtl">{spine}</spine></package>"#
        ),
    );
    for i in 0..6 {
        files = with(
            files,
            &format!("OEBPS/{i}.xhtml"),
            &format!(r#"<html><body><div><img src="img/{i}.png"/></div></body></html>"#),
        );
        files.push((format!("OEBPS/img/{i}.png"), page(i + 1)));
    }
    files = with(
        files,
        "OEBPS/nav.xhtml",
        r##"<html xmlns:epub="urn:ops"><body><nav epub:type="toc"><ol><li><a href="0.xhtml">One</a></li><li><a href="3.xhtml#top">Two</a></li><li><a href="3.xhtml">Two, again</a></li><li><a href="gone.xhtml">Gone</a></li></ol></nav></body></html>"##,
    );
    let book = pictures("bound.epub", &zip(&files));
    assert_eq!(widths(&book), [1, 2, 3, 4, 5, 6]);
    assert_eq!(book.info.direction, Some(Direction::RightToLeft));
    let marks: Vec<_> = book
        .marks
        .iter()
        .map(|m| (m.title.as_str(), m.page))
        .collect();
    assert_eq!(marks, [("One", 0), ("Two", 3)]);
}

#[test]
fn an_older_epub_says_its_contents_in_its_own_way() {
    let package = OPF
        .replace(r#"properties="nav""#, "")
        .replace("nav.xhtml", "book.ncx")
        .replace(r#"<itemref idref="nav" linear="no"/>"#, "")
        .replace("<spine>", r#"<spine toc="nav">"#);
    let ncx = r##"<ncx><head/><docTitle><text>The Long Way</text></docTitle>
        <pageList><pageTarget><navLabel><text>1</text></navLabel><content src="text/one.xhtml"/></pageTarget></pageList>
        <navMap><navPoint><navLabel><text>One</text></navLabel><content src="text/one.xhtml"/>
        <navPoint><navLabel><text>Later &amp; later</text></navLabel><content src="text/one.xhtml#later"/></navPoint></navPoint>
        <navPoint><navLabel><text>Two</text></navLabel><content src="text/two.xhtml"/></navPoint></navMap></ncx>"##;
    let files = with(
        with(epub(), "OEBPS/book.opf", &package),
        "OEBPS/book.ncx",
        ncx,
    );
    let book = read("a.epub", &zip(&files));
    check_words(&book, "epub 2");
    let chapters: Vec<_> = book
        .chapters
        .iter()
        .map(|c| (c.title.as_str(), c.deep, c.part))
        .collect();
    assert_eq!(
        chapters,
        [("One", 0, 0), ("Later & later", 1, 0), ("Two", 0, 1)]
    );
}

#[test]
fn a_comics_own_bookmarks_are_its_chapters() {
    let files = with(
        comic(),
        "ComicInfo.xml",
        r#"<ComicInfo><Pages><Page Image="0" Bookmark="Low Water"/><Page Image="7" Bookmark="High Water"/><Page Image="12" Bookmark="A page that was cut"/></Pages></ComicInfo>"#,
    );
    let book = pictures("a.cbz", &zip(&files));
    let marks: Vec<_> = book
        .marks
        .iter()
        .map(|m| (m.title.as_str(), m.page))
        .collect();
    assert_eq!(marks, [("Low Water", 0), ("High Water", 7)]);
}

#[test]
fn what_a_book_leaves_empty_is_not_said() {
    let bare = r#"<package><metadata><dc:title></dc:title><dc:language> </dc:language><dc:creator/><dc:date>unknown</dc:date></metadata><manifest><item id="a" href="text/one.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>"#;
    let book = read("a.epub", &zip(&with(epub(), "OEBPS/book.opf", bare)));
    assert_eq!(book.info.title, None);
    assert_eq!(book.info.language, None);
    assert_eq!(book.info.year, None);
    assert_eq!(book.info.people, []);
}

#[test]
fn what_is_sold_with_drm_is_refused_and_named() {
    let sold = |name: &str, text: &str| refused("a.epub", &zip(&with(epub(), name, text)));
    assert_eq!(
        sold("META-INF/rights.xml", "<rights/>"),
        Refusal::Drm("Adobe ADEPT")
    );
    assert_eq!(
        sold("META-INF/license.lcpl", "{}"),
        Refusal::Drm("Readium LCP")
    );
    assert_eq!(
        sold("META-INF/sinf.xml", "<sinf/>"),
        Refusal::Drm("Apple FairPlay")
    );
    let encryption = |method: &str| {
        format!(
            r#"<encryption xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:EncryptedData><enc:EncryptionMethod Algorithm="{method}"/></enc:EncryptedData></encryption>"#
        )
    };
    assert_eq!(
        sold(
            "META-INF/encryption.xml",
            &encryption("http://www.w3.org/2001/04/xmlenc#aes128-cbc")
        ),
        Refusal::Drm("Adobe ADEPT")
    );
    // Scrambled fonts are no DRM.
    let fonts = with(
        epub(),
        "META-INF/encryption.xml",
        &encryption("https://books.example/2008/embedding"),
    );
    check_words(&read("fonts.epub", &zip(&fonts)), "scrambled fonts");
    assert_eq!(refused("a.azw", &mobi6(2)), Refusal::Drm("Amazon Kindle"));
    assert_eq!(refused("a.mobi", &mobi6(1)), Refusal::Drm("Mobipocket"));
}

#[test]
fn what_cannot_be_opened_says_why() {
    let locked = Some("secret");
    assert_eq!(
        refused("a.cbz", &zip_with(&comic(), locked)),
        Refusal::Locked
    );
    assert_eq!(
        refused("a.cb7", &seven_zip(&comic(), locked)),
        Refusal::Locked
    );
    assert_eq!(
        refused(
            "a.cbr",
            &rar(&comic(), ArchiveVersion::Rar50, false, locked, false)
        ),
        Refusal::Locked
    );
    assert_eq!(
        refused(
            "b.cbr",
            &rar(&comic(), ArchiveVersion::Rar50, false, locked, true)
        ),
        Refusal::Locked
    );
    let words = vec![("readme.txt".to_owned(), b"nothing to see".to_vec())];
    for (name, bytes) in [
        ("a.cbz", zip(&words)),
        ("a.cb7", seven_zip(&words, None)),
        (
            "a.cbr",
            rar(&words, ArchiveVersion::Rar50, false, None, false),
        ),
    ] {
        assert_eq!(refused(name, &bytes), Refusal::Empty, "{name}");
    }
    for part in rar_in_parts(&comic()) {
        assert_eq!(refused("a.part1.cbr", &part), Refusal::InParts);
    }
    assert_eq!(refused("a.cbz", b""), Refusal::NotABook);
    assert_eq!(
        refused("a.cbz", b"MZ\x90\x00 this is a program"),
        Refusal::NotABook
    );
    assert_eq!(
        refused(
            "a.epub",
            &zip(&with(epub(), "OEBPS/book.opf", "<package/>"))
        ),
        Refusal::Empty
    );
    let gone = tempfile::tempdir().unwrap();
    assert!(matches!(
        open(&gone.path().join("gone.cbz"), gone.path()),
        Err(Refusal::Gone)
    ));
}

#[test]
fn a_file_cut_short_shows_what_there_is() {
    // Its list of what is in it is at the end, and gone.
    let whole = zip(&comic());
    let book = pictures("cut.cbz", &whole[..whole.len() * 3 / 5]);
    assert!((3..12).contains(&book.len()), "{}", book.len());
    assert!((0..book.len() - 1).all(|i| book.page(i, None).is_ok()));
    let whole = rar(&comic(), ArchiveVersion::Rar50, false, None, false);
    let dir = tempfile::tempdir().unwrap();
    match open(
        &put(dir.path(), "cut.cbr", &whole[..whole.len() * 3 / 5]),
        dir.path(),
    ) {
        Ok(Book::Pictures(book)) => assert!(book.page(0, None).is_ok()),
        Ok(Book::Words(_)) => panic!("words"),
        Err(e) => assert_eq!(e, Refusal::Damaged),
    }
}

#[test]
fn one_damaged_page_does_not_cost_the_others() {
    let mut files = comic();
    let bad = files
        .iter_mut()
        .find(|(n, _)| n.ends_with("page 3.png"))
        .unwrap();
    bad.1 = b"not a picture at all".to_vec();
    for (name, bytes) in [
        ("a.cbz", zip(&files)),
        ("a.cb7", seven_zip(&files, None)),
        (
            "a.cbr",
            rar(&files, ArchiveVersion::Rar50, true, None, false),
        ),
    ] {
        let book = pictures(name, &bytes);
        assert_eq!(book.len(), 12, "{name}");
        assert_eq!(book.page(2, None), Err(PageError::Damaged), "{name}");
        assert_eq!(book.shape(2), Some(None), "{name}");
        assert_eq!(book.name(2), Some("Some Comic 01/page 3.png"), "{name}");
        assert!(
            (0..12)
                .filter(|i| *i != 2)
                .all(|i| book.page(i, None).is_ok()),
            "{name}"
        );
    }
}

#[test]
fn a_bomb_is_not_unpacked() {
    // 300 MB of nothing in one page of a few kilobytes.
    let bomb: Made = vec![
        ("1.png".into(), page(1)),
        ("2.png".into(), vec![0; 300 << 20]),
    ];
    let book = pictures("bomb.cbz", &zip(&bomb));
    assert!(book.page(0, None).is_ok());
    assert_eq!(book.page(1, None), Err(PageError::TooLarge));
}

#[test]
fn nothing_is_left_behind_when_a_book_is_closed() {
    let dir = tempfile::tempdir().unwrap();
    let scratch = dir.path().join("scratch");
    let path = put(
        dir.path(),
        "a.cbr",
        &rar(&comic(), ArchiveVersion::Rar50, true, None, false),
    );
    let Ok(Book::Pictures(book)) = open(&path, &scratch) else {
        panic!("not opened")
    };
    assert!(book.page(11, None).is_ok());
    assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 1);
    drop(book);
    let end = Instant::now() + Duration::from_secs(5);
    while std::fs::read_dir(&scratch).unwrap().count() > 0 {
        assert!(Instant::now() < end, "its unpacked pages are still there");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Bytes changed, taken out and cut off at random: whatever is left is opened or refused, and never hangs or falls over.
#[test]
fn whatever_is_done_to_a_file_it_is_opened_or_refused() {
    let mut seed = 26u64;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below.max(1) as u64) as usize
    };
    let dir = tempfile::tempdir().unwrap();
    let scratch = dir.path().join("scratch");
    let mut opened = 0;
    for (name, whole) in [
        ("a.cbz", zip(&comic())),
        ("a.cb7", seven_zip(&comic(), None)),
        (
            "a.cbr",
            rar(&comic(), ArchiveVersion::Rar50, true, None, false),
        ),
        (
            "old.cbr",
            rar(&comic(), ArchiveVersion::Rar29, false, None, false),
        ),
        ("a.epub", zip(&epub())),
        ("a.mobi", mobi6(0)),
        ("palm.mobi", mobi6_as(0, Packed::Palm)),
        ("huff.mobi", mobi6_as(0, Packed::Huff)),
        ("a.azw3", azw3()),
        ("a.pdf", pdf(&[(612, 792), (300, 300)])),
    ] {
        for round in 0..60 {
            let mut bytes = whole.clone();
            for _ in 0..=random(12) {
                let at = random(bytes.len());
                match random(4) {
                    0 => bytes[at] = random(256) as u8,
                    1 => bytes[at] ^= 1 << random(8),
                    2 => bytes[at] = 0xff,
                    _ => {
                        let end = (at + random(64)).min(bytes.len());
                        bytes.drain(at..end);
                    }
                }
            }
            if round % 5 == 0 {
                bytes.truncate(random(bytes.len()));
            }
            let begun = Instant::now();
            match open(&put(dir.path(), name, &bytes), &scratch) {
                Ok(Book::Pictures(book)) => {
                    opened += 1;
                    for i in 0..book.len() {
                        let _ = (book.shape(i), book.page(i, Some(200)));
                    }
                }
                Ok(Book::Words(book)) => {
                    opened += 1;
                    assert!(book
                        .chapters
                        .iter()
                        .all(|c| c.part < book.parts.len() && c.at <= book.chars));
                    let _ = book.picture(0);
                }
                Err(_) => {}
            }
            assert!(
                begun.elapsed() < Duration::from_secs(20),
                "{name}, round {round}: {:?}",
                begun.elapsed()
            );
        }
    }
    assert!(
        opened > 100,
        "most of what is a little damaged still opens: {opened}"
    );
}

#[test]
fn every_kind_of_book_has_a_cover() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes, wide) in [
        ("a.cbz", zip(&comic()), 41),
        ("a.pdf", pdf(&[(300, 450), (300, 450)]), 480),
        ("a.epub", zip(&epub()), 47),
        ("a.azw3", azw3(), 47),
    ] {
        let book = open(&put(dir.path(), name, &bytes), dir.path()).unwrap();
        let cover = sinephile_reading::cover::cover(&book);
        let width = cover.map_or(0, |c| image::load_from_memory(&c).unwrap().width());
        assert_eq!(width, wide, "{name}");
    }
}

#[test]
fn a_book_left_alone_is_closed_and_opens_again_by_its_number() {
    let dir = tempfile::tempdir().unwrap();
    let desk = Desk::new(dir.path().join("scratch"));
    let path = put(dir.path(), "a.cbz", &zip(&comic()));
    let (number, first) = desk.open(&path).unwrap();
    assert_eq!(desk.open(&path).unwrap().0, number);
    assert!(Arc::ptr_eq(&first, &desk.get(number).unwrap().unwrap()));
    assert_eq!(desk.idle(Duration::from_secs(60)), 0);
    assert_eq!(desk.idle(Duration::ZERO), 1);
    assert_eq!(desk.are_open(), 0);
    let again = desk.get(number).unwrap().unwrap();
    assert!(!Arc::ptr_eq(&first, &again));
    assert!(desk.get(number + 1).is_none());

    // The three last read stay open; the first of four does not.
    let mut numbers = vec![number];
    for n in 1..4 {
        let path = put(dir.path(), &format!("{n}.cbz"), &zip(&comic()));
        numbers.push(desk.open(&path).unwrap().0);
    }
    assert_eq!(desk.are_open(), 3);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(desk.get(number).unwrap().err(), Some(Refusal::Gone));
    assert!(desk.get(numbers[3]).unwrap().is_ok());
}
