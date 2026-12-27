//! Which of a book's files are pages, in what order, and where its chapters begin.

use std::cmp::Ordering;

const PICTURES: &[&str] = &[
    "jpg", "jpeg", "jpe", "jfif", "png", "webp", "gif", "bmp", "avif",
];

fn extension(name: &str) -> String {
    let last = name.rsplit('/').next().unwrap_or(name);
    last.rsplit_once('.')
        .map_or(String::new(), |(_, e)| e.to_ascii_lowercase())
}

/// A picture that is a page: not what macOS, Windows or an archiver left beside it.
pub fn is_page(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name);
    PICTURES.contains(&extension(name).as_str())
        && !last.starts_with('.')
        && !name
            .split('/')
            .any(|folder| folder.eq_ignore_ascii_case("__MACOSX"))
}

/// A page, or something that says what the book is.
pub fn worth_keeping(name: &str) -> bool {
    is_page(name) || is_info(name)
}

/// `ComicInfo.xml`, wherever it lies.
pub fn is_info(name: &str) -> bool {
    name.rsplit('/')
        .next()
        .is_some_and(|last| last.eq_ignore_ascii_case("ComicInfo.xml"))
}

/// The order people mean by numbers in names: `2` before `10`, and `page 9` before `page 10`. Folders go before the files
/// beside them only as their names say.
pub fn in_order(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.split('/').peekable(), b.split('/').peekable());
    loop {
        match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                // Without its extension, `page 1` comes before `page 1a`.
                let x = if a.peek().is_none() { stem(x) } else { x };
                let y = if b.peek().is_none() { stem(y) } else { y };
                match natural(x, y) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
        }
    }
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    // Two names that differ only in how a number is written (`01`, `1`) are told apart last.
    let mut zeros = Ordering::Equal;
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return zeros,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |c: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(d) = c.next_if(char::is_ascii_digit) {
                        digits.push(d);
                    }
                    digits
                };
                let (x, y) = (number(&mut a), number(&mut b));
                let (p, q) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                match p.len().cmp(&q.len()).then_with(|| p.cmp(q)) {
                    Ordering::Equal => zeros = zeros.then(x.len().cmp(&y.len())),
                    other => return other,
                }
            }
            (Some(x), Some(y)) => {
                let fold = |c: char| c.to_lowercase().next().unwrap_or(c);
                match fold(x).cmp(&fold(y)) {
                    Ordering::Equal => {
                        a.next();
                        b.next();
                    }
                    other => return other,
                }
            }
        }
    }
}

/// A place in a book worth going to: a chapter, and the page it begins on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub title: String,
    pub page: usize,
}

/// The chapters of a book whose pages are in folders, one a chapter. One folder holding everything is only how it was
/// packed, and folders that go back and forth are not chapters.
pub fn chapters<'a>(pages: impl Iterator<Item = &'a str>) -> Vec<Mark> {
    let mut marks: Vec<Mark> = Vec::new();
    for (page, name) in pages.enumerate() {
        let folder = name.rsplit_once('/').map_or("", |(dir, _)| dir);
        let title = folder.rsplit('/').next().unwrap_or("").trim();
        if marks.last().is_none_or(|m| m.title != title) {
            marks.push(Mark {
                title: title.to_owned(),
                page,
            });
        }
    }
    let mut seen: Vec<&str> = marks.iter().map(|m| m.title.as_str()).collect();
    seen.sort_unstable();
    seen.dedup();
    if marks.len() < 2 || seen.len() < marks.len() {
        return Vec::new();
    }
    marks.retain(|m| !m.title.is_empty());
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_in_the_order_their_numbers_mean() {
        let mut names = [
            "ch 10/1.jpg",
            "ch 2/10.jpg",
            "ch 2/9.jpg",
            "ch 2/09a.jpg",
            "ch 2/100.jpg",
            "Ch 1/2.jpg",
            "ch 1/1.jpg",
            "cover.jpg",
        ];
        names.sort_by(|a, b| in_order(a, b));
        assert_eq!(
            names,
            [
                "ch 1/1.jpg",
                "Ch 1/2.jpg",
                "ch 2/9.jpg",
                "ch 2/09a.jpg",
                "ch 2/10.jpg",
                "ch 2/100.jpg",
                "ch 10/1.jpg",
                "cover.jpg"
            ]
        );
        // A number longer than any integer is still a number.
        assert_eq!(
            in_order("99999999999999999999998.jpg", "99999999999999999999999.jpg"),
            Ordering::Less
        );
        assert_eq!(in_order("01.jpg", "1.jpg"), Ordering::Greater);
        assert_eq!(in_order("001.jpg", "01.jpg"), Ordering::Greater);
        assert_eq!(in_order("page 1.jpg", "page 1a.jpg"), Ordering::Less);
        assert_eq!(in_order("page 1.jpg", "page 1 b.jpg"), Ordering::Less);
        assert_eq!(in_order("page 1 b.jpg", "page 1.jpg"), Ordering::Greater);
    }

    #[test]
    fn what_an_archiver_leaves_is_no_page() {
        for page in ["01.jpg", "a/b/C.PNG", "x.jpeg", "cover.webp", "1.avif"] {
            assert!(is_page(page), "{page}");
        }
        for not in [
            "__MACOSX/01.jpg",
            "a/._01.jpg",
            ".hidden.png",
            "Thumbs.db",
            "readme.txt",
            "jpg",
            "a.b/jpg",
            "credits.nfo",
            "",
        ] {
            assert!(!is_page(not), "{not}");
        }
        assert!(is_info("ComicInfo.xml") && is_info("vol 1/comicinfo.XML") && !is_info("info.xml"));
    }

    #[test]
    fn folders_are_chapters_when_there_is_more_than_one_and_they_do_not_interleave() {
        let of = |names: &[&str]| {
            chapters(names.iter().copied())
                .iter()
                .map(|m| (m.title.clone(), m.page))
                .collect::<Vec<_>>()
        };
        assert_eq!(of(&["Book/1.jpg", "Book/2.jpg"]), []);
        assert_eq!(
            of(&[
                "cover.jpg",
                "v1/Chapter 1/1.jpg",
                "v1/Chapter 1/2.jpg",
                "v1/Chapter 2/1.jpg"
            ]),
            [("Chapter 1".into(), 1), ("Chapter 2".into(), 3)]
        );
        assert_eq!(of(&["a/1.jpg", "b/2.jpg", "a/3.jpg"]), []);
        assert_eq!(of(&["1.jpg", "2.jpg"]), []);
        assert_eq!(of(&[]), []);
    }
}
