//! Every work by its names and its makers.
//!
//! The films' search asks an index on disk, because there are millions of them. Here every name can be looked at: the
//! words of a query are first looked up among the words any name uses (exactly, as a beginning, or misspelt), and then
//! each name is a short list of numbers to compare.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use filename_parser::distance::distance;
use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::WorkNames;
use sinephile_vector_index::Neighbour;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// Words that say which kind of thing to read is asked for.
const FORMS: &[(&str, &[Form])] = &[
    ("light novels", &[Form::LightNovel]),
    ("light novel", &[Form::LightNovel]),
    ("graphic novels", &[Form::Comic]),
    ("graphic novel", &[Form::Comic]),
    ("comic books", &[Form::Comic]),
    ("comic book", &[Form::Comic]),
    ("mangas", &[Form::Manga]),
    ("manga", &[Form::Manga]),
    ("webtoons", &[Form::Webtoon]),
    ("webtoon", &[Form::Webtoon]),
    ("webcomics", &[Form::Webtoon]),
    ("webcomic", &[Form::Webtoon]),
    ("manhwa", &[Form::Webtoon]),
    ("manhua", &[Form::Webtoon]),
    ("comics", &[Form::Comic, Form::Webtoon]),
    ("comic", &[Form::Comic, Form::Webtoon]),
    ("novels", &[Form::Book, Form::LightNovel]),
    ("novel", &[Form::Book, Form::LightNovel]),
    ("books", &[Form::Book, Form::LightNovel]),
    ("book", &[Form::Book, Form::LightNovel]),
];
/// And those around them that say nothing: "books by", "manga about", "the best comics".
const AROUND: &[&str] = &[
    "a",
    "about",
    "an",
    "any",
    "best",
    "by",
    "from",
    "good",
    "like",
    "of",
    "read",
    "some",
    "something",
    "the",
    "to",
    "where",
    "with",
];

/// How near in meaning a work has to be to a query to be shown for it.
const NEAR: f32 = 0.42;

/// Why a work was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Because {
    /// It is called that.
    Name,
    /// Somebody of that name made it.
    Maker,
    /// It is about that.
    Meaning,
    /// It is one of the kind asked for.
    Form,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub id: i64,
    pub because: Because,
}

/// What a query asks for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Asked {
    /// Only these, when it says so: "books by", "manga about".
    pub forms: Vec<Form>,
    /// The rest of it.
    pub rest: String,
}

/// What a file says it is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Guess {
    /// Its series or title, the likeliest first.
    pub names: Vec<String>,
    pub makers: Vec<String>,
    pub year: Option<i64>,
    /// Words rather than pictures.
    pub prose: bool,
    /// Its form, when it says.
    pub form: Option<Form>,
}

/// A name or a maker, as numbers of the words in it.
struct Words {
    of: u32,
    maker: bool,
    words: Vec<u32>,
}

pub struct WorkIndex {
    works: Vec<WorkNames>,
    at: HashMap<i64, usize>,
    /// Each work's place among those of its form.
    standing: Vec<usize>,
    /// Each word used anywhere, once.
    words: Vec<Box<str>>,
    said: Vec<Words>,
    /// Whole names, and whose they are.
    named: HashMap<Box<str>, Vec<u32>>,
    /// The same of the names with a long vowel marked, [`short`]ened.
    long: HashMap<Box<str>, Vec<u32>>,
}

/// Lower case, without accents or marks, words a space apart. "Kiki's" is one word, and "&" is "and".
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.nfd().filter(|c| !is_combining_mark(*c)) {
        if c.is_alphanumeric() {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.extend(c.to_lowercase());
        } else if c == '&' {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str("and");
            space = true;
        } else if !matches!(c, '\'' | '’' | '‘' | '`') {
            space = true;
        }
    }
    out
}

/// A Japanese name's long vowels made short, however they were spelt: "Zunōsen" here is "Zunousen" on half of all files.
fn short(name: &str) -> String {
    name.replace("ou", "o")
        .replace("oo", "o")
        .replace("uu", "u")
}

/// Without "the" or "a" before it, which files leave out and catalogues do not.
fn core(name: &str) -> &str {
    ["the ", "a ", "an "]
        .iter()
        .find_map(|t| name.strip_prefix(t))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(name)
}

/// Whether two makers' names are one person's: the same words, in whichever order ("Urasawa Naoki"), or the same last
/// word and first letter ("J. London").
pub fn same_person(a: &str, b: &str) -> bool {
    let (a, b) = (plain(a), plain(b));
    let words = |t: &str| -> Vec<String> { t.split(' ').map(str::to_owned).collect() };
    let (mut one, mut two) = (words(&a), words(&b));
    let first = |w: &[String]| w.first().and_then(|w| w.chars().next());
    if one.len() > 1 && two.len() > 1 && one.last() == two.last() && first(&one) == first(&two) {
        return true;
    }
    one.sort_unstable();
    two.sort_unstable();
    !a.is_empty() && one == two
}

/// What a query asks for, when it says what kind of thing.
pub fn asked(query: &str) -> Asked {
    let mut rest = format!(" {} ", plain(query));
    let mut forms: Vec<Form> = Vec::new();
    for (word, of) in FORMS {
        let word = format!(" {word} ");
        if let Some(at) = rest.find(&word) {
            rest.replace_range(at..at + word.len(), " ");
            forms.extend(
                of.iter()
                    .filter(|f| !forms.contains(f))
                    .copied()
                    .collect::<Vec<_>>(),
            );
        }
    }
    if forms.is_empty() {
        return Asked {
            forms,
            rest: rest.trim().to_owned(),
        };
    }
    let words: Vec<&str> = rest.split_whitespace().collect();
    let from = words
        .iter()
        .position(|w| !AROUND.contains(w))
        .unwrap_or(words.len());
    Asked {
        forms,
        rest: words[from..].join(" "),
    }
}

/// Of how widely a work is known, from 0 to 1. The best known has a page in some 150 languages.
fn known(work: &WorkNames) -> f32 {
    ((1 + work.known.max(0)) as f32).ln() / 160f32.ln()
}

/// Each work's place among those of its form, the best known first. Books are here because films were made of them, so
/// they stand by how many saw the film: by the encyclopaedias that tell of them, the Bible is the first nine.
fn standings(works: &[WorkNames]) -> Vec<usize> {
    let mut all: Vec<usize> = (0..works.len()).collect();
    all.sort_by_key(|i| {
        let w = &works[*i];
        let seen = if w.form == Form::Book { w.seen } else { 0 };
        (Reverse(seen), Reverse(w.known), w.id)
    });
    let mut out = vec![0; works.len()];
    let mut before: HashMap<Form, usize> = HashMap::new();
    for i in all {
        let place = before.entry(works[i].form).or_default();
        out[i] = *place;
        *place += 1;
    }
    out
}

impl WorkIndex {
    /// How many of its form are better known than a work. In this order every kind takes its turn.
    pub fn standing(&self, id: i64) -> usize {
        self.at.get(&id).map_or(usize::MAX, |i| self.standing[*i])
    }

    pub fn new(works: Vec<WorkNames>) -> Self {
        let mut index = Self {
            at: works.iter().enumerate().map(|(i, w)| (w.id, i)).collect(),
            standing: standings(&works),
            works: Vec::new(),
            words: Vec::new(),
            said: Vec::new(),
            named: HashMap::new(),
            long: HashMap::new(),
        };
        let mut numbers: HashMap<Box<str>, u32> = HashMap::new();
        for (i, work) in works.iter().enumerate() {
            let of = i as u32;
            let mut seen: HashSet<String> = HashSet::new();
            let names = std::iter::once(&work.title).chain(&work.names);
            let all = names
                .map(|n| (n, false))
                .chain(work.makers.iter().map(|m| (m, true)));
            for (written, maker) in all {
                let name = plain(written);
                if name.is_empty() || (!maker && !seen.insert(name.clone())) {
                    continue;
                }
                let words = name
                    .split(' ')
                    .map(|w| {
                        *numbers.entry(w.into()).or_insert_with(|| {
                            index.words.push(w.into());
                            (index.words.len() - 1) as u32
                        })
                    })
                    .collect();
                if !maker {
                    let whose = index.named.entry(core(&name).into()).or_default();
                    if whose.last() != Some(&of) {
                        whose.push(of);
                    }
                    if written.contains(['ō', 'ū', 'Ō', 'Ū']) {
                        let whose = index.long.entry(short(core(&name)).into()).or_default();
                        whose.push(of);
                    }
                }
                index.said.push(Words { of, maker, words });
            }
        }
        index.works = works;
        index
    }

    pub fn len(&self) -> usize {
        self.works.len()
    }

    pub fn is_empty(&self) -> bool {
        self.works.is_empty()
    }

    pub fn works(&self) -> &[WorkNames] {
        &self.works
    }

    pub fn get(&self, id: i64) -> Option<&WorkNames> {
        self.at.get(&id).map(|i| &self.works[*i])
    }

    /// What a query is for: by name and maker first, and then by what it is about, from `meaning`, the works nearest
    /// to it, the nearest first.
    pub fn find(&self, query: &str, meaning: &[Neighbour], limit: usize) -> Vec<Found> {
        let whole = plain(query);
        let asked = asked(query);
        let mut best: HashMap<u32, (f32, Because)> = HashMap::new();
        // "The Jungle Book" is a name, and "books by Kipling" is a book by Kipling.
        self.score(&whole, None, &mut best);
        if !asked.forms.is_empty() && !asked.rest.is_empty() {
            self.score(&asked.rest, Some(&asked.forms), &mut best);
        }
        let mut called: Vec<(u32, f32, Because)> =
            best.into_iter().map(|(w, (s, b))| (w, s, b)).collect();
        called.sort_by(|a, b| {
            b.1.total_cmp(&a.1).then_with(|| {
                self.works[a.0 as usize]
                    .id
                    .cmp(&self.works[b.0 as usize].id)
            })
        });
        let mut found: Vec<Found> = called
            .into_iter()
            .map(|(work, _, because)| Found {
                id: self.works[work as usize].id,
                because,
            })
            .collect();
        let mut there: HashSet<i64> = found.iter().map(|f| f.id).collect();

        let of_form = |id: i64| {
            self.get(id)
                .is_some_and(|w| asked.forms.is_empty() || asked.forms.contains(&w.form))
        };
        for near in meaning {
            if 1.0 - near.distance >= NEAR
                && of_form(near.media_item_id)
                && there.insert(near.media_item_id)
            {
                found.push(Found {
                    id: near.media_item_id,
                    because: Because::Meaning,
                });
            }
        }
        if !asked.forms.is_empty() && asked.rest.is_empty() {
            let mut all: Vec<&WorkNames> = self
                .works
                .iter()
                .filter(|w| asked.forms.contains(&w.form) && !there.contains(&w.id))
                .collect();
            all.sort_by_key(|w| (self.standing(w.id), w.form));
            found.extend(all.iter().take(limit).map(|w| Found {
                id: w.id,
                because: Because::Form,
            }));
        }
        found.truncate(limit);
        found
    }

    /// Whether what was typed is a work's name, whole.
    pub fn is_called(&self, id: i64, query: &str) -> bool {
        let whole = plain(query);
        let name = core(&whole);
        let Some(work) = self.get(id).filter(|_| !name.is_empty()) else {
            return false;
        };
        let names = std::iter::once(&work.title).chain(&work.names);
        names.into_iter().any(|n| core(&plain(n)) == name)
    }

    /// How well every name and maker answers a query, kept where it is better than what is there.
    fn score(&self, query: &str, forms: Option<&[Form]>, best: &mut HashMap<u32, (f32, Because)>) {
        let asked: Vec<&str> = query.split(' ').filter(|w| !w.is_empty()).collect();
        if asked.is_empty() || asked.len() > 24 {
            return;
        }
        // For each word asked, the words it may be and how surely.
        let may_be: Vec<HashMap<u32, f32>> = asked
            .iter()
            .enumerate()
            .map(|(i, word)| self.may_be(word, i + 1 == asked.len()))
            .collect();
        if may_be.iter().any(HashMap::is_empty) {
            return;
        }
        for said in &self.said {
            let work = &self.works[said.of as usize];
            if said.words.len() < asked.len() || forms.is_some_and(|f| !f.contains(&work.form)) {
                continue;
            }
            let mut sure = 0.0;
            for options in &may_be {
                let word = said.words.iter().filter_map(|w| options.get(w));
                let Some(most) = word.copied().reduce(f32::max) else {
                    sure = -1.0;
                    break;
                };
                sure += most;
            }
            if sure < 0.0 {
                continue;
            }
            let share = asked.len() as f32 / said.words.len() as f32;
            let whole = if said.maker { 0.9 } else { 1.0 };
            // Said in full, it is what was meant, however little known.
            let all = if share >= 1.0 { 0.25 } else { 0.0 };
            let score = sure / asked.len() as f32 * (0.55 + 0.45 * share) * whole
                + all
                + 0.35 * known(work);
            let because = if said.maker {
                Because::Maker
            } else {
                Because::Name
            };
            let kept = best.entry(said.of).or_insert((score, because));
            if score > kept.0 {
                *kept = (score, because);
            }
        }
    }

    /// The words one asked for may be: itself, one it begins, or one it misspells.
    fn may_be(&self, asked: &str, last: bool) -> HashMap<u32, f32> {
        let long = asked.chars().count();
        let edits = match long {
            0..=3 => 0,
            4..=6 => 1,
            _ => 2,
        };
        let mut found = HashMap::new();
        for (i, word) in self.words.iter().enumerate() {
            let word: &str = word;
            let sure = if word == asked {
                1.0
            } else if last && long >= 2 && word.starts_with(asked) {
                // Still being written.
                0.8
            } else if edits > 0 && word.is_ascii() {
                match distance(asked.as_bytes(), word.as_bytes(), edits) {
                    Some(1) => 0.55,
                    Some(_) => 0.45,
                    None => continue,
                }
            } else {
                continue;
            };
            found.insert(i as u32, sure);
        }
        // A word that is one is not another misspelt.
        if found.values().any(|s| *s >= 0.8) {
            found.retain(|_, s| *s >= 0.8);
        }
        found
    }

    /// The work a file is, if the catalogue has it and nothing the file says speaks against it. A wrong series is worse
    /// than none: one with no answer keeps the names it came with.
    pub fn the_one(&self, guess: &Guess) -> Option<i64> {
        for name in &guess.names {
            let name = plain(name);
            for name in forms_of(&name) {
                let whose = self
                    .named
                    .get(core(name))
                    .or_else(|| self.long.get(short(core(name)).as_str()))
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let mut best: Option<(f32, u32)> = None;
                for of in whose {
                    let Some(score) = self.suits(guess, &self.works[*of as usize]) else {
                        continue;
                    };
                    if best.is_none_or(|(most, _)| score > most) {
                        best = Some((score, *of));
                    }
                }
                if let Some((_, of)) = best {
                    return Some(self.works[of as usize].id);
                }
            }
        }
        None
    }

    /// How well a work of the right name suits what else a file says. `None` when it is another of that name.
    fn suits(&self, guess: &Guess, work: &WorkNames) -> Option<f32> {
        let theirs = !guess.makers.is_empty()
            && work
                .makers
                .iter()
                .any(|m| guess.makers.iter().any(|g| same_person(m, g)));
        let strangers = !guess.makers.is_empty() && !work.makers.is_empty() && !theirs;
        if guess.prose != work.form.is_prose() {
            return None;
        }
        // A book is known by who wrote it. Of a comic many hands may be named, or the wrong ones.
        if guess.prose && strangers {
            return None;
        }
        let years = match (guess.year, work.year) {
            (Some(a), Some(b)) => a - b,
            _ => 0,
        };
        // A file's year is its edition's, and a series runs for decades; but nothing is read before it was made.
        if !theirs && years < -2 {
            return None;
        }
        let mut score = known(work);
        if theirs {
            score += 2.0;
        }
        if strangers {
            score -= 0.6;
        }
        match guess.form {
            Some(form) if form == work.form => score += 0.8,
            Some(_) => score -= 0.4,
            None => {}
        }
        Some(score)
    }
}

/// A name whole, and without what a file adds to it: "The Lamp: A Novel".
fn forms_of(name: &str) -> impl Iterator<Item = &str> {
    let short = [
        " a novel",
        " the novel",
        " a memoir",
        " the manga",
        " manga",
        " the graphic novel",
        " omnibus",
        " complete",
    ]
    .iter()
    .find_map(|end| name.strip_suffix(end));
    std::iter::once(name).chain(short)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(id: i64, form: Form, title: &str, names: &[&str], makers: &[&str]) -> WorkNames {
        WorkNames {
            id,
            form,
            title: title.into(),
            year: Some(1990),
            known: 10,
            seen: 0,
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            makers: makers.iter().map(|n| (*n).to_owned()).collect(),
            genres: vec![],
            audience: None,
        }
    }

    fn index() -> WorkIndex {
        WorkIndex::new(vec![
            work(
                1,
                Form::Manga,
                "Harbour Lights",
                &["港の灯", "Minato no Akari"],
                &["Hana Mori"],
            ),
            work(2, Form::Manga, "Lights Out", &[], &["Naoki Tanaka"]),
            work(3, Form::Book, "The Lamp Book", &[], &["Ada Novelist"]),
            work(4, Form::Book, "Harbour Lights", &[], &["Ada Novelist"]),
            work(5, Form::Comic, "Kiki’s Café & Co.", &[], &["Bo Drawn"]),
            WorkNames {
                known: 100,
                ..work(6, Form::Manga, "Harbour", &[], &["Naoki Tanaka"])
            },
        ])
    }

    fn ids(found: &[Found]) -> Vec<i64> {
        found.iter().map(|f| f.id).collect()
    }

    fn find(query: &str) -> Vec<i64> {
        ids(&index().find(query, &[], 20))
    }

    #[test]
    fn a_work_is_called_by_its_whole_name_and_no_less() {
        let index = index();
        for name in ["Harbour Lights", "the harbour LIGHTS", "minato no akari"] {
            assert!(index.is_called(1, name), "{name}");
        }
        for name in ["harbour", "Lights Out", "", "the"] {
            assert!(!index.is_called(1, name), "{name}");
        }
        assert!(!index.is_called(99, "Harbour Lights"));
    }

    #[test]
    fn a_work_is_found_by_any_of_its_names_however_they_are_written() {
        assert_eq!(find("harbour lights"), [1, 4]);
        assert_eq!(find("Minato no Akari"), [1]);
        assert_eq!(find("港の灯"), [1]);
        assert_eq!(find("kikis cafe and co"), [5]);
        // Begun, and misspelt.
        assert_eq!(find("harbour li"), [1, 4]);
        assert_eq!(find("harbor lihgts"), [1, 4]);
        // Two names have the word; one is the word, and widely known.
        assert_eq!(find("harbour"), [6, 1, 4]);
        assert_eq!(find("nothing of the kind"), [0; 0]);
        assert_eq!(find(""), [0; 0]);
    }

    #[test]
    fn of_several_names_the_nearest_says_how_near_it_is() {
        let long = "Harbour Lights and the Long Cold Winter of the North";
        let index = WorkIndex::new(vec![
            work(
                1,
                Form::Manga,
                "Harbour Lights",
                &[long],
                &["Harbour Lights Studio"],
            ),
            work(2, Form::Manga, "Harbour Lights Again", &[], &[]),
        ]);
        let found = index.find("harbour lights", &[], 20);
        assert_eq!(ids(&found), [1, 2]);
        assert_eq!(found[0].because, Because::Name);
    }

    #[test]
    fn who_made_it_and_what_kind_it_is_can_be_asked_for() {
        let index = index();
        let found = index.find("tanaka", &[], 9);
        assert_eq!(ids(&found), [6, 2]);
        assert!(found.iter().all(|f| f.because == Because::Maker));
        assert_eq!(find("manga by naoki tanaka"), [6, 2]);
        assert_eq!(find("books by ada novelist"), [3, 4]);
        // A name with the word in it is still a name.
        assert_eq!(find("the lamp book"), [3]);
        // Nothing but the kind: the best known of it.
        assert_eq!(find("manga"), [6, 1, 2]);
        assert_eq!(
            asked("the best light novels about cooking"),
            Asked {
                forms: vec![Form::LightNovel],
                rest: "cooking".into()
            }
        );
        assert_eq!(asked("cooking").rest, "cooking");
    }

    #[test]
    fn what_it_is_about_comes_after_what_it_is_called() {
        let near = |id, distance| Neighbour {
            media_item_id: id,
            distance,
        };
        let meaning = [near(5, 0.2), near(1, 0.3), near(3, 0.4), near(2, 0.95)];
        let index = index();
        let found = index.find("harbour lights", &meaning, 9);
        assert_eq!(ids(&found), [1, 4, 5, 3]);
        assert_eq!(found[2].because, Because::Meaning);
        assert_eq!(ids(&index.find("a manga about lamps", &meaning, 9)), [1]);
        assert_eq!(index.find("harbour lights", &meaning, 2).len(), 2);
    }

    #[test]
    fn a_file_is_the_work_it_says_and_not_another_of_the_name() {
        let index = index();
        let guess = |name: &str, makers: &[&str], prose: bool| Guess {
            names: vec![name.into()],
            makers: makers.iter().map(|m| (*m).to_owned()).collect(),
            prose,
            ..Guess::default()
        };
        assert_eq!(index.the_one(&guess("Harbour Lights", &[], false)), Some(1));
        assert_eq!(index.the_one(&guess("Harbour Lights", &[], true)), Some(4));
        assert_eq!(
            index.the_one(&guess("Harbour Lights: A Novel", &["Novelist, Ada"], true)),
            Some(4)
        );
        // A book of the same name by somebody else is another book.
        assert_eq!(
            index.the_one(&guess("Harbour Lights", &["Else, Some"], true)),
            None
        );
        assert_eq!(
            index.the_one(&guess("Lamp Book", &["A. Novelist"], true)),
            Some(3)
        );
        assert_eq!(index.the_one(&guess("Harbour Light", &[], false)), None);
        let early = Guess {
            year: Some(1950),
            ..guess("Harbour Lights", &[], false)
        };
        assert_eq!(
            index.the_one(&early),
            None,
            "forty years before it was made"
        );
        let second = Guess {
            names: vec!["Nothing".into(), "Lights Out".into()],
            ..Guess::default()
        };
        assert_eq!(index.the_one(&second), Some(2));
        // Of three by one name, the one whose maker the file says, wherever it stands; then the kind it says it is.
        let three = [(1, "Ada One"), (2, "Bo Two"), (3, "Cy Three")];
        let index = WorkIndex::new(
            three
                .map(|(id, by)| {
                    let form = [Form::Comic, Form::Manga, Form::Webtoon][id as usize - 1];
                    work(id, form, "The Ferry", &[], &[by])
                })
                .to_vec(),
        );
        for (id, by) in three {
            assert_eq!(
                index.the_one(&guess("The Ferry", &[by], false)),
                Some(id),
                "{by}"
            );
        }
        let manga = Guess {
            form: Some(Form::Manga),
            ..guess("The Ferry", &[], false)
        };
        assert_eq!(index.the_one(&manga), Some(2));
    }

    #[test]
    fn a_long_vowel_is_found_however_it_is_spelt() {
        let index = WorkIndex::new(vec![
            work(1, Form::Manga, "The Lighthouse", &["Tōdai no Hikari"], &[]),
            work(2, Form::Manga, "Soul Food", &[], &[]),
        ]);
        let the_one = |name: &str| {
            index.the_one(&Guess {
                names: vec![name.into()],
                ..Guess::default()
            })
        };
        for spelt in [
            "Tōdai no Hikari",
            "Todai no Hikari",
            "Toudai no Hikari",
            "Toodai no Hikari",
        ] {
            assert_eq!(the_one(spelt), Some(1), "{spelt}");
        }
        // An English name has no long vowels to shorten.
        assert_eq!(the_one("Sol Fod"), None);
    }

    #[test]
    fn the_same_person_is_written_in_several_ways() {
        assert!(same_person("Urasawa Naoki", "Naoki Urasawa"));
        assert!(same_person("J. London", "Jack London"));
        assert!(same_person("Novelist, Ada", "Ada Novelist"));
        assert!(!same_person("Ada Novelist", "Ben Novelist"));
        assert!(!same_person("", ""));
    }
}
