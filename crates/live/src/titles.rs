//! Which of the catalogue's titles a programme is, so that a film on television tonight can be recommended, recorded
//! under its own name, and counted as seen. A guide says little and often wrongly, so a name is only looked for when the
//! guide says it is a film or an episode, and only taken when there is one good answer: "The News" is also a film.

use crate::record::is_a_film;

/// A title nobody has heard of, by its votes, is a coincidence unless the guide gives its year.
const KNOWN: i64 = 1_000;
/// Two titles of one name: the better known is meant if it is this many times as well known.
const CLEAR: i64 = 10;
/// Something this long, with a year, is a film though the guide does not say so.
const FILM_LONG: i64 = 70 * 60;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
    pub title: String,
    pub year: Option<i64>,
    pub category: Option<String>,
    /// It has an episode's number.
    pub episodic: bool,
    pub seconds: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Film,
    Show,
}

/// One of the catalogue's titles of that name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Candidate {
    pub id: i64,
    pub year: Option<i64>,
    pub show: bool,
    pub votes: i64,
}

/// The name without what a guide writes round it, and the year if that was there: "Film: Solaris (1972)".
pub fn cleaned(title: &str) -> (String, Option<i64>) {
    let mut name = title.trim();
    for front in ["film", "movie", "cinema", "new"] {
        let rest = name.get(front.len()..).unwrap_or_default();
        let marked = name
            .get(..front.len())
            .is_some_and(|f| f.eq_ignore_ascii_case(front));
        if let Some(rest) = rest.strip_prefix(':').filter(|_| marked) {
            name = rest.trim_start();
        }
    }
    let year = name
        .strip_suffix(')')
        .and_then(|n| n.rsplit_once('('))
        .and_then(|(name, year)| {
            let year: i64 = year.parse().ok().filter(|y| (1880..2100).contains(y))?;
            Some((name.trim_end(), year))
        })
        .filter(|(name, _)| !name.is_empty());
    match year {
        Some((name, year)) => (name.to_owned(), Some(year)),
        None => (name.to_owned(), None),
    }
}

/// What to look for a programme among, or nothing: news, sport and talk are not in the catalogue, and their names are.
pub fn sort(p: &Named) -> Option<Sort> {
    const SHOWS: &[&str] = &[
        "series",
        "serie",
        "serial",
        "drama",
        "comedy",
        "sitcom",
        "soap",
        "anime",
        "animation",
        "cartoon",
    ];
    const NOT: &[&str] = &[
        "news",
        "sport",
        "weather",
        "talk",
        "shopping",
        "music",
        "magazine",
        "game show",
        "quiz",
    ];
    let category = p.category.as_deref().unwrap_or_default().to_lowercase();
    if NOT.iter().any(|n| category.contains(n)) {
        return None;
    }
    if p.episodic {
        return Some(Sort::Show);
    }
    if is_a_film(p.category.as_deref()) || (p.year.is_some() && p.seconds >= FILM_LONG) {
        return Some(Sort::Film);
    }
    SHOWS
        .iter()
        .any(|s| category.contains(s))
        .then_some(Sort::Show)
}

/// The one it is, of the titles that have its name.
pub fn choose(p: &Named, sort: Sort, candidates: &[Candidate]) -> Option<i64> {
    let fits = |c: &&Candidate| match (sort, p.year, c.year) {
        (Sort::Film, Some(said), Some(made)) => !c.show && (said - made).abs() <= 1,
        (Sort::Film, _, _) => !c.show,
        // A guide gives the year of the episode, or of the show: never one before the show began.
        (Sort::Show, Some(said), Some(began)) => c.show && began <= said + 1,
        (Sort::Show, _, _) => c.show,
    };
    let mut of: Vec<&Candidate> = candidates.iter().filter(fits).collect();
    of.sort_by_key(|c| {
        let exact = sort == Sort::Film && p.year.is_some() && c.year == p.year;
        (std::cmp::Reverse(exact), std::cmp::Reverse(c.votes))
    });
    let best = of.first()?;
    if sort == Sort::Film && p.year.is_some() && best.year.is_some() {
        return Some(best.id);
    }
    let next = of.get(1).map_or(0, |c| c.votes);
    (best.votes >= KNOWN && best.votes >= next * CLEAR).then_some(best.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(id: i64, year: i64, votes: i64) -> Candidate {
        Candidate {
            id,
            year: Some(year),
            show: false,
            votes,
        }
    }

    fn show(id: i64, year: i64, votes: i64) -> Candidate {
        Candidate {
            show: true,
            ..film(id, year, votes)
        }
    }

    fn named(category: &str, year: Option<i64>) -> Named {
        Named {
            title: "Solaris".into(),
            year,
            category: Some(category.into()),
            seconds: 7200,
            ..Named::default()
        }
    }

    #[test]
    fn a_name_is_taken_out_of_what_is_written_round_it() {
        assert_eq!(
            cleaned("Film: Solaris (1972)"),
            ("Solaris".into(), Some(1972))
        );
        assert_eq!(cleaned(" MOVIE: Heat"), ("Heat".into(), None));
        assert_eq!(cleaned("Film Night"), ("Film Night".into(), None));
        assert_eq!(
            cleaned("(500) Days of Summer"),
            ("(500) Days of Summer".into(), None)
        );
        assert_eq!(cleaned("(1972)"), ("(1972)".into(), None));
        assert_eq!(cleaned("Área 12: não"), ("Área 12: não".into(), None));
    }

    #[test]
    fn only_a_film_or_an_episode_is_looked_for() {
        assert_eq!(sort(&named("Movie / Drama", None)), Some(Sort::Film));
        assert_eq!(sort(&named("Drama series", None)), Some(Sort::Show));
        assert_eq!(sort(&named("News", Some(2026))), None);
        let episode = Named {
            episodic: true,
            ..Named::default()
        };
        assert_eq!(sort(&episode), Some(Sort::Show));
        let sport = Named {
            category: Some("Sports event".into()),
            ..episode
        };
        assert_eq!(sort(&sport), None);
        // Long and with a year, it is a film; the same without a year may be anything.
        let bare = |year| Named {
            year,
            seconds: 7200,
            ..Named::default()
        };
        assert_eq!(sort(&bare(Some(1972))), Some(Sort::Film));
        assert_eq!(sort(&bare(None)), None);
    }

    #[test]
    fn a_film_is_the_one_of_its_year() {
        let of = [
            film(1, 2002, 90_000),
            film(2, 1972, 100_000),
            show(3, 1972, 500),
        ];
        let year = |y| choose(&named("film", Some(y)), Sort::Film, &of);
        assert_eq!(year(1972), Some(2));
        // Guides are often a year out.
        assert_eq!(year(2003), Some(1));
        assert_eq!(year(1990), None);
        // With no year, two well known films of one name are not told apart.
        assert_eq!(choose(&named("film", None), Sort::Film, &of), None);
        let remade = [film(1, 2002, 5_000), film(2, 1972, 100_000)];
        assert_eq!(choose(&named("film", None), Sort::Film, &remade), Some(2));
        assert_eq!(
            choose(&named("film", None), Sort::Film, &[film(9, 1972, 40)]),
            None
        );
        assert_eq!(
            choose(&named("film", Some(1972)), Sort::Film, &[film(9, 1972, 40)]),
            Some(9)
        );
        // One whose year nobody knows is not the better for the guide giving none.
        let unknown = Candidate {
            year: None,
            ..film(8, 0, 40)
        };
        let one = [unknown, film(2, 1972, 100_000)];
        assert_eq!(choose(&named("film", None), Sort::Film, &one), Some(2));
        // The year of a show may be its episode's: a new show of that year is no likelier for it.
        let shows = [show(5, 2024, 1_500), show(6, 1989, 400_000)];
        assert_eq!(
            choose(&named("series", Some(2024)), Sort::Show, &shows),
            Some(6)
        );
    }

    #[test]
    fn a_show_did_not_start_after_its_episode() {
        let of = [
            show(1, 2004, 80_000),
            show(2, 1978, 6_000),
            film(3, 2004, 900_000),
        ];
        let on = |y| choose(&named("series", y), Sort::Show, &of);
        assert_eq!(on(Some(1980)), Some(2));
        assert_eq!(on(None), Some(1));
        assert_eq!(on(Some(1960)), None);
    }
}
