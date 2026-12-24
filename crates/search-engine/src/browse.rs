//! The Films and TV Shows index (Phase 19, ADR-0058; Appendix F, I45 and I79).
//!
//! Browse the catalogue by genre, decade, country, movement and who made it, sorted four ways, a page of 48 at a
//! time, with a jump to any letter. In SQL the selective filters walked the whole votes index (a director 3.7 s, a
//! movement 1.9 s, counting the westerns 2.3 s), so the browsable titles (`BrowseRepository::rows`, about 240,000)
//! are held here, a few bytes each, and every question is answered in memory in a few milliseconds, count included.
//!
//! How: one compact row per title; a genre is a bit; countries, movements and makers are lists of rows, so a
//! selective filter starts from its own short list; the four orders are worked out once, when the index is built.

use std::collections::HashMap;

use sinephile_persistence::repositories::{BrowseRows, KIDS_EXCLUDED_GENRES, KIDS_GENRES};
use sinephile_persistence::MediaKind;

/// Titles on a page.
pub const PAGE: usize = 48;

/// Highest rated asks this many votes: a ten from a dozen people is not the best film ever made.
pub const RATED_VOTES: u32 = 5_000;

/// How the index is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// Most votes first: the films most people have seen.
    #[default]
    MostSeen,
    /// IMDb's rating, among titles with at least [`RATED_VOTES`].
    HighestRated,
    /// The latest year first, the most seen first within a year.
    Newest,
    /// A to Z, a leading "The", "A" or "An" set aside.
    Title,
}

const SORTS: [Sort; 4] = [
    Sort::MostSeen,
    Sort::HighestRated,
    Sort::Newest,
    Sort::Title,
];

/// What the index is asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    /// TV Shows, or Films.
    pub shows: bool,
    pub genre: Option<String>,
    /// A decade by its first year: 1990 is the 1990s.
    pub decade: Option<i64>,
    pub country: Option<String>,
    pub movement: Option<String>,
    /// A director's or a show's creator's name, as the catalogue spells it (case aside).
    pub maker: Option<String>,
    /// Only these titles (what is on this PC), when set.
    pub within: Option<Vec<i64>>,
    /// A kids profile: only what is known to suit children (the rule of Phase 14).
    pub kids: bool,
    pub sort: Sort,
    /// In A-to-Z order, the page this letter starts on ('A' to 'Z', or '#' for a digit or anything else). It sets the
    /// order to A to Z.
    pub letter: Option<char>,
    /// From 0.
    pub page: usize,
}

/// One page of the index.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    /// The titles on it, in order.
    pub ids: Vec<i64>,
    /// Every title the query found.
    pub total: usize,
    /// Which page this is, from 0, and how many there are.
    pub page: usize,
    pub pages: usize,
    /// The letters some title found begins with, for the strip: a letter no title has is not offered.
    pub letters: Vec<char>,
    /// After a jump to a letter, where on the page its first title is: focus goes there.
    pub focus: Option<usize>,
}

/// What a filter column offers for one kind, each with how many titles it would find.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Facets {
    pub genres: Vec<(String, usize)>,
    pub decades: Vec<(i64, usize)>,
    pub countries: Vec<(String, usize)>,
    pub movements: Vec<(String, usize)>,
}

#[derive(Debug, Clone, Copy)]
struct Row {
    id: i64,
    show: bool,
    year: Option<i16>,
    votes: u32,
    /// IMDb's rating times ten; 0 for none.
    rating: u8,
    /// One bit for each genre, by [`BrowseIndex::genre_names`]'s positions.
    genres: u64,
    /// 'A' to 'Z', or '#'.
    letter: u8,
}

pub struct BrowseIndex {
    rows: Vec<Row>,
    genre_names: Vec<String>,
    by_country: HashMap<String, Vec<u32>>,
    by_movement: HashMap<String, Vec<u32>>,
    /// By a maker's name in lower case.
    by_maker: HashMap<String, Vec<u32>>,
    /// A maker's name as written, by lower case.
    maker_names: HashMap<String, String>,
    /// For each sort, every row in that order (Highest rated: only rows with enough votes).
    orders: [Vec<u32>; 4],
    /// Each row's place in A-to-Z order.
    title_rank: Vec<u32>,
    kids_in: u64,
    kids_out: u64,
    facets: [Facets; 2],
}

/// A title as it sorts: lower case, a leading English article set aside.
fn sort_key(title: &str) -> String {
    let lower = title.trim().to_lowercase();
    for article in ["the ", "a ", "an "] {
        if let Some(rest) = lower.strip_prefix(article) {
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }
    lower
}

/// The letter a title files under: its first character in A to Z, else '#'.
fn letter_of(key: &str) -> u8 {
    match key.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase() as u8,
        _ => b'#',
    }
}

impl BrowseIndex {
    /// The index of `rows` (`BrowseRepository::rows`).
    pub fn build(rows: BrowseRows) -> Self {
        let mut at: HashMap<i64, u32> = HashMap::with_capacity(rows.titles.len());
        let mut keys: Vec<String> = Vec::with_capacity(rows.titles.len());
        let mut out: Vec<Row> = Vec::with_capacity(rows.titles.len());
        for (id, kind, year, votes, rating, title) in &rows.titles {
            let key = sort_key(title);
            at.insert(*id, out.len() as u32);
            out.push(Row {
                id: *id,
                show: matches!(kind, MediaKind::Series | MediaKind::AnimeSeries),
                year: year.and_then(|y| i16::try_from(y).ok()),
                votes: u32::try_from(*votes).unwrap_or(u32::MAX),
                rating: rating.and_then(|r| u8::try_from(r).ok()).unwrap_or(0),
                genres: 0,
                letter: letter_of(&key),
            });
            keys.push(key);
        }

        let mut genre_names: Vec<String> = Vec::new();
        for (id, name) in &rows.genres {
            let Some(&row) = at.get(id) else { continue };
            let bit = match genre_names.iter().position(|g| g == name) {
                Some(b) => b,
                None if genre_names.len() < 64 => {
                    genre_names.push(name.clone());
                    genre_names.len() - 1
                }
                None => continue,
            };
            out[row as usize].genres |= 1 << bit;
        }
        let mask = |names: &[&str]| {
            genre_names
                .iter()
                .enumerate()
                .filter(|(_, g)| names.contains(&g.as_str()))
                .fold(0u64, |m, (b, _)| m | (1 << b))
        };
        let kids_in = mask(&KIDS_GENRES);
        let kids_out = mask(&KIDS_EXCLUDED_GENRES);

        let mut by_country: HashMap<String, Vec<u32>> = HashMap::new();
        let mut by_movement: HashMap<String, Vec<u32>> = HashMap::new();
        for (id, axis, name) in &rows.regions {
            let Some(&row) = at.get(id) else { continue };
            let list = if axis == "country" {
                by_country.entry(name.clone()).or_default()
            } else {
                by_movement.entry(name.clone()).or_default()
            };
            list.push(row);
        }
        let mut by_maker: HashMap<String, Vec<u32>> = HashMap::new();
        let mut maker_names: HashMap<String, String> = HashMap::new();
        for (id, _person, name) in &rows.makers {
            let Some(&row) = at.get(id) else { continue };
            let lower = name.to_lowercase();
            let list = by_maker.entry(lower.clone()).or_default();
            if !list.contains(&row) {
                list.push(row);
            }
            maker_names.entry(lower).or_insert_with(|| name.clone());
        }

        let all: Vec<u32> = (0..out.len() as u32).collect();
        let by = |sort: Sort| {
            let mut order: Vec<u32> = all.clone();
            if sort == Sort::HighestRated {
                order.retain(|&r| {
                    out[r as usize].votes >= RATED_VOTES && out[r as usize].rating > 0
                });
            }
            order.sort_by(|&a, &b| compare(sort, &out, &keys, a, b));
            order
        };
        let orders = SORTS.map(by);
        let mut title_rank = vec![0u32; out.len()];
        for (place, &row) in orders[3].iter().enumerate() {
            title_rank[row as usize] = place as u32;
        }

        let mut index = Self {
            rows: out,
            genre_names,
            by_country,
            by_movement,
            by_maker,
            maker_names,
            orders,
            title_rank,
            kids_in,
            kids_out,
            facets: [Facets::default(), Facets::default()],
        };
        index.facets = [index.count_facets(false), index.count_facets(true)];
        index
    }

    /// How many titles the index holds.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// What the filter column offers for films (or, with `shows`, TV shows).
    pub fn facets(&self, shows: bool) -> &Facets {
        &self.facets[usize::from(shows)]
    }

    /// Makers whose name begins with `prefix` (case aside), those with the most titles first: the director field's
    /// suggestions.
    pub fn makers_starting(&self, prefix: &str, limit: usize) -> Vec<String> {
        let prefix = prefix.trim().to_lowercase();
        if prefix.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(&String, usize)> = self
            .by_maker
            .iter()
            .filter(|(name, _)| name.starts_with(&prefix))
            .map(|(name, rows)| (name, rows.len()))
            .collect();
        found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        found
            .into_iter()
            .take(limit)
            .filter_map(|(name, _)| self.maker_names.get(name).cloned())
            .collect()
    }

    /// One page of what `q` asks for.
    pub fn query(&self, q: &Query) -> Page {
        let sort = if q.letter.is_some() {
            Sort::Title
        } else {
            q.sort
        };
        let genre = match &q.genre {
            Some(name) => match self.genre_names.iter().position(|g| g == name) {
                Some(bit) => Some(1u64 << bit),
                None => return Page::default(),
            },
            None => None,
        };
        let within: Option<std::collections::HashSet<i64>> =
            q.within.as_ref().map(|ids| ids.iter().copied().collect());
        let fits = |r: &Row| {
            r.show == q.shows
                && genre.is_none_or(|g| r.genres & g != 0)
                && q.decade
                    .is_none_or(|d| r.year.is_some_and(|y| (d..d + 10).contains(&i64::from(y))))
                && (!q.kids || (r.genres & self.kids_in != 0 && r.genres & self.kids_out == 0))
                && within.as_ref().is_none_or(|w| w.contains(&r.id))
                && (sort != Sort::HighestRated || (r.votes >= RATED_VOTES && r.rating > 0))
        };

        // A selective filter starts from its own list; the shortest of those set.
        let mut lists: Vec<&Vec<u32>> = Vec::new();
        for (wanted, map) in [
            (q.country.as_ref(), &self.by_country),
            (q.movement.as_ref(), &self.by_movement),
        ] {
            if let Some(name) = wanted {
                match map.get(name) {
                    Some(list) => lists.push(list),
                    None => return Page::default(),
                }
            }
        }
        if let Some(name) = &q.maker {
            match self.by_maker.get(&name.to_lowercase()) {
                Some(list) => lists.push(list),
                None => return Page::default(),
            }
        }
        let found: Vec<u32> = match lists.iter().min_by_key(|l| l.len()) {
            Some(start) => {
                let others: Vec<std::collections::HashSet<u32>> = lists
                    .iter()
                    .filter(|l| !std::ptr::eq(**l, *start))
                    .map(|l| l.iter().copied().collect())
                    .collect();
                let mut rows: Vec<u32> = start
                    .iter()
                    .copied()
                    .filter(|&r| {
                        fits(&self.rows[r as usize]) && others.iter().all(|o| o.contains(&r))
                    })
                    .collect();
                rows.sort_by(|&a, &b| self.compare_rows(sort, a, b));
                rows
            }
            None => {
                let order = &self.orders[SORTS.iter().position(|s| *s == sort).unwrap_or(0)];
                order
                    .iter()
                    .copied()
                    .filter(|&r| fits(&self.rows[r as usize]))
                    .collect()
            }
        };

        let total = found.len();
        let pages = total.div_ceil(PAGE).max(1);
        let (page, focus) = match q.letter {
            Some(letter) => {
                let wanted = letter.to_ascii_uppercase() as u8;
                let start = found
                    .iter()
                    .position(|&r| letter_rank(self.rows[r as usize].letter) >= letter_rank(wanted))
                    .unwrap_or(total.saturating_sub(1));
                (start / PAGE, Some(start % PAGE))
            }
            None => (q.page.min(pages - 1), None),
        };
        let mut present = [false; 27];
        for &r in &found {
            present[letter_rank(self.rows[r as usize].letter) as usize] = true;
        }
        let letters = LETTERS
            .chars()
            .zip(present)
            .filter_map(|(c, here)| here.then_some(c))
            .collect();
        Page {
            ids: found
                .iter()
                .skip(page * PAGE)
                .take(PAGE)
                .map(|&r| self.rows[r as usize].id)
                .collect(),
            total,
            page,
            pages,
            letters,
            focus,
        }
    }

    /// Two rows in `sort`'s order, A to Z by each title's place in that order.
    fn compare_rows(&self, sort: Sort, a: u32, b: u32) -> std::cmp::Ordering {
        if sort == Sort::Title {
            return self.title_rank[a as usize].cmp(&self.title_rank[b as usize]);
        }
        let (x, y) = (&self.rows[a as usize], &self.rows[b as usize]);
        rank(sort, x, y).then(x.id.cmp(&y.id))
    }

    fn count_facets(&self, shows: bool) -> Facets {
        let rows: Vec<&Row> = self.rows.iter().filter(|r| r.show == shows).collect();
        let mut genres: Vec<(String, usize)> = self
            .genre_names
            .iter()
            .enumerate()
            .map(|(bit, name)| {
                (
                    name.clone(),
                    rows.iter().filter(|r| r.genres & (1 << bit) != 0).count(),
                )
            })
            .filter(|(_, n)| *n > 0)
            .collect();
        genres.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut decades: HashMap<i64, usize> = HashMap::new();
        for r in &rows {
            if let Some(y) = r.year {
                *decades.entry(i64::from(y) / 10 * 10).or_default() += 1;
            }
        }
        let mut decades: Vec<(i64, usize)> = decades.into_iter().collect();
        decades.sort();
        let named = |map: &HashMap<String, Vec<u32>>| {
            let mut out: Vec<(String, usize)> = map
                .iter()
                .map(|(name, list)| {
                    (
                        name.clone(),
                        list.iter()
                            .filter(|&&r| self.rows[r as usize].show == shows)
                            .count(),
                    )
                })
                .filter(|(_, n)| *n > 0)
                .collect();
            out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            out
        };
        Facets {
            genres,
            decades,
            countries: named(&self.by_country),
            movements: named(&self.by_movement),
        }
    }
}

/// The strip's letters, '#' last.
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ#";

/// A letter's place in the strip: A is 0, '#' is 26.
fn letter_rank(letter: u8) -> u8 {
    if letter.is_ascii_uppercase() {
        letter - b'A'
    } else {
        26
    }
}

/// Two rows in `sort`'s order, for every sort but A to Z (which needs the titles).
fn rank(sort: Sort, x: &Row, y: &Row) -> std::cmp::Ordering {
    match sort {
        Sort::MostSeen => y.votes.cmp(&x.votes),
        Sort::HighestRated => y.rating.cmp(&x.rating).then(y.votes.cmp(&x.votes)),
        Sort::Newest => y.year.cmp(&x.year).then(y.votes.cmp(&x.votes)),
        Sort::Title => std::cmp::Ordering::Equal,
    }
}

/// Two rows in `sort`'s order while the index is built: A to Z by title ('#' last), else [`rank`]; the lower id breaks
/// a tie, so the order is the same every time.
fn compare(sort: Sort, rows: &[Row], keys: &[String], a: u32, b: u32) -> std::cmp::Ordering {
    let (x, y) = (&rows[a as usize], &rows[b as usize]);
    let order = match sort {
        Sort::Title => letter_rank(x.letter)
            .cmp(&letter_rank(y.letter))
            .then_with(|| keys[a as usize].cmp(&keys[b as usize])),
        other => rank(other, x, y),
    };
    order.then(x.id.cmp(&y.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> BrowseRows {
        let t = |id: i64, kind, year: i64, votes: i64, rating: Option<i64>, title: &str| {
            (id, kind, Some(year), votes, rating, title.to_string())
        };
        BrowseRows {
            titles: vec![
                t(
                    1,
                    MediaKind::Film,
                    2000,
                    180_000,
                    Some(81),
                    "In the Mood for Love",
                ),
                t(
                    2,
                    MediaKind::Film,
                    1994,
                    160_000,
                    Some(80),
                    "Chungking Express",
                ),
                t(3, MediaKind::Film, 1995, 900_000, Some(83), "Heat"),
                t(
                    4,
                    MediaKind::Film,
                    1966,
                    800_000,
                    Some(88),
                    "The Good, the Bad and the Ugly",
                ),
                t(5, MediaKind::Film, 1995, 700_000, Some(80), "Toy Story"),
                t(6, MediaKind::Series, 1990, 250_000, Some(88), "Twin Peaks"),
                t(
                    7,
                    MediaKind::Film,
                    2020,
                    2_000,
                    Some(95),
                    "A Film Twelve People Loved",
                ),
                t(8, MediaKind::Film, 1927, 60_000, Some(81), "2001 Nights"),
            ],
            genres: vec![
                (1, "Romance".into()),
                (1, "Drama".into()),
                (2, "Romance".into()),
                (3, "Crime".into()),
                (4, "Western".into()),
                (5, "Animation".into()),
                (5, "Children".into()),
                (6, "Mystery".into()),
                (7, "Drama".into()),
            ],
            regions: vec![
                (1, "country".into(), "Hong Kong".into()),
                (2, "country".into(), "Hong Kong".into()),
                (4, "country".into(), "Italy".into()),
                (1, "movement".into(), "Hong Kong Second Wave".into()),
            ],
            makers: vec![
                (1, 10, "Wong Kar-wai".into()),
                (2, 10, "Wong Kar-wai".into()),
                (3, 11, "Michael Mann".into()),
                (6, 12, "David Lynch".into()),
            ],
        }
    }

    fn ids(index: &BrowseIndex, q: Query) -> Vec<i64> {
        index.query(&q).ids
    }

    #[test]
    fn films_are_most_seen_first_and_shows_apart() {
        let index = BrowseIndex::build(rows());
        assert_eq!(ids(&index, Query::default()), vec![3, 4, 5, 1, 2, 8, 7]);
        assert_eq!(
            ids(
                &index,
                Query {
                    shows: true,
                    ..Query::default()
                }
            ),
            vec![6]
        );
    }

    #[test]
    fn each_filter_narrows_and_they_combine() {
        let index = BrowseIndex::build(rows());
        let q = |f: fn(&mut Query)| {
            let mut q = Query::default();
            f(&mut q);
            ids(&index, q)
        };
        assert_eq!(q(|q| q.genre = Some("Romance".into())), vec![1, 2]);
        assert_eq!(q(|q| q.decade = Some(1990)), vec![3, 5, 2]);
        assert_eq!(q(|q| q.country = Some("Hong Kong".into())), vec![1, 2]);
        assert_eq!(
            q(|q| q.movement = Some("Hong Kong Second Wave".into())),
            vec![1]
        );
        assert_eq!(
            q(|q| q.maker = Some("wong kar-wai".into())),
            vec![1, 2],
            "case aside"
        );
        assert_eq!(
            q(|q| {
                q.country = Some("Hong Kong".into());
                q.decade = Some(1990);
            }),
            vec![2]
        );
        assert_eq!(q(|q| q.within = Some(vec![2, 3])), vec![3, 2]);
        assert!(
            q(|q| q.genre = Some("Opera".into())).is_empty(),
            "an unknown genre finds nothing"
        );
        assert!(q(|q| q.maker = Some("Nobody".into())).is_empty());
    }

    #[test]
    fn a_kids_profile_sees_only_what_suits_children() {
        let index = BrowseIndex::build(rows());
        assert_eq!(
            ids(
                &index,
                Query {
                    kids: true,
                    ..Query::default()
                }
            ),
            vec![5]
        );
    }

    #[test]
    fn the_four_orders() {
        let index = BrowseIndex::build(rows());
        let by = |sort| {
            ids(
                &index,
                Query {
                    sort,
                    ..Query::default()
                },
            )
        };
        // Highest rated leaves out what too few rated: the 9.5 from 2,000 votes is not first.
        assert_eq!(
            by(Sort::HighestRated),
            vec![4, 3, 1, 8, 5, 2],
            "a tie in rating: the more seen first"
        );
        assert_eq!(by(Sort::Newest), vec![7, 1, 3, 5, 2, 4, 8]);
        // A to Z with "The" and "A" set aside, and a title starting with a digit filed under '#', last.
        assert_eq!(by(Sort::Title), vec![2, 7, 4, 3, 1, 5, 8]);
    }

    #[test]
    fn pages_of_forty_eight_and_a_jump_to_a_letter() {
        let titles: Vec<_> = (0..120)
            .map(|i| {
                let letter = (b'A' + (i / 10) as u8) as char;
                (
                    i + 1,
                    MediaKind::Film,
                    Some(2000),
                    1_000 + i,
                    Some(70),
                    format!("{letter}{i:03}"),
                )
            })
            .collect();
        let index = BrowseIndex::build(BrowseRows {
            titles,
            ..BrowseRows::default()
        });
        let first = index.query(&Query {
            sort: Sort::Title,
            ..Query::default()
        });
        assert_eq!(
            (first.total, first.pages, first.page, first.ids.len()),
            (120, 3, 0, 48)
        );
        let last = index.query(&Query {
            sort: Sort::Title,
            page: 9,
            ..Query::default()
        });
        assert_eq!(
            (last.page, last.ids.len()),
            (2, 24),
            "a page past the end is the last"
        );
        // 'F' starts at the 51st title: page 1, third on it, where focus goes. A letter sets A to Z whatever the sort.
        let f = index.query(&Query {
            letter: Some('f'),
            sort: Sort::MostSeen,
            ..Query::default()
        });
        assert_eq!((f.page, f.focus, f.ids[2]), (1, Some(2), 51));
        assert_eq!(
            f.letters,
            "ABCDEFGHIJKL".chars().collect::<Vec<_>>(),
            "only letters some title has"
        );
    }

    #[test]
    fn facets_count_what_each_choice_would_find() {
        let index = BrowseIndex::build(rows());
        let films = index.facets(false);
        assert_eq!(films.genres[0], ("Drama".to_string(), 2));
        assert_eq!(films.countries[0], ("Hong Kong".to_string(), 2));
        assert!(films.decades.contains(&(1990, 3)));
        assert_eq!(index.facets(true).genres, vec![("Mystery".to_string(), 1)]);
        assert_eq!(
            index.makers_starting("wo", 5),
            vec!["Wong Kar-wai".to_string()]
        );
        assert!(index.makers_starting("", 5).is_empty());
    }
}
