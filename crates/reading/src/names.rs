//! What a file's name and folders say of a book: its series, which volume or chapter it is, its year.
//!
//! `Harbour Lights v03 (1988) (Digital).cbz`, `Harbour Lights/Volume 3/Chapter 012.5.cbr`, `Harbour Lights #12`,
//! `港の灯 第3巻.zip`. Films and shows are named by other habits, which `filename-parser` knows.

use filename_parser::{clean_title, comparable};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Named {
    /// The series, or the book's own title when it is one of none.
    pub series: String,
    /// The first and, for several in one, the last.
    pub volume: Option<(f64, f64)>,
    pub chapter: Option<(f64, f64)>,
    /// It is called a chapter, and not an issue or only a number.
    pub says_chapter: bool,
    pub year: Option<i32>,
    /// What stands after the number.
    pub title: Option<String>,
    /// An extra, an annual, a side story: beside the numbering and not in it.
    pub special: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Volume,
    Chapter,
}

/// Words that stand before a number, in the languages books are named in here.
const VOLUME: &[&str] = &[
    "v", "vol", "volume", "vols", "volumes", "tome", "t", "tomo", "band", "bd", "s", "season",
];
const CHAPTER: &[&str] = &[
    "c",
    "ch",
    "chap",
    "chapter",
    "chapters",
    "chapitre",
    "capitulo",
    "capítulo",
    "kapitel",
    "ep",
    "episode",
    "issue",
    "#",
    "no",
    "nr",
];
/// Those of them that mean a chapter and nothing else.
const SAYS_CHAPTER: &[&str] = &[
    "c",
    "ch",
    "chap",
    "chapter",
    "chapters",
    "chapitre",
    "capitulo",
    "capítulo",
    "kapitel",
];
/// And the signs that stand after one.
const VOLUME_AFTER: &[char] = &['巻', '卷', '권'];
const CHAPTER_AFTER: &[char] = &['話', '话', '화', '章', '회', '回'];
const SPECIAL: &[&str] = &[
    "annual",
    "special",
    "specials",
    "omake",
    "extra",
    "extras",
    "oneshot",
    "side story",
    "gaiden",
];

/// `folders` is outermost first, without the library's own folder. `prose` is for a book of words, where a number at
/// the end is part of its title (Fahrenheit 451) and only a number that says what it is counts.
pub fn named(folders: &[String], stem: &str, prose: bool) -> Named {
    let mut found = one(stem, prose);
    // A folder that says nothing but `Volume 3` places the file; the first that says a name is the series.
    for folder in folders.iter().rev() {
        let of = one(folder, true);
        if found.volume.is_none() && of.series.is_empty() {
            found.volume = of.volume;
        }
        if of.series.is_empty() {
            continue;
        }
        if found.series.is_empty() {
            found.series = of.series.clone();
        }
        if comparable(&found.series) == comparable(&of.series) {
            found.year = found.year.or(of.year);
        }
        break;
    }
    found
}

fn one(name: &str, prose: bool) -> Named {
    let mut found = Named::default();
    let open = without_brackets(name, &mut found);
    // Dots stand for spaces in some names, but not inside a number.
    let open = if open.contains(' ') {
        open.replace('_', " ")
    } else {
        spaced(&open)
    };
    let words: Vec<&str> = open.split_whitespace().collect();

    // Where the name ends and the numbers begin.
    let mut cut: Option<usize> = None;
    let mut after = words.len();
    let mut i = 0;
    while i < words.len() {
        if let Some((parts, used)) = marked(&words[i..]) {
            // `Vol` in the middle of a name's words is a word; a marker is followed by its number.
            for (part, span) in parts {
                let place = match part {
                    Part::Volume => &mut found.volume,
                    Part::Chapter => &mut found.chapter,
                };
                place.get_or_insert(span);
            }
            found.says_chapter |= says_chapter(words[i]);
            cut.get_or_insert(i);
            i += used;
            after = i;
            continue;
        }
        i += 1;
    }
    if cut.is_none() && !prose {
        // A bare number, last or before a dash: `Batman 045`, `Harbour Lights 12 - The Ferry`, `003`.
        let bare = (0..words.len()).rev().find(|i| {
            let how_many = *i > 0 && words[i - 1] == "of";
            !how_many
                && whole_number(words[*i]).is_some()
                && words
                    .get(i + 1)
                    .is_none_or(|next| matches!(*next, "-" | "–" | "of"))
        });
        if let Some(i) = bare {
            found.chapter = whole_number(words[i]);
            cut = Some(i);
            after = if words.get(i + 1) == Some(&"of") {
                i + 3
            } else {
                i + 1
            };
        }
    }
    let end = cut.unwrap_or(words.len());
    found.series = clean_title(&words[..end].join(" "));
    let rest = clean_title(
        words
            .get(after..)
            .unwrap_or_default()
            .join(" ")
            .trim_start_matches(['-', '–', ':', ' ']),
    );
    if cut.is_some() && !rest.is_empty() {
        found.title = Some(rest);
    }
    let lower = format!(" {} ", comparable(&open));
    found.special = SPECIAL.iter().any(|s| lower.contains(&format!(" {s} ")));
    if found.special {
        // `Harbour Lights Annual 2` is of Harbour Lights.
        let last = found
            .series
            .rsplit(' ')
            .next()
            .map(comparable)
            .unwrap_or_default();
        if SPECIAL.contains(&last.as_str()) && found.series.contains(' ') {
            found.series = clean_title(
                found
                    .series
                    .rsplit_once(' ')
                    .map_or("", |(series, _)| series),
            );
        }
    }
    found
}

/// The name without what is in brackets, and the year from them.
fn without_brackets(name: &str, found: &mut Named) -> String {
    let mut open = String::with_capacity(name.len());
    let mut inside = String::new();
    let mut deep = 0u32;
    for c in name.chars() {
        match c {
            '(' | '[' | '{' | '【' | '（' => {
                deep += 1;
                inside.clear();
            }
            ')' | ']' | '}' | '】' | '）' if deep > 0 => {
                deep -= 1;
                // `(2012)`, `(2012-2016)`, `(Jan 2012)`.
                let year = inside
                    .split(|c: char| !c.is_ascii_digit())
                    .find(|n| n.len() == 4)
                    .and_then(|n| n.parse().ok());
                found.year = found.year.or(year.filter(|y| (1850..2100).contains(y)));
                open.push(' ');
            }
            c if deep > 0 => inside.push(c),
            c => open.push(c),
        }
    }
    if deep > 0 {
        // One never closed was not a bracket.
        open.push(' ');
        open.push_str(&inside);
    }
    open
}

fn spaced(name: &str) -> String {
    let c: Vec<char> = name.chars().collect();
    (0..c.len())
        .map(|i| {
            let digit =
                |j: Option<usize>| j.and_then(|j| c.get(j)).is_some_and(char::is_ascii_digit);
            match c[i] {
                '_' => ' ',
                '.' if digit(i.checked_sub(1)) && digit(Some(i + 1)) => '.',
                '.' => ' ',
                other => other,
            }
        })
        .collect()
}

type Span = (f64, f64);

/// Numbers that say what they are, from the first of these words on, and how many words they take: `v03c012`, `Vol. 3`,
/// `#12`, `第3巻`.
fn marked(words: &[&str]) -> Option<(Vec<(Part, Span)>, usize)> {
    let word = words[0].to_lowercase();
    if let Some(found) = after_signs(&word) {
        return Some((found, 1));
    }
    let letters = word.trim_end_matches(|c: char| !c.is_alphabetic() && c != '#');
    let part = |w: &str| {
        let w = w.trim_end_matches('.');
        if VOLUME.contains(&w) {
            Some(Part::Volume)
        } else if CHAPTER.contains(&w) {
            Some(Part::Chapter)
        } else {
            None
        }
    };
    // The word and its number apart: `Vol. 3`. A single letter apart from its number is only a letter.
    if letters.len() == word.trim_end_matches('.').len() {
        let next = words.get(1)?;
        let (span, rest) = span(next)?;
        let known = part(&word)?;
        return (rest.is_empty()
            && (word.trim_end_matches('.').chars().count() > 1 || word == "#"))
            .then(|| (vec![(known, span)], 2));
    }
    // Or together, one or more: `v03`, `v03c012`, `vol.3`.
    let mut found = Vec::new();
    let mut rest = word.as_str();
    while !rest.is_empty() {
        let at = rest.find(|c: char| c.is_ascii_digit())?;
        let known = part(&rest[..at])?;
        let (span, after) = span(&rest[at..])?;
        found.push((known, span));
        rest = after;
    }
    (!found.is_empty()).then_some((found, 1))
}

/// `Chapter`, `c012`, `v03c012`, `12話`.
fn says_chapter(word: &str) -> bool {
    let word = word.to_lowercase();
    word.contains(CHAPTER_AFTER)
        || word
            .split(|c: char| !c.is_alphabetic())
            .any(|letters| SAYS_CHAPTER.contains(&letters))
}

/// `第3巻`, `12話`, `3권`: the sign is after the number, and there may be a name before it without a space.
fn after_signs(word: &str) -> Option<Vec<(Part, Span)>> {
    let mut found = Vec::new();
    let mut rest = word;
    while !rest.is_empty() {
        let from = rest.strip_prefix('第').unwrap_or(rest);
        let (span, after) = span(from)?;
        let sign = after.chars().next()?;
        let part = if VOLUME_AFTER.contains(&sign) {
            Part::Volume
        } else if CHAPTER_AFTER.contains(&sign) {
            Part::Chapter
        } else {
            return None;
        };
        found.push((part, span));
        rest = &after[sign.len_utf8()..];
    }
    (!found.is_empty()).then_some(found)
}

/// `12`, `12.5`, `1-3`, `01~04` at the start, and what follows.
fn span(from: &str) -> Option<(Span, &str)> {
    let (first, rest) = figure(from)?;
    if let Some(next) = rest.strip_prefix(['-', '~', '–']) {
        if let Some((last, rest)) = figure(next.trim_start_matches(char::is_alphabetic)) {
            if last > first {
                return Some(((first, last), rest));
            }
        }
    }
    Some(((first, first), rest))
}

fn figure(from: &str) -> Option<(f64, &str)> {
    let whole = from
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(from.len());
    if whole == 0 || whole > 5 {
        return None;
    }
    let tail = &from[whole..];
    let part = tail
        .strip_prefix('.')
        .map(|t| t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len()))
        .filter(|n| (1..=2).contains(n));
    let end = whole + part.map_or(0, |n| n + 1);
    Some((from[..end].parse().ok()?, &from[end..]))
}

fn whole_number(word: &str) -> Option<Span> {
    span(word.trim_start_matches('#'))
        .filter(|(_, rest)| rest.is_empty())
        .map(|(span, _)| span)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(path: &str, prose: bool) -> String {
        let mut parts: Vec<String> = path.split('/').map(str::to_owned).collect();
        let stem = parts.pop().unwrap();
        let n = named(&parts, &stem, prose);
        let of = |tag: &str, s: Option<Span>| match s {
            Some((a, b)) if a == b => format!(" {tag}{a}"),
            Some((a, b)) => format!(" {tag}{a}-{b}"),
            None => String::new(),
        };
        format!(
            "{}{}{}{}{}{}",
            n.series,
            of("v", n.volume),
            of("c", n.chapter),
            n.year.map(|y| format!(" ({y})")).unwrap_or_default(),
            n.title.map(|t| format!(" \"{t}\"")).unwrap_or_default(),
            if n.special { " special" } else { "" }
        )
    }

    #[test]
    fn a_name_says_which_book_it_is() {
        for (path, expected) in [
            (
                "Harbour Lights v03 (1988) (Digital) (Somebody)",
                "Harbour Lights v3 (1988)",
            ),
            ("Harbour Lights Vol. 3 Ch. 12.5", "Harbour Lights v3 c12.5"),
            ("Harbour Lights v03c012", "Harbour Lights v3 c12"),
            ("Harbour_Lights_v03_c012-014", "Harbour Lights v3 c12-14"),
            ("Harbour.Lights.v03.c012.5", "Harbour Lights v3 c12.5"),
            ("Harbour Lights Volume 1-3", "Harbour Lights v1-3"),
            (
                "Harbour Lights - Chapter 012 - The Ferry",
                "Harbour Lights c12 \"The Ferry\"",
            ),
            (
                "[Somebody] Harbour Lights - c012 [1080p]",
                "Harbour Lights c12",
            ),
            ("Harbour Lights #12", "Harbour Lights c12"),
            ("Harbour Lights # 12", "Harbour Lights c12"),
            (
                "Harbour Lights 012 (2014) (Digital)",
                "Harbour Lights c12 (2014)",
            ),
            (
                "Harbour Lights 03 (of 06) (2014)",
                "Harbour Lights c3 (2014)",
            ),
            ("Harbour Lights 03 of 06", "Harbour Lights c3"),
            (
                "Harbour Lights 12 - The Ferry",
                "Harbour Lights c12 \"The Ferry\"",
            ),
            (
                "Harbour Lights T02 - La Brume",
                "Harbour Lights v2 \"La Brume\"",
            ),
            (
                "Harbour Lights Annual 2 (2015)",
                "Harbour Lights c2 (2015) special",
            ),
            ("20th Harbour Boys v01", "20th Harbour Boys v1"),
            ("Pier 51 v03", "Pier 51 v3"),
            ("Pier 2049 01 (2020)", "Pier 2049 c1 (2020)"),
            ("港の灯 第3巻", "港の灯 v3"),
            ("港の灯 第12話", "港の灯 c12"),
            ("항구의 불빛 12화", "항구의 불빛 c12"),
            ("Harbour Lights S2 Ep. 14", "Harbour Lights v2 c14"),
            ("Harbour Lights (2012)", "Harbour Lights (2012)"),
            ("Harbour Lights (2012-2016) 004", "Harbour Lights c4 (2012)"),
            ("Harbour Lights", "Harbour Lights"),
            ("Harbour Lights (unclosed", "Harbour Lights unclosed"),
            // The folder says what the file does not.
            ("Harbour Lights (2012)/001", "Harbour Lights c1 (2012)"),
            (
                "Harbour Lights/Volume 3/Chapter 12",
                "Harbour Lights v3 c12",
            ),
            ("Harbour Lights/Vol 3/012", "Harbour Lights v3 c12"),
            ("Manga/Harbour Lights/v01", "Harbour Lights v1"),
            (
                "Harbour Lights (2012)/Harbour Lights 004",
                "Harbour Lights c4 (2012)",
            ),
            ("Shelf/Harbour Lights v02", "Harbour Lights v2"),
        ] {
            assert_eq!(says(path, false), expected, "{path}");
        }
    }

    #[test]
    fn a_chapter_is_told_from_an_issue() {
        for path in [
            "Night Ferry Chapter 3",
            "Night Ferry c003",
            "Night Ferry v01c003",
            "Night Ferry/Ch. 3",
            "夜 第3話",
        ] {
            assert!(
                named(&[], path.rsplit('/').next().unwrap(), false).says_chapter,
                "{path}"
            );
        }
        for path in [
            "Night Ferry #3",
            "Night Ferry 003",
            "Night Ferry issue 3",
            "Night Ferry v03",
            "Vitamin C 03",
        ] {
            assert!(!named(&[], path, false).says_chapter, "{path}");
        }
    }

    #[test]
    fn a_number_in_a_books_title_is_its_title() {
        for (path, expected) in [
            ("Fahrenheit 451", "Fahrenheit 451"),
            ("1984", "1984"),
            ("Harbour Lights, Vol. 2", "Harbour Lights v2"),
            (
                "Harbour Lights Volume 02 (2011)",
                "Harbour Lights v2 (2011)",
            ),
            ("Catch-22", "Catch-22"),
            ("Ann Reyes/The Ferry", "The Ferry"),
        ] {
            assert_eq!(says(path, true), expected, "{path}");
        }
    }

    #[test]
    fn nothing_a_name_can_hold_stops_it() {
        for odd in [
            "",
            " ",
            "-",
            "((((",
            "))))",
            "v",
            "#",
            "vol",
            "第",
            "第巻",
            "v999999999",
            "...",
            "1-",
            "c1.2.3.4",
            "🎉 v1",
        ] {
            for prose in [true, false] {
                named(&[odd.to_owned()], odd, prose);
            }
        }
    }
}
