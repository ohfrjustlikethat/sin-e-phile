//! Every work, a page of cards at a time, by what is asked of them: a kind of thing to read, a genre, whom it is for.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::WorkNames;

use crate::index::{plain, WorkIndex};

/// Genres that are not for children, whatever else a work is.
const GROWN: &[&str] = &["Adult", "Horror", "Thriller", "Crime", "War", "Film-Noir"];

/// The same rule as for films (`MediaRepository::suitable_for_children`): one for children or a family, and nothing
/// about it that is not.
pub fn suits_children(genres: &[String]) -> bool {
    genres.iter().any(|g| g == "Children" || g == "Family")
        && !genres.iter().any(|g| GROWN.contains(&g.as_str()))
}

/// Books written to make a people hated. They are in the catalogue, films having been made from them, and are found by
/// whoever looks for them; the app puts them in front of nobody who did not. By name, because nothing in Wikidata marks
/// them that does not mark the histories of them too.
const NOT_SUGGESTED: &[&str] = &[
    "The Protocols of the Elders of Zion",
    "The Clansman: A Historical Romance of the Ku Klux Klan",
    "The Camp of the Saints",
    "The International Jew",
    "The Turner Diaries",
    "Mein Kampf",
];

/// Whether a work may be recommended to somebody who did not ask for it.
pub fn suggested(work: &WorkNames) -> bool {
    !NOT_SUGGESTED.contains(&work.title.as_str())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Order {
    /// The best known of each form first, the forms in turn ([`WorkIndex::standing`]).
    #[default]
    Known,
    Newest,
    Title,
}

/// What is asked for. Nothing asked is everything.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ask {
    pub forms: Vec<Form>,
    pub genre: Option<String>,
    pub audience: Option<String>,
    /// The first year of ten.
    pub decade: Option<i64>,
    /// Only those that suit children.
    pub children: bool,
    /// Only these.
    pub among: Option<HashSet<i64>>,
    pub order: Order,
    /// The page this letter begins on ('A' to 'Z', or '#' for anything else), in order of title.
    pub letter: Option<char>,
}

/// A choice, and how many there are with it as well as what is asked already.
pub type Choice = (String, usize);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    pub ids: Vec<i64>,
    pub total: usize,
    /// Which page this is, from 0, and how many there are.
    pub page: usize,
    pub pages: usize,
    /// The letters something found begins with.
    pub letters: Vec<char>,
    /// Asked for by a letter: where on the page its first title is.
    pub focus: Option<usize>,
    pub genres: Vec<Choice>,
    pub audiences: Vec<Choice>,
    pub decades: Vec<(i64, usize)>,
}

/// The first year of the ten a year is in.
fn decade(year: i64) -> i64 {
    year - year.rem_euclid(10)
}

/// The works asked for, a page of `take` of them.
pub fn browse(index: &WorkIndex, ask: &Ask, page: usize, take: usize) -> Page {
    let wanted = |w: &WorkNames, but: &str| {
        (ask.forms.is_empty() || ask.forms.contains(&w.form))
            && ask.among.as_ref().is_none_or(|a| a.contains(&w.id))
            && (!ask.children || suits_children(&w.genres))
            && (but == "genre" || ask.genre.as_ref().is_none_or(|g| w.genres.contains(g)))
            && (but == "audience" || ask.audience.is_none() || ask.audience == w.audience)
            && (but == "decade" || ask.decade.is_none() || ask.decade == w.year.map(decade))
    };
    let mut all: Vec<&WorkNames> = Vec::new();
    let mut genres: BTreeMap<&str, usize> = BTreeMap::new();
    let mut audiences: BTreeMap<&str, usize> = BTreeMap::new();
    let mut decades: BTreeMap<i64, usize> = BTreeMap::new();
    // What a choice would leave is counted without the one made in its own row, so that another can be.
    for work in index.works() {
        if wanted(work, "") {
            all.push(work);
        }
        if wanted(work, "genre") {
            for genre in &work.genres {
                *genres.entry(genre).or_default() += 1;
            }
        }
        if wanted(work, "audience") {
            if let Some(audience) = &work.audience {
                *audiences.entry(audience).or_default() += 1;
            }
        }
        if wanted(work, "decade") {
            if let Some(year) = work.year {
                *decades.entry(decade(year)).or_default() += 1;
            }
        }
    }
    let order = match ask.letter {
        Some(_) => Order::Title,
        None => ask.order,
    };
    match order {
        Order::Known => all.sort_by_cached_key(|w| (index.standing(w.id), w.form)),
        Order::Newest => all.sort_by_cached_key(|w| {
            (
                std::cmp::Reverse(w.year.unwrap_or(i64::MIN)),
                index.standing(w.id),
                w.id,
            )
        }),
        Order::Title => all.sort_by_cached_key(|w| (sorted_as(&w.title), w.id)),
    }
    let most = |counts: BTreeMap<&str, usize>| {
        let mut counts: Vec<Choice> = counts
            .into_iter()
            .map(|(name, n)| (name.to_owned(), n))
            .collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        counts
    };
    let letters: BTreeSet<char> = all.iter().map(|w| letter_of(&w.title)).collect();
    let pages = all.len().div_ceil(take).max(1);
    // A letter nothing begins with is where it would be: at the next there is.
    let first = ask.letter.map(|letter| {
        let after = |w: &&WorkNames| rank(letter_of(&w.title)) >= rank(letter);
        all.iter()
            .position(after)
            .unwrap_or(all.len().saturating_sub(1))
    });
    let page = first.map_or(page.min(pages - 1), |at| at / take);
    Page {
        total: all.len(),
        ids: all
            .iter()
            .skip(page * take)
            .take(take)
            .map(|w| w.id)
            .collect(),
        page,
        pages,
        letters: letters.into_iter().collect(),
        focus: first.map(|at| at % take),
        genres: most(genres),
        audiences: most(audiences),
        decades: decades.into_iter().rev().collect(),
    }
}

/// Whatever is no letter comes first, as it does in `sorted_as`.
fn rank(letter: char) -> u32 {
    if letter == '#' {
        0
    } else {
        letter as u32
    }
}

/// The letter a title is under.
fn letter_of(title: &str) -> char {
    match sorted_as(title).chars().next() {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase(),
        _ => '#',
    }
}

/// "The Lamp" is under L.
fn sorted_as(title: &str) -> String {
    let title = plain(title);
    for article in ["the ", "a ", "an "] {
        if let Some(rest) = title.strip_prefix(article) {
            return rest.to_owned();
        }
    }
    title
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> WorkIndex {
        let work =
            |id, form, title: &str, year, known, genres: &[&str], audience: &str| WorkNames {
                id,
                form,
                title: title.into(),
                year: Some(year),
                known,
                seen: 0,
                names: vec![],
                makers: vec![],
                genres: genres.iter().map(|g| (*g).to_owned()).collect(),
                audience: (!audience.is_empty()).then(|| audience.to_owned()),
            };
        WorkIndex::new(vec![
            work(
                1,
                Form::Manga,
                "The Harbour",
                1998,
                40,
                &["Drama", "Crime"],
                "seinen",
            ),
            work(2, Form::Manga, "Ferry Days", 2004, 9, &["Drama"], "shōjo"),
            work(3, Form::Book, "Lamps", 1954, 70, &["Drama", "Family"], ""),
            work(
                4,
                Form::Comic,
                "A Night Out",
                1991,
                5,
                &["Family", "Horror"],
                "",
            ),
        ])
    }

    #[test]
    fn what_is_asked_for_is_found_and_the_other_choices_are_counted() {
        let index = index();
        let ids = |ask: &Ask| browse(&index, ask, 0, 9).ids;
        assert_eq!(ids(&Ask::default()), [1, 4, 3, 2]);
        let ordered = |order| Ask {
            order,
            ..Ask::default()
        };
        assert_eq!(ids(&ordered(Order::Newest)), [2, 1, 4, 3]);
        assert_eq!(ids(&ordered(Order::Title)), [2, 1, 3, 4]);
        let manga = Ask {
            forms: vec![Form::Manga],
            audience: Some("seinen".into()),
            ..Ask::default()
        };
        let page = browse(&index, &manga, 0, 9);
        assert_eq!((page.ids, page.total), (vec![1], 1));
        // The genres of what is left, and the other audience still to be chosen.
        assert_eq!(page.genres, [("Crime".into(), 1), ("Drama".into(), 1)]);
        assert_eq!(page.audiences, [("seinen".into(), 1), ("shōjo".into(), 1)]);
        let nineties = Ask {
            decade: Some(1990),
            ..Ask::default()
        };
        assert_eq!(ids(&nineties), [1, 4]);
        // A book by how many saw what was made of it, whatever is written about it.
        let book = |id, known, seen| WorkNames {
            id,
            known,
            seen,
            ..index.get(3).unwrap().clone()
        };
        let books = WorkIndex::new(vec![book(7, 300, 90), book(8, 40, 9_000), book(9, 41, 90)]);
        assert_eq!(browse(&books, &Ask::default(), 0, 9).ids, [8, 7, 9]);
        assert_eq!(browse(&index, &nineties, 1, 1).ids, [4]);
        let drama = Ask {
            genre: Some("Drama".into()),
            among: Some([2, 3, 4].into()),
            ..Ask::default()
        };
        assert_eq!(ids(&drama), [3, 2]);
    }

    #[test]
    fn a_letter_is_the_page_it_begins_on() {
        let index = index();
        let at = |letter| {
            let ask = Ask {
                letter: Some(letter),
                ..Ask::default()
            };
            let page = browse(&index, &ask, 0, 2);
            (page.ids, page.page, page.focus)
        };
        // Ferry, Harbour | Lamps, Night: an article is not what a title is under.
        assert_eq!(at('H'), (vec![2, 1], 0, Some(1)));
        assert_eq!(at('N'), (vec![3, 4], 1, Some(1)));
        // None under J: the next there is; none after Z: the last.
        assert_eq!(at('J'), (vec![3, 4], 1, Some(0)));
        assert_eq!(at('Z'), (vec![3, 4], 1, Some(1)));
        let page = browse(&index, &Ask::default(), 9, 2);
        assert_eq!((page.page, page.pages, page.focus), (1, 2, None));
        assert_eq!(page.letters, ['F', 'H', 'L', 'N']);
    }

    #[test]
    fn a_child_is_shown_what_suits_one() {
        let ask = Ask {
            children: true,
            ..Ask::default()
        };
        assert_eq!(browse(&index(), &ask, 0, 9).ids, [3]);
    }
}
