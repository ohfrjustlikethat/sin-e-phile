//! What to read next, of what is on this PC.
//!
//! The season being watched comes first, the episode playing before the rest of it: its button is wanted now. While
//! something plays nothing else is read. Otherwise the shows a person watches, the latest first, then the others. A film
//! is read only once it is played: a shelf of a thousand is days of work for credits that may never be reached.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use sinephile_persistence::repositories::LocalTitle;
use sinephile_segments::season::NEIGHBOURS;

use crate::{file_source, RULES};

/// The most copies read before what was found is kept: a stop loses no more than this.
const AT_ONCE: usize = 4;

/// Copies to read, among the episodes they are compared with.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// Episodes of one season in their order, one copy of each; or one film.
    pub lineup: Vec<LocalTitle>,
    /// Which of them to read, and what each is then beside.
    pub due: Vec<(usize, String)>,
}

/// What decides the order.
#[derive(Debug, Clone, Copy, Default)]
pub struct Want<'a> {
    /// The film or episode playing now.
    pub playing: Option<i64>,
    /// The shows anyone watches, the latest first.
    pub watched: &'a [i64],
    /// Nothing but those: only a PC with power to spare reads a show nobody has started.
    pub only_watched: bool,
}

/// This copy's name.
pub fn source(t: &LocalTitle) -> String {
    file_source(t.file_id, t.size_bytes, t.modified_at.as_deref())
}

/// The next copies to read. `titles` are the episodes in their order and then the films, `reads` what was read before.
pub fn next(
    titles: &[LocalTitle],
    reads: &HashMap<String, (i64, String)>,
    want: Want,
) -> Option<Job> {
    let mut groups: Vec<&[LocalTitle]> = titles
        .chunk_by(|a, b| {
            a.series_id.is_some() && (a.series_id, a.season) == (b.series_id, b.season)
        })
        .collect();
    let rank = |g: &&[LocalTitle]| -> Option<usize> {
        if g.iter().any(|t| Some(t.media_item_id) == want.playing) {
            return Some(0);
        }
        let place = want.watched.iter().position(|&s| Some(s) == g[0].series_id);
        match (want.playing, g[0].series_id, place) {
            (Some(_), ..) | (_, None, _) => None,
            (_, _, Some(place)) => Some(1 + place),
            (_, _, None) => (!want.only_watched).then_some(usize::MAX),
        }
    };
    groups.retain(|g| rank(g).is_some());
    groups.sort_by_key(rank);
    groups.into_iter().find_map(|g| job(g, reads, want.playing))
}

/// The copies of one season that are due, or the first few of them.
fn job(
    group: &[LocalTitle],
    reads: &HashMap<String, (i64, String)>,
    playing: Option<i64>,
) -> Option<Job> {
    let episodes: Vec<&[LocalTitle]> = group
        .chunk_by(|a, b| a.media_item_id == b.media_item_id)
        .collect();
    // One copy of each episode stands for it; another copy of one is compared with the rest in its place.
    let lineup: Vec<&LocalTitle> = episodes.iter().map(|copies| &copies[0]).collect();
    let around = |i: usize| i.saturating_sub(NEIGHBOURS)..lineup.len().min(i + NEIGHBOURS + 1);
    let beside = |i: usize| {
        let mut hash = DefaultHasher::new();
        for j in around(i).filter(|&j| j != i) {
            source(lineup[j]).hash(&mut hash);
        }
        format!("{:016x}", hash.finish())
    };
    let is_due = |t: &LocalTitle, i: usize| {
        !reads
            .get(&source(t))
            .is_some_and(|(rules, was)| *rules == RULES && *was == beside(i))
    };
    let mut due: Vec<usize> = (0..lineup.len())
        .filter(|&i| is_due(lineup[i], i))
        .collect();
    // The one playing by itself, so that its button waits for nothing else.
    if let Some(i) = due
        .iter()
        .position(|&i| Some(lineup[i].media_item_id) == playing)
    {
        due = vec![due[i]];
    }
    due.truncate(AT_ONCE);
    if let (Some(&first), Some(&last)) = (due.first(), due.last()) {
        let span = around(first).start..around(last).end;
        return Some(Job {
            due: due.iter().map(|&i| (i - span.start, beside(i))).collect(),
            lineup: lineup[span].iter().map(|&t| t.clone()).collect(),
        });
    }
    let (i, other) = episodes.iter().enumerate().find_map(|(i, copies)| {
        let other = copies[1..].iter().find(|t| is_due(t, i))?;
        Some((i, other))
    })?;
    let span = around(i);
    let mut lineup: Vec<LocalTitle> = lineup[span.clone()].iter().map(|&t| t.clone()).collect();
    lineup[i - span.start] = other.clone();
    Some(Job {
        lineup,
        due: vec![(i - span.start, beside(i))],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Episode `n` of season `season` of show `show`; its id is made of the three, and its file's of its id and `copy`.
    fn episode(show: i64, season: i64, n: i64, copy: i64) -> LocalTitle {
        let id = show * 10_000 + season * 100 + n;
        LocalTitle {
            media_item_id: id,
            series_id: Some(show),
            season: Some(season),
            episode: Some(n),
            file_id: id * 10 + copy,
            path: format!("{show}/{season}/{n}-{copy}.mkv"),
            size_bytes: 1000 - copy,
            modified_at: None,
            duration_seconds: None,
        }
    }

    fn film(id: i64) -> LocalTitle {
        LocalTitle {
            series_id: None,
            season: None,
            episode: None,
            ..episode(0, 0, id, 0)
        }
    }

    /// Everything read, a job at a time, until nothing is due: which episodes each job read.
    fn all(
        titles: &[LocalTitle],
        reads: &mut HashMap<String, (i64, String)>,
        want: Want,
    ) -> Vec<Vec<i64>> {
        let mut out = Vec::new();
        while let Some(job) = next(titles, reads, want) {
            out.push(
                job.due
                    .iter()
                    .map(|(i, _)| job.lineup[*i].file_id)
                    .collect(),
            );
            for (i, beside) in job.due {
                reads.insert(source(&job.lineup[i]), (RULES, beside));
            }
            assert!(out.len() < 100, "it ends");
        }
        out
    }

    #[test]
    fn the_episode_playing_then_its_season_and_nothing_else() {
        let mut titles: Vec<_> = (1..=6).map(|n| episode(1, 1, n, 0)).collect();
        titles.extend((1..=3).map(|n| episode(2, 1, n, 0)));
        let playing = titles[2].media_item_id;
        let mut reads = HashMap::new();
        let want = Want {
            playing: Some(playing),
            watched: &[2],
            only_watched: false,
        };
        let order = all(&titles, &mut reads, want);
        assert_eq!(
            order,
            [
                vec![101_030],
                vec![101_010, 101_020, 101_040, 101_050],
                vec![101_060]
            ]
        );
        // Once it is over, the others.
        let rest = all(&titles, &mut reads, Want::default());
        assert_eq!(rest, [vec![201_010, 201_020, 201_030]]);
    }

    #[test]
    fn a_show_is_compared_within_its_season() {
        let titles: Vec<_> = (1..=9)
            .map(|n| episode(1, 1, n, 0))
            .chain([episode(1, 2, 1, 0)])
            .collect();
        let want = Want {
            playing: Some(titles[4].media_item_id),
            ..Want::default()
        };
        let job = next(&titles, &HashMap::new(), want).unwrap();
        let numbers: Vec<_> = job.lineup.iter().map(|t| t.episode.unwrap()).collect();
        assert_eq!(numbers, [2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(job.lineup[job.due[0].0].episode, Some(5));
    }

    #[test]
    fn shows_being_watched_come_first_and_most_pcs_read_no_other() {
        let titles = [
            episode(1, 1, 1, 0),
            episode(2, 1, 1, 0),
            episode(3, 1, 1, 0),
        ];
        let want = Want {
            watched: &[3, 2],
            ..Want::default()
        };
        assert_eq!(
            all(&titles, &mut HashMap::new(), want),
            [[301_010], [201_010], [101_010]]
        );
        let most = Want {
            only_watched: true,
            ..want
        };
        assert_eq!(
            all(&titles, &mut HashMap::new(), most),
            [[301_010], [201_010]]
        );
    }

    #[test]
    fn a_new_episode_has_its_neighbours_read_again_and_no_others() {
        let mut titles: Vec<_> = (1..=8).map(|n| episode(1, 1, n, 0)).collect();
        let mut reads = HashMap::new();
        all(&titles, &mut reads, Want::default());
        assert!(
            next(&titles, &reads, Want::default()).is_none(),
            "nothing is due twice"
        );
        titles.push(episode(1, 1, 9, 0));
        let again: Vec<i64> = all(&titles, &mut reads, Want::default()).concat();
        assert_eq!(again, [101_060, 101_070, 101_080, 101_090]);
        // The rules changed, or the file did: read again.
        reads.insert(source(&titles[0]), (RULES - 1, String::new()));
        assert_eq!(
            all(&titles, &mut reads, Want::default()).concat(),
            [101_010]
        );
        titles[8].size_bytes += 1;
        assert_eq!(
            all(&titles, &mut reads, Want::default()).concat(),
            [101_060, 101_070, 101_080, 101_090]
        );
    }

    #[test]
    fn another_copy_of_an_episode_is_never_compared_with_itself() {
        let titles = [
            episode(1, 1, 1, 0),
            episode(1, 1, 2, 0),
            episode(1, 1, 2, 1),
            episode(1, 1, 3, 0),
        ];
        let mut reads = HashMap::new();
        let first = next(&titles, &reads, Want::default()).unwrap();
        assert_eq!(first.lineup.len(), 3);
        for (i, beside) in first.due {
            reads.insert(source(&first.lineup[i]), (RULES, beside));
        }
        let other = next(&titles, &reads, Want::default()).unwrap();
        let files: Vec<_> = other.lineup.iter().map(|t| t.file_id).collect();
        assert_eq!(
            (files, other.due[0].0),
            (vec![101_010, 101_021, 101_030], 1)
        );
        reads.insert(source(&other.lineup[1]), (RULES, other.due[0].1.clone()));
        assert!(next(&titles, &reads, Want::default()).is_none());
    }

    #[test]
    fn a_film_is_read_when_it_is_played() {
        let titles = [film(7), film(8)];
        assert!(next(&titles, &HashMap::new(), Want::default()).is_none());
        let job = next(
            &titles,
            &HashMap::new(),
            Want {
                playing: Some(8),
                ..Want::default()
            },
        )
        .unwrap();
        assert_eq!((job.lineup.len(), job.lineup[0].media_item_id), (1, 8));
    }
}
