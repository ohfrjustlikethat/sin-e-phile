//! From what is watched to what is read, and back (Phase 26).
//!
//! A work is told in the same words as a film, by the same model, so the two lie in one space and what is near is near
//! in both directions: the film with the preoccupations of a manga, the novel for somebody who loved a film.
//!
//! Beside that, some of it is simply known: which film was made from which book. That is worth more than itself.
//! Nobody has told this app what the readers of a manga love, but thousands have said what those who love its anime do,
//! and what those were made from; so a work the screen has borrows the company its film keeps ([`near`]).

use std::collections::{HashMap, HashSet};

use sinephile_embedding::quantise::quantise;
use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::{MediaRepository, NeighbourRepository, Pair, WorkNames};
use sinephile_persistence::{Db, DbError};
use sinephile_search_engine::{ranked, Semantic};
use sinephile_vector_index::flat::Flat;
use sinephile_works::browse::suits_children;
use sinephile_works::WorkIndex;

use crate::modes::{interleave_by_weight, Mode};

/// How much being widely known, and being of the same kinds, count beside being near (`eval reading --sweep`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weights {
    pub known: f64,
    pub kinds: f64,
}

pub const WEIGHTS: Weights = Weights {
    known: 0.05,
    kinds: 0.03,
};
/// The nearest looked at before the best among them are put first.
const POOL: usize = 200;
/// Among films, where nearly everything near is something nobody has seen.
const FILMS: usize = 600;
/// Films with fewer votes, and works fewer encyclopaedias tell of, are not anybody's next one.
const VOTES: i64 = 1_000;
const KNOWN_IN: i64 = 5;

/// What is asked about: where it lies, and its kinds.
#[derive(Debug, Clone, Copy)]
pub struct Told<'a> {
    pub vector: &'a [i8],
    pub genres: &'a [String],
}

/// Kinds that say what something is like. That it is drama, or drawn, says nothing.
fn telling(genres: &[String]) -> Vec<&str> {
    let says = |g: &&str| !matches!(*g, "Drama" | "Animation" | "Children");
    let mut out: Vec<&str> = genres.iter().map(String::as_str).filter(says).collect();
    if out.iter().all(|g| *g != "Family") && genres.iter().any(|g| g == "Children") {
        out.push("Family");
    }
    out
}

/// How far two are of the same kinds, 0 to 1; between the two where either says nothing.
fn agree(a: &[String], b: &[String]) -> f64 {
    let (a, b) = (telling(a), telling(b));
    if a.is_empty() || b.is_empty() {
        return 0.5;
    }
    let both = a.iter().filter(|g| b.contains(g)).count();
    both as f64 / ((a.len() * b.len()) as f64).sqrt()
}

/// Works near something, of those `wanted`, the best first.
pub fn works_near(
    reading: &Flat,
    index: &WorkIndex,
    told: Told<'_>,
    weights: Weights,
    wanted: impl Fn(&WorkNames) -> bool,
    k: usize,
) -> Vec<i64> {
    let near = reading.nearest(told.vector, POOL.max(k), |id| {
        index.get(id).is_some_and(&wanted)
    });
    let near: Vec<(i64, f32)> = near.iter().map(|n| (n.media_item_id, n.distance)).collect();
    let (mut known, mut apart) = (HashMap::new(), HashMap::new());
    for work in near.iter().filter_map(|(id, _)| index.get(*id)) {
        known.insert(work.id, work.known);
        apart.insert(
            work.id,
            weights.kinds * (1.0 - agree(told.genres, &work.genres)),
        );
    }
    ranked(&near, &known, weights.known, &apart, k)
}

/// Films and shows near something, none of `but` and none with fewer votes than `least`, the best first.
pub async fn seen_near(
    db: &Db,
    semantic: &Semantic,
    told: Told<'_>,
    weights: Weights,
    but: &HashSet<i64>,
    least: i64,
    k: usize,
) -> Result<Vec<i64>, DbError> {
    let near: Vec<(i64, f32)> = semantic
        .index
        .search(told.vector, FILMS.max(k))
        .unwrap_or_default()
        .iter()
        .map(|n| (n.media_item_id, n.distance))
        .filter(|(id, _)| !but.contains(id))
        .collect();
    let ids: Vec<i64> = near.iter().map(|(id, _)| *id).collect();
    let mut votes = MediaRepository::new(db).votes_of(&ids).await?;
    votes.retain(|_, votes| *votes >= least);
    let near: Vec<(i64, f32)> = near
        .into_iter()
        .filter(|(id, _)| least == 0 || votes.contains_key(id))
        .take(POOL.max(k))
        .collect();
    let ids: Vec<i64> = near.iter().map(|(id, _)| *id).collect();
    let apart = MediaRepository::new(db)
        .genres_of(&ids)
        .await?
        .into_iter()
        .map(|(id, genres)| (id, weights.kinds * (1.0 - agree(told.genres, &genres))))
        .collect();
    Ok(ranked(&near, &votes, weights.known, &apart, k))
}

/// Ranks this far down are worth half the first when two lists are made one.
const HALF: f64 = 20.0;

/// Several rankings made one: what is high in any is high, what is in two is higher.
fn together(lists: &[&[i64]], k: usize) -> Vec<i64> {
    let mut worth: HashMap<i64, f64> = HashMap::new();
    for list in lists {
        for (rank, id) in list.iter().enumerate() {
            *worth.entry(*id).or_default() += HALF / (HALF + rank as f64);
        }
    }
    let mut out: Vec<(i64, f64)> = worth.into_iter().collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out.into_iter().take(k).map(|(id, _)| id).collect()
}

/// What those who love some titles love besides: each title's own neighbours.
pub type Company = HashMap<i64, Vec<(i64, f32)>>;

pub async fn company(db: &Db, titles: &[i64]) -> Result<Company, DbError> {
    let mut out: Company = HashMap::new();
    for (of, neighbour, score) in NeighbourRepository::new(db).of_many(titles).await? {
        out.entry(of).or_default().push((neighbour, score));
    }
    Ok(out)
}

/// The company of several titles together, the most shared and the closest first.
fn shared(company: &Company, titles: &[i64]) -> Vec<i64> {
    let mut sum: HashMap<i64, f64> = HashMap::new();
    for (neighbour, score) in titles.iter().filter_map(|t| company.get(t)).flatten() {
        *sum.entry(*neighbour).or_default() += f64::from(*score);
    }
    let mut out: Vec<(i64, f64)> = sum.into_iter().collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out.into_iter().map(|(id, _)| id).collect()
}

/// What these titles were made from, in their order, each once.
fn pages_of(pairs: &[Pair], titles: &[i64], wanted: impl Fn(i64) -> bool) -> Vec<i64> {
    let mut from: HashMap<i64, Vec<i64>> = HashMap::new();
    for pair in pairs {
        from.entry(pair.title).or_default().push(pair.work);
    }
    let mut taken = HashSet::new();
    titles
        .iter()
        .filter_map(|t| from.get(t))
        .flatten()
        .copied()
        .filter(|w| wanted(*w) && taken.insert(*w))
        .collect()
}

/// What to watch and what to read for somebody who loved one title.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Near {
    pub seen: Vec<i64>,
    pub works: Vec<i64>,
}

/// What is near a film, a show or a work: by what each is about, and by the company it keeps. Neither what was made of
/// it nor what it was made from, which are known and are said by themselves.
pub async fn near(
    db: &Db,
    semantic: &Semantic,
    library: Library<'_>,
    id: i64,
    wanted: impl Fn(&WorkNames) -> bool,
    k: usize,
) -> Result<Near, DbError> {
    let index = library.index;
    let own: Vec<i64> = library
        .pairs
        .iter()
        .filter(|p| p.work == id)
        .map(|p| p.title)
        .collect();
    let kin: HashSet<i64> = library
        .pairs
        .iter()
        .filter(|p| p.work == id || p.title == id || own.contains(&p.title))
        .flat_map(|p| [p.work, p.title])
        .chain([id])
        .collect();
    let screen = if index.get(id).is_some() {
        own
    } else {
        vec![id]
    };
    let company = company(db, &screen).await?;
    let mut loved = shared(&company, &screen);
    loved.retain(|t| !kin.contains(t));
    let read = pages_of(library.pairs, &loved, |w| {
        !kin.contains(&w) && index.get(w).is_some_and(&wanted)
    });
    let (mut told, mut told_works) = (Vec::new(), Vec::new());
    if let Some(vector) = semantic.vector(id) {
        let genres = match index.get(id) {
            Some(work) => work.genres.clone(),
            None => {
                let mut of = MediaRepository::new(db).genres_of(&[id]).await?;
                of.remove(&id).unwrap_or_default()
            }
        };
        let this = Told {
            vector: &vector,
            genres: &genres,
        };
        told = seen_near(db, semantic, this, WEIGHTS, &kin, VOTES, POOL).await?;
        if let Some(reading) = library.reading {
            let fits = |w: &WorkNames| !kin.contains(&w.id) && w.known >= KNOWN_IN && wanted(w);
            told_works = works_near(reading, index, this, WEIGHTS, fits, POOL);
        }
    }
    Ok(Near {
        seen: together(&[&told, &loved], k),
        works: together(&[&told_works, &read], k),
    })
}

/// A rail holds this many.
const PER_RAIL: usize = 20;
/// And is not shown with fewer than this.
const LEAST: usize = 4;
/// How much a title has to be liked to say what to read: a film watched to its end a year ago is, one saved is not.
const LIKED: f64 = 0.45;

/// Works to read, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Rail {
    pub key: &'static str,
    pub title: String,
    /// Each with what is said of it, where there is more to say than the rail does.
    pub works: Vec<(i64, Option<String>)>,
}

/// What is known of one profile.
#[derive(Clone, Copy)]
pub struct Mine<'a> {
    pub modes: &'a [Mode],
    /// Whatever it has watched, read, saved or put aside.
    pub met: &'a HashSet<i64>,
    /// What it thinks of each title, the best loved first ([`crate::modes::weigh`]).
    pub weighed: &'a [(i64, f64)],
    /// The company its tastes' titles keep ([`company`]).
    pub company: &'a Company,
    /// Shown only what suits children.
    pub children: bool,
}

/// What there is to read.
#[derive(Clone, Copy)]
pub struct Library<'a> {
    pub index: &'a WorkIndex,
    pub pairs: &'a [Pair],
    /// `None` without the meanings: then what is known of the pairs, and what is widely known, is all there is.
    pub reading: Option<&'a Flat>,
}

impl Library<'_> {
    /// Works for one taste: near its direction, and what the company of its titles was made from.
    fn for_taste(
        &self,
        mode: &Mode,
        company: &Company,
        wanted: impl Fn(&WorkNames) -> bool,
    ) -> Vec<i64> {
        let loved = shared(company, &mode.members);
        let fits = |w: i64| self.index.get(w).is_some_and(&wanted);
        let read = pages_of(self.pairs, &loved, fits);
        let towards = quantise(&mode.direction).values;
        let told = self.reading.map_or_else(Vec::new, |reading| {
            let taste = Told {
                vector: &towards,
                // A taste is not of a kind.
                genres: &[],
            };
            works_near(reading, self.index, taste, WEIGHTS, &wanted, POOL)
        });
        together(&[&told, &read], PER_RAIL)
    }
}

/// What a profile might read, the surest reason first. `names` are the titles the reasons may name.
pub fn rails(library: Library<'_>, mine: Mine<'_>, names: &HashMap<i64, String>) -> Vec<Rail> {
    let index = library.index;
    let wanted =
        |w: &WorkNames| !mine.met.contains(&w.id) && (!mine.children || suits_children(&w.genres));
    let mut shown: HashSet<i64> = HashSet::new();
    let mut out = Vec::new();
    let mut add = |rail: Rail, shown: &mut HashSet<i64>| {
        if rail.works.len() >= LEAST {
            shown.extend(rail.works.iter().map(|(id, _)| *id));
            out.push(rail);
        }
    };

    // Known, not guessed: what the films somebody loved were made from.
    let mut from = Vec::new();
    let mut taken = HashSet::new();
    for (title, weight) in mine.weighed {
        if *weight < LIKED || from.len() >= PER_RAIL {
            break;
        }
        for pair in library.pairs.iter().filter(|p| p.title == *title) {
            if index.get(pair.work).is_some_and(&wanted) && taken.insert(pair.work) {
                let said = names.get(title).map(|n| format!("Made into {n}"));
                from.push((pair.work, said));
            }
        }
    }
    let pages = Rail {
        key: "made_from",
        title: "What you loved, on the page".into(),
        works: from,
    };
    add(pages, &mut shown);

    // What is near each taste, in its share.
    {
        let lists: Vec<(f64, Vec<i64>)> = mine
            .modes
            .iter()
            .map(|mode| {
                let fits = |w: &WorkNames| wanted(w) && !shown.contains(&w.id);
                (mode.weight, library.for_taste(mode, mine.company, fits))
            })
            .collect();
        let picked = interleave_by_weight(&lists, PER_RAIL);
        let why = |id: &i64| {
            // The taste it is highest in.
            let place = |list: &Vec<i64>| list.iter().position(|x| x == id);
            let (_, at) = lists
                .iter()
                .enumerate()
                .filter_map(|(at, (_, list))| Some((place(list)?, at)))
                .min()?;
            let like: Vec<&str> = mine.modes[at]
                .members
                .iter()
                .filter_map(|m| names.get(m).map(String::as_str))
                .take(2)
                .collect();
            (!like.is_empty()).then(|| format!("Close to {}, which you loved", like.join(" and ")))
        };
        let near = Rail {
            key: "taste",
            title: "For your taste".into(),
            works: picked.iter().map(|id| (*id, why(id))).collect(),
        };
        add(near, &mut shown);
    }

    // What everybody knows, for somebody the app knows nothing of yet.
    for (key, title, forms) in KNOWN_RAILS {
        let mut known: Vec<&WorkNames> = index
            .works()
            .iter()
            .filter(|w| forms.contains(&w.form) && wanted(w) && !shown.contains(&w.id))
            .collect();
        known.sort_by_cached_key(|w| (index.standing(w.id), w.form));
        let rail = Rail {
            key,
            title: (*title).into(),
            works: known.iter().take(PER_RAIL).map(|w| (w.id, None)).collect(),
        };
        add(rail, &mut shown);
    }
    out
}

const KNOWN_RAILS: &[(&str, &str, &[Form])] = &[
    ("manga", "Widely read manga", &[Form::Manga]),
    ("books", "Books the screen was made from", &[Form::Book]),
    ("comics", "Comics everyone knows", &[Form::Comic]),
    (
        "webtoons",
        "Webtoons and light novels",
        &[Form::Webtoon, Form::LightNovel],
    ),
];

/// The titles [`rails`] may name.
pub fn named(mine: Mine<'_>) -> Vec<i64> {
    let loved = mine.weighed.iter().take_while(|(_, w)| *w >= LIKED);
    let members = mine.modes.iter().flat_map(|m| m.members.iter().take(2));
    loved.map(|(id, _)| *id).chain(members.copied()).collect()
}

/// Of one work, no more than this many: Pride and Prejudice was filmed sixteen times.
const OF_ONE: usize = 3;

/// What the screen made of the works somebody read and liked, not met yet: (title, work). Each work in its turn, the
/// best liked first, with the most seen of what was made of it.
pub fn made_into(pairs: &[Pair], mine: Mine<'_>, k: usize) -> Vec<(i64, i64)> {
    let liked: Vec<i64> = mine
        .weighed
        .iter()
        .take_while(|(_, weight)| *weight >= LIKED)
        .map(|(id, _)| *id)
        .collect();
    let made: Vec<Vec<i64>> = liked
        .iter()
        .map(|work| {
            pairs
                .iter()
                .filter(|p| p.work == *work && !mine.met.contains(&p.title))
                .map(|p| p.title)
                .take(OF_ONE)
                .collect()
        })
        .collect();
    let mut taken = HashSet::new();
    (0..OF_ONE)
        .flat_map(|turn| {
            let of = liked.iter().zip(&made);
            of.filter_map(move |(work, titles)| Some((*titles.get(turn)?, *work)))
        })
        .filter(|(title, _)| taken.insert(*title))
        .take(k)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(id: i64, form: Form, known: i64, genres: &[&str]) -> WorkNames {
        WorkNames {
            id,
            form,
            title: format!("Work {id}"),
            year: None,
            known,
            seen: 0,
            names: vec![],
            makers: vec![],
            genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            audience: None,
        }
    }

    /// Works 1 to 6 lie one way and 11 to 16 the other; the screen made titles 101 to 104 of 1 to 4.
    fn library() -> (WorkIndex, Flat, Vec<Pair>) {
        let mut works = Vec::new();
        let mut flat = Flat::new(2);
        for n in 1..=6 {
            works.push(work(n, Form::Manga, n, &["Family"]));
            works.push(work(n + 10, Form::Book, n, &["Horror"]));
            let off = n as i8 * 4;
            flat.insert(n, &[100, off]).unwrap();
            flat.insert(n + 10, &[off, 100]).unwrap();
        }
        let pairs = (1..=4).map(|n| Pair {
            work: n,
            title: 100 + n,
        });
        (WorkIndex::new(works), flat, pairs.collect())
    }

    #[test]
    fn kinds_say_what_is_alike_and_drama_does_not() {
        let of = |genres: &[&str]| -> Vec<String> { genres.iter().map(|g| (*g).into()).collect() };
        let dark = of(&["Drama", "Horror", "Crime"]);
        assert_eq!(agree(&dark, &of(&["Crime", "Horror"])), 1.0);
        assert_eq!(agree(&dark, &of(&["Drama", "Romance"])), 0.0);
        assert_eq!(agree(&dark, &of(&["Crime", "Romance"])), 0.5);
        assert_eq!(agree(&dark, &of(&["Drama", "Animation"])), 0.5);
        assert_eq!(agree(&of(&["Children"]), &of(&["Family"])), 1.0);

        // Of two as near, the one of its kinds.
        let index = WorkIndex::new(vec![
            work(1, Form::Manga, 9, &["Romance"]),
            work(2, Form::Manga, 9, &["Crime", "Horror"]),
        ]);
        let mut flat = Flat::new(2);
        flat.insert(1, &[100, 1]).unwrap();
        flat.insert(2, &[100, 2]).unwrap();
        let told = Told {
            vector: &[100, 0],
            genres: &dark,
        };
        assert_eq!(
            works_near(&flat, &index, told, WEIGHTS, |_| true, 9),
            [2, 1]
        );
        let blind = Weights {
            known: 0.05,
            kinds: 0.0,
        };
        assert_eq!(works_near(&flat, &index, told, blind, |_| true, 9), [1, 2]);
    }

    fn ids(rail: &Rail) -> Vec<i64> {
        rail.works.iter().map(|(id, _)| *id).collect()
    }

    #[test]
    fn what_was_loved_on_screen_leads_to_its_page_and_to_what_is_like_it() {
        let (index, flat, pairs) = library();
        let mode = |direction, weight, members: &[i64]| Mode {
            direction,
            weight,
            members: members.to_vec(),
        };
        let modes = [
            mode(vec![1.0, 0.0], 0.3, &[101]),
            mode(vec![0.0, 1.0], 0.7, &[105, 102]),
        ];
        let weighed = [(101, 1.6), (102, 1.0), (103, 0.9), (104, 0.5), (105, 0.2)];
        let met: HashSet<i64> = [101, 102, 103, 104, 105, 11].into();
        let company = Company::new();
        let mine = Mine {
            modes: &modes,
            met: &met,
            weighed: &weighed,
            company: &company,
            children: false,
        };
        assert_eq!(named(mine), [101, 102, 103, 104, 101, 105, 102]);
        let names = [(101, "The Harbour".to_owned()), (105, "Fog".to_owned())].into();
        let known = Library {
            index: &index,
            pairs: &pairs,
            reading: Some(&flat),
        };
        let shown = rails(known, mine, &names);
        assert_eq!(ids(&shown[0]), [1, 2, 3, 4]);
        assert_eq!(
            shown[0].works[0].1.as_deref(),
            Some("Made into The Harbour")
        );
        // Mostly of the heavier taste, never what was met or is shown already, and each saying whose taste it is.
        assert_eq!(shown[1].key, "taste");
        let near = ids(&shown[1]);
        assert_eq!(near.len(), 7);
        assert!(near[0] > 11 && !near.contains(&11) && !near.contains(&1));
        assert_eq!(
            shown[1].works[0].1.as_deref(),
            Some("Close to Fog, which you loved")
        );
        assert_eq!(shown.len(), 2, "nothing left for the others");

        // For a child, none of the frightening ones.
        let child = Mine {
            children: true,
            ..mine
        };
        assert!(rails(known, child, &names)
            .iter()
            .all(|r| ids(r).iter().all(|id| *id < 10)));

        // Nothing known of anybody, and no meanings: what is widely known, by kind.
        let nobody = Mine {
            modes: &[],
            met: &HashSet::new(),
            weighed: &[],
            company: &company,
            children: false,
        };
        let bare = Library {
            reading: None,
            ..known
        };
        let shown = rails(bare, nobody, &HashMap::new());
        let keys: Vec<&str> = shown.iter().map(|r| r.key).collect();
        assert_eq!(keys, ["manga", "books"]);
        assert_eq!(ids(&shown[0]), [6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn what_a_works_film_is_loved_with_was_often_made_from_something_too() {
        // Loved with 101: 104 most, then 103; with 102, 103 as well, which the two share.
        let company: Company = [
            (101, vec![(104, 0.5), (103, 0.4)]),
            (102, vec![(103, 0.4), (900, 0.1)]),
        ]
        .into();
        assert_eq!(shared(&company, &[101]), [104, 103]);
        assert_eq!(shared(&company, &[101, 102]), [103, 104, 900]);
        let (index, flat, pairs) = library();
        assert_eq!(pages_of(&pairs, &[104, 900, 103, 104], |_| true), [4, 3]);
        assert_eq!(pages_of(&pairs, &[104, 103], |w| w != 4), [3]);

        // High in one, or in both.
        assert_eq!(together(&[&[1, 2, 3], &[3, 4]], 9), [3, 1, 2, 4]);
        assert_eq!(together(&[&[1, 2, 3], &[]], 2), [1, 2]);

        // A taste that lies towards 1 to 6, whose title is loved with what 2 was made into.
        let company: Company = [(101, vec![(102, 0.5)])].into();
        let known = Library {
            index: &index,
            pairs: &pairs,
            reading: Some(&flat),
        };
        let mode = Mode {
            direction: vec![1.0, 0.0],
            weight: 1.0,
            members: vec![101],
        };
        let alone = known.for_taste(&mode, &Company::new(), |_| true);
        let with = known.for_taste(&mode, &company, |_| true);
        assert!(alone[0] != 2 && with[0] == 2, "{alone:?} {with:?}");
        assert!(!known.for_taste(&mode, &company, |w| w.id != 2).contains(&2));
    }

    #[test]
    fn what_was_read_leads_to_the_screen() {
        let (_, _, pairs) = library();
        let met: HashSet<i64> = [1, 2, 3, 102].into();
        let mine = Mine {
            modes: &[],
            met: &met,
            weighed: &[(3, 1.0), (2, 0.8), (1, 0.6), (4, 0.4)],
            company: &Company::new(),
            children: false,
        };
        assert_eq!(made_into(&pairs, mine, 9), [(103, 3), (101, 1)]);
        assert_eq!(made_into(&pairs, mine, 1), [(103, 3)]);
        // A work filmed many times takes its turn, and no more than three of them.
        let many: Vec<Pair> = [(3, 201), (3, 202), (3, 203), (3, 204), (1, 101), (1, 201)]
            .map(|(work, title)| Pair { work, title })
            .into();
        let of_each = [(201, 3), (101, 1), (202, 3), (203, 3)];
        assert_eq!(made_into(&many, mine, 9), of_each);
    }
}
