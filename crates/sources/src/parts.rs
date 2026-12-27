//! What the person's own sources have of a work to read (Phase 26): every part they offer, in the language wanted, put
//! among the parts already known.
//!
//! No catalogue lists a manga's chapters, so a source is asked for all of them at once and what it says is the list.
//! Two sources, or a source and a file on this PC, that have the same chapter have one part between them.

use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::{in_order, Numbers, Part};
use source_protocol::{MediaKind, MediaQuery, SourceCandidate, Transport};

/// One part, from one source, in one language.
#[derive(Debug, Clone, PartialEq)]
pub struct Offered {
    pub numbers: Numbers,
    /// "Chapter 12: The Ferry".
    pub name: String,
    /// `None` where the source does not say.
    pub language: Option<String>,
    /// The volume it is printed in, where the source says.
    pub volume: Option<f64>,
    pub candidate: SourceCandidate,
}

/// What a source is asked: the work, by its name and its number on AniList. What it answers is its parts.
pub fn query(title: &str, year: Option<i64>, anilist: Option<i64>, form: Form) -> MediaQuery {
    let mut q = MediaQuery::film(title, year.and_then(|y| u16::try_from(y).ok()));
    q.kind = MediaKind::Chapter;
    q.ids.anilist = anilist.and_then(|id| u64::try_from(id).ok());
    q.form = Some(match form {
        Form::Manga => source_protocol::Form::Manga,
        Form::Webtoon => source_protocol::Form::Webtoon,
        Form::Comic => source_protocol::Form::Comic,
        Form::LightNovel => source_protocol::Form::LightNovel,
        Form::Book => source_protocol::Form::Book,
    });
    q
}

/// "3", "10.5".
fn number(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{n:.0}")
    } else {
        format!("{n}")
    }
}

/// A number as it is kept: to the hundredth.
fn kept(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}

fn told(work: &str, form: Form, c: SourceCandidate) -> Offered {
    let (volume, chapter) = (c.part.volume.map(kept), c.part.chapter.map(kept));
    // Which volume a manga's chapter is in changes nothing about which chapter it is, and sources differ: some never
    // say, and none does of the newest. An American series starts its issues from one again in every volume.
    let numbers = Numbers {
        volume: volume.filter(|_| chapter.is_none() || form == Form::Comic),
        chapter,
    };
    let one = match form {
        Form::Comic => "Issue",
        _ => "Chapter",
    };
    let whole = match (volume, chapter) {
        (_, Some(n)) => format!("{one} {}", number(n)),
        (Some(n), None) => format!("Volume {}", number(n)),
        (None, None) => String::new(),
    };
    let own = c.title.trim();
    let same = |other: &str| own.eq_ignore_ascii_case(other);
    let name = match whole.is_empty() {
        true => own.to_owned(),
        false if own.is_empty() || same(work) || same(&whole) => whole,
        // Some give the number in the name as well.
        false if own.to_lowercase().starts_with(&whole.to_lowercase()) => own.to_owned(),
        false => format!("{whole}: {own}"),
    };
    Offered {
        numbers,
        name,
        language: c.languages.first().cloned(),
        volume,
        candidate: c,
    }
}

/// What was found, one of each part in each language: from the first source in `order` that has it, the person's own
/// order. What travels peer to peer is left out: a book is opened whole, and no swarm sends one page.
pub fn offered(
    work: &str,
    form: Form,
    found: Vec<SourceCandidate>,
    order: &[&str],
) -> Vec<Offered> {
    let place = |c: &SourceCandidate| {
        let from = c.provenance.backend.as_str();
        order
            .iter()
            .position(|id| *id == from)
            .unwrap_or(usize::MAX)
    };
    let mut found: Vec<SourceCandidate> = found
        .into_iter()
        .filter(|c| c.transport == Transport::Http)
        .collect();
    found.sort_by_key(place);
    let mut out: Vec<Offered> = Vec::with_capacity(found.len());
    let mut seen = std::collections::HashSet::new();
    for one in found.into_iter().map(|c| told(work, form, c)) {
        // Parts without a number are told apart by their names.
        let unnumbered = (one.numbers == Numbers::default()).then(|| one.name.to_lowercase());
        let bits = |n: Option<f64>| n.map(f64::to_bits);
        let which = (
            bits(one.numbers.volume),
            bits(one.numbers.chapter),
            unnumbered,
            one.language.clone(),
        );
        if seen.insert(which) {
            out.push(one);
        }
    }
    out
}

/// The languages a work is offered in, the one with the most parts first.
pub fn languages(offered: &[Offered]) -> Vec<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for language in offered.iter().filter_map(|o| o.language.as_ref()) {
        match counts.iter_mut().find(|(l, _)| l == language) {
            Some((_, n)) => *n += 1,
            None => counts.push((language.clone(), 1)),
        }
    }
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    counts.into_iter().map(|(l, _)| l).collect()
}

/// The language to read in: the one asked for, or English, or the one there is most of; a "pt" is as good as "pt-BR"
/// where that is what there is.
pub fn language(offered: &[Offered], wanted: Option<&str>) -> Option<String> {
    let all = languages(offered);
    let base = |l: &str| l.split('-').next().unwrap_or(l).to_lowercase();
    [wanted, Some("en")]
        .into_iter()
        .flatten()
        .find_map(|w| {
            all.iter()
                .find(|l| l.eq_ignore_ascii_case(w))
                .or_else(|| all.iter().find(|l| base(l) == base(w)))
        })
        .or(all.first())
        .cloned()
}

/// Whether two numbers are of one part. A chapter is itself whether or not its volume is given.
fn same(a: Numbers, b: Numbers) -> bool {
    match (a.chapter, b.chapter) {
        (Some(x), Some(y)) => {
            x == y && (a.volume.is_none() || b.volume.is_none() || a.volume == b.volume)
        }
        (None, None) => a.volume == b.volume && a.volume.is_some(),
        _ => false,
    }
}

/// Which of what is offered a part is, in a language.
pub fn of<'a>(offered: &'a [Offered], part: &Part, language: Option<&str>) -> Option<&'a Offered> {
    offered
        .iter()
        .filter(|o| o.language.is_none() || o.language.as_deref() == language)
        .find(|o| {
            same(o.numbers, part.numbers)
                || (o.numbers == Numbers::default()
                    && part.numbers == Numbers::default()
                    && o.name.eq_ignore_ascii_case(&part.name))
        })
}

/// A part of a work, and where it can be had from.
#[derive(Debug, Clone, PartialEq)]
pub struct Together {
    /// Its id is below nought until somebody opens it: a list of a thousand chapters is not a thousand things in the
    /// catalogue.
    pub part: Part,
    pub offered: Option<Offered>,
}

/// The parts known of and the parts offered, as one list in order. A chapter of a volume that is on this PC is not
/// listed again beside it.
pub fn together(parts: Vec<Part>, offered: &[Offered], language: Option<&str>) -> Vec<Together> {
    let volumes_here: Vec<f64> = parts
        .iter()
        .filter(|p| p.file.is_some() && p.numbers.chapter.is_none())
        .filter_map(|p| p.numbers.volume)
        .collect();
    let mut all: Vec<Together> = parts
        .into_iter()
        .map(|part| Together {
            offered: of(offered, &part, language).cloned(),
            part,
        })
        .collect();
    let known: Vec<Numbers> = all.iter().map(|t| t.part.numbers).collect();
    let new = offered
        .iter()
        .filter(|o| o.language.is_none() || o.language.as_deref() == language)
        .filter(|o| {
            let numbered = o.numbers != Numbers::default();
            let is_known = match numbered {
                true => known.iter().any(|n| same(*n, o.numbers)),
                false => all.iter().any(|t| t.offered.as_ref() == Some(o)),
            };
            let printed_here =
                o.numbers.chapter.is_some() && o.volume.is_some_and(|v| volumes_here.contains(&v));
            !is_known && !printed_here
        })
        .zip(1..)
        .map(|(o, n)| Together {
            part: Part {
                id: -n,
                numbers: o.numbers,
                name: o.name.clone(),
                file: None,
                place: None,
                finished: false,
            },
            offered: Some(o.clone()),
        })
        .collect::<Vec<_>>();
    all.extend(new);
    in_order(&mut all, |t| {
        let printed = t.offered.as_ref().and_then(|o| o.volume);
        (t.part.numbers, printed)
    });
    all
}

/// What a list kept elsewhere says was read, "to chapter 120" or "to volume 9", is read of what is offered too. A part
/// somebody has opened here speaks for itself.
pub fn read_as_far(all: &mut [Together], chapter: i64, volume: i64) {
    let within = |n: Option<f64>, to: i64| n.is_some_and(|n| n <= to as f64);
    for one in all.iter_mut().filter(|t| t.part.id < 0) {
        let Numbers {
            volume: of,
            chapter: n,
        } = one.part.numbers;
        let printed = one.offered.as_ref().and_then(|o| o.volume);
        // Issues that begin again in every volume are counted by volume only.
        one.part.finished = (of.is_none() && within(n, chapter)) || within(of.or(printed), volume);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sinephile_persistence::repositories::PartFile;
    use source_protocol::PartNumbers;

    fn one(
        from: &str,
        title: &str,
        volume: Option<f64>,
        chapter: Option<f64>,
        lang: &str,
    ) -> SourceCandidate {
        let json = serde_json::json!({
            "key": format!("{from}-{title}-{chapter:?}"), "title": title, "transport": "http",
            "languages": [lang]
        });
        let mut c: SourceCandidate = serde_json::from_value(json).unwrap();
        c.provenance.backend = from.into();
        c.part = PartNumbers { volume, chapter };
        c
    }

    fn at(volume: Option<f64>, chapter: Option<f64>) -> Numbers {
        Numbers { volume, chapter }
    }

    fn part(id: i64, numbers: Numbers, name: &str, here: bool) -> Part {
        Part {
            id,
            numbers,
            name: name.into(),
            file: here.then(|| PartFile {
                id,
                path: String::new(),
                size: 1,
                fetched: false,
            }),
            place: None,
            finished: false,
        }
    }

    fn names(list: &[Together]) -> Vec<&str> {
        list.iter().map(|t| t.part.name.as_str()).collect()
    }

    #[test]
    fn the_first_source_in_the_persons_order_has_a_chapter_and_the_next_what_it_lacks() {
        let found = vec![
            one("addon:b", "The Ferry", None, Some(1.0), "en"),
            one("addon:b", "The Pier", None, Some(2.0), "en"),
            one("addon:a", "Chapter 1", Some(1.0), Some(1.0), "en"),
            one("addon:a", "Hafen", Some(1.0), Some(1.0), "de"),
        ];
        let got = offered(
            "Harbour Lights",
            Form::Manga,
            found,
            &["addon:a", "addon:b"],
        );
        let told: Vec<(&str, &str, Numbers)> = got
            .iter()
            .map(|o| {
                (
                    o.candidate.provenance.backend.as_str(),
                    o.name.as_str(),
                    o.numbers,
                )
            })
            .collect();
        assert_eq!(
            told,
            [
                ("addon:a", "Chapter 1", at(None, Some(1.0))),
                ("addon:a", "Chapter 1: Hafen", at(None, Some(1.0))),
                ("addon:b", "Chapter 2: The Pier", at(None, Some(2.0))),
            ]
        );
    }

    #[test]
    fn an_american_series_keeps_its_volumes_because_its_issues_start_again() {
        let found = vec![
            one("a", "", Some(1.0), Some(1.0), "en"),
            one("a", "", Some(2.0), Some(1.0), "en"),
        ];
        assert_eq!(
            offered("Night Ferry", Form::Comic, found.clone(), &[]).len(),
            2
        );
        assert_eq!(
            offered("Night Ferry", Form::Manga, found.clone(), &[]).len(),
            1
        );
        // The first issue of the second volume is that one, and not the first volume's.
        let some = offered("Night Ferry", Form::Comic, found, &[]);
        let second = part(7, at(Some(2.0), Some(1.0)), "Volume 2, Issue 1", false);
        assert_eq!(
            of(&some, &second, Some("en")).map(|o| o.numbers),
            Some(second.numbers)
        );
        assert_eq!(together(vec![second], &some, Some("en")).len(), 2);
    }

    #[test]
    fn nothing_that_comes_from_a_swarm_is_offered() {
        let mut c = one("a", "One", None, Some(1.0), "en");
        c.transport = Transport::P2p;
        assert!(offered("Harbour Lights", Form::Manga, vec![c], &[]).is_empty());
    }

    #[test]
    fn it_is_read_in_the_language_asked_for_else_english_else_whatever_there_is() {
        let of = |langs: &[&str]| {
            let found = langs.iter().enumerate();
            let found = found.map(|(i, l)| one("a", "x", None, Some(i as f64), l));
            offered("Harbour Lights", Form::Manga, found.collect(), &[])
        };
        let some = of(&["ja", "ja", "en", "pt-BR"]);
        assert_eq!(languages(&some)[0], "ja");
        assert_eq!(language(&some, None).as_deref(), Some("en"));
        assert_eq!(language(&some, Some("ja")).as_deref(), Some("ja"));
        assert_eq!(language(&some, Some("pt")).as_deref(), Some("pt-BR"));
        assert_eq!(language(&some, Some("fr")).as_deref(), Some("en"));
        assert_eq!(
            language(&of(&["ja", "de", "ja"]), None).as_deref(),
            Some("ja")
        );
        assert_eq!(language(&[], Some("en")), None);
    }

    #[test]
    fn what_is_here_and_what_is_offered_are_one_list_in_order() {
        let here = vec![
            part(1, at(Some(1.0), None), "Volume 1", true),
            part(2, at(Some(2.0), Some(6.0)), "Chapter 6", true),
            part(3, at(None, Some(8.0)), "Chapter 8", false),
        ];
        let found = vec![
            one("a", "In volume one", Some(1.0), Some(3.0), "en"),
            one("a", "", None, Some(6.0), "en"),
            one("a", "", None, Some(7.5), "en"),
            one("a", "", None, Some(8.0), "en"),
            one("a", "", None, Some(10.0), "en"),
            one("a", "", None, Some(9.0), "ja"),
        ];
        let got = together(
            here,
            &offered("Harbour Lights", Form::Manga, found, &[]),
            Some("en"),
        );
        assert_eq!(
            names(&got),
            [
                "Volume 1",
                "Chapter 6",
                "Chapter 7.5",
                "Chapter 8",
                "Chapter 10"
            ]
        );
        let had: Vec<(i64, bool)> = got
            .iter()
            .map(|t| (t.part.id, t.offered.is_some()))
            .collect();
        assert_eq!(
            had,
            [(1, false), (2, true), (-1, true), (3, true), (-2, true)]
        );
    }

    #[test]
    fn what_a_list_says_was_read_is_read_of_what_is_offered() {
        let read = |form, found: &[(Option<f64>, Option<f64>)], here, chapter, volume| {
            let found = found.iter().map(|(v, c)| one("a", "", *v, *c, "en"));
            let mut all = together(
                here,
                &offered("Harbour Lights", form, found.collect(), &[]),
                Some("en"),
            );
            read_as_far(&mut all, chapter, volume);
            let read = all.into_iter().filter(|t| t.part.finished);
            read.map(|t| t.part.name).collect::<Vec<_>>()
        };
        let four = [1.0, 2.0, 2.5, 3.0].map(|n| (None, Some(n)));
        assert_eq!(
            read(Form::Manga, &four, vec![], 2, 0),
            ["Chapter 1", "Chapter 2"]
        );
        assert!(read(Form::Manga, &four, vec![], 0, 0).is_empty());
        // One opened here, and not read to its end.
        let begun = vec![part(9, at(None, Some(1.0)), "Chapter 1", true)];
        assert_eq!(read(Form::Manga, &four, begun, 2, 0), ["Chapter 2"]);
        // By the volume a chapter is printed in, where the list counts those.
        let printed = [(Some(1.0), Some(1.0)), (Some(2.0), Some(2.0))];
        assert_eq!(read(Form::Manga, &printed, vec![], 0, 1), ["Chapter 1"]);
        // An American series has a first issue in every volume.
        assert_eq!(read(Form::Comic, &printed, vec![], 2, 1), ["Issue 1"]);
        let volumes = [(Some(1.0), None), (Some(2.0), None)];
        assert_eq!(read(Form::Manga, &volumes, vec![], 0, 1), ["Volume 1"]);
    }

    #[test]
    fn whole_volumes_are_told_apart_and_so_is_what_has_no_number() {
        let found = vec![
            one("a", "", Some(1.0), None, "en"),
            one("a", "", Some(2.0), None, "en"),
            one("a", "Side Story", None, None, "en"),
        ];
        let some = offered("Harbour Lights", Form::Manga, found, &[]);
        let known = vec![
            part(1, at(Some(2.0), None), "Volume 2", false),
            part(2, Numbers::default(), "Afterword", false),
        ];
        let got = together(known, &some, Some("en"));
        let had: Vec<(&str, Option<&str>)> = got
            .iter()
            .map(|t| {
                (
                    t.part.name.as_str(),
                    t.offered.as_ref().map(|o| o.name.as_str()),
                )
            })
            .collect();
        assert_eq!(
            had,
            [
                ("Volume 1", Some("Volume 1")),
                ("Volume 2", Some("Volume 2")),
                ("Afterword", None),
                ("Side Story", Some("Side Story")),
            ]
        );
        // A chapter that is here is no volume of it: the others of that volume are offered.
        let here = vec![part(3, at(Some(1.0), Some(1.0)), "Chapter 1", true)];
        let found = vec![one("a", "", Some(1.0), Some(2.0), "en")];
        let some = offered("Harbour Lights", Form::Manga, found, &[]);
        assert_eq!(together(here, &some, Some("en")).len(), 2);
    }

    #[test]
    fn what_is_here_goes_among_what_is_offered_where_it_is_read() {
        // Files that say no volume, and issues that do.
        let found = (1..=5).map(|n| one("a", "", Some(1.0), Some(f64::from(n)), "en"));
        let some = offered("Night Ferry", Form::Comic, found.collect(), &[]);
        let here = vec![
            part(1, at(None, Some(1.0)), "Chapter 1", true),
            part(2, at(None, Some(4.0)), "Chapter 4", true),
        ];
        assert_eq!(
            names(&together(here, &some, Some("en"))),
            ["Chapter 1", "Issue 2", "Issue 3", "Chapter 4", "Issue 5"]
        );
        // One volume here, from the middle, and chapters that say which volume they are printed in.
        let found = [(1.0, 1.0), (1.0, 2.0), (2.0, 3.0), (3.0, 4.0)]
            .map(|(volume, n)| one("a", "", Some(volume), Some(n), "en"));
        let some = offered("Harbour Lights", Form::Manga, found.to_vec(), &[]);
        let here = vec![part(1, at(Some(2.0), None), "Volume 2", true)];
        assert_eq!(
            names(&together(here, &some, Some("en"))),
            ["Chapter 1", "Chapter 2", "Volume 2", "Chapter 4"]
        );
    }

    #[test]
    fn a_book_that_is_one_file_is_found_by_its_name() {
        let found = vec![one("a", "The Lamp", None, None, "en")];
        let some = offered("The Lamp", Form::Book, found, &[]);
        let new = together(Vec::new(), &some, Some("en"));
        assert_eq!(names(&new), ["The Lamp"]);
        // Once it is known of, it is the same one.
        let known = vec![part(5, Numbers::default(), "The Lamp", false)];
        let again = together(known, &some, Some("en"));
        assert_eq!((again.len(), again[0].part.id), (1, 5));
        assert!(again[0].offered.is_some());
    }
}
