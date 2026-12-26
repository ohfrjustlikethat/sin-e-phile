//! Reading a job ([`crate::next`]) into what each copy is made of.
//!
//! What a file's own chapters name is taken as it is. Only what they leave out is looked for, by comparing the season,
//! and only as much of each file is read as that needs. Prints are kept ([`crate::shelf`]), so the next episode to
//! arrive costs its own reading and no more.

use sinephile_persistence::repositories::{LocalTitle, SegmentRow};
use sinephile_segments::credits::{credits, TAIL};
use sinephile_segments::named::{named, Kind};
use sinephile_segments::read::{Part, ReadError};
use sinephile_segments::recap::{announced, recap};
use sinephile_segments::season::{openings, HEAD};
use sinephile_segments::{chapters, Prints, Stretch};

use crate::evidence::{About, Evidence};
use crate::next::{source, Job};
use crate::shelf::{Kept, Shelf};

/// A short show's own ending is not its opening: no more than this much of it is read as its start, and the rest as
/// its end.
const START: f64 = 0.6;
/// Credits this close to the end run to it, in seconds.
const TO_THE_END: f64 = 5.0;

/// What was found in one copy.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub title: LocalTitle,
    pub source: String,
    pub beside: String,
    pub parts: Vec<SegmentRow>,
}

#[derive(Debug, thiserror::Error)]
pub enum Stopped {
    /// Something else is wanted first. What was printed so far is kept.
    #[error("asked to stop")]
    Asked,
    #[error("FFmpeg is not here: {0}")]
    NoFfmpeg(std::io::Error),
}

pub struct Reader<'a> {
    pub evidence: &'a dyn Evidence,
    pub shelf: &'a Shelf,
    /// Asked before each piece of reading.
    pub go_on: &'a dyn Fn() -> bool,
}

impl Reader<'_> {
    /// Read the job. `early` hears each copy's opening and recap as soon as they are known, before its end is read: the
    /// episode may be playing.
    pub fn read(
        &self,
        job: &Job,
        mut early: impl FnMut(&LocalTitle, &[SegmentRow]),
    ) -> Result<Vec<Found>, Stopped> {
        let about: Vec<Option<About>> = job
            .lineup
            .iter()
            .map(|t| self.evidence.about(&t.path))
            .collect();
        let named: Vec<Vec<(Kind, Stretch)>> = about
            .iter()
            .map(|a| {
                a.as_ref()
                    .map_or(Vec::new(), |a| named(&a.chapters, a.duration as f32))
            })
            .collect();
        let names = |i: usize, kind: Kind| named[i].iter().any(|(k, _)| *k == kind);
        let lacks = |kind| {
            job.due
                .iter()
                .any(|&(i, _)| !names(i, kind) && about[i].is_some())
        };
        let season = job.lineup.len() > 1;

        let mut opened = vec![Vec::new(); job.lineup.len()];
        if season && lacks(Kind::Opening) {
            let heads = self.each(job, &about, Kept::Head, |a| {
                Part::Head(start_of(a.duration))
            })?;
            opened = openings(&heads);
        }
        let mut found = Vec::new();
        for (i, beside) in &job.due {
            let (i, title) = (*i, &job.lineup[*i]);
            let openings: Vec<Stretch> = if names(i, Kind::Opening) {
                named[i]
                    .iter()
                    .filter(|(k, _)| *k == Kind::Opening)
                    .map(|(_, at)| *at)
                    .collect()
            } else {
                opened[i].clone()
            };
            // What the chapters name is not kept: the player reads them itself, and they may be the better for it.
            let mut parts: Vec<(&str, Stretch, bool)> = Vec::new();
            if !names(i, Kind::Opening) {
                parts.extend(openings.iter().map(|&at| ("opening", at, false)));
            }
            if about[i].is_some() && !names(i, Kind::Recap) {
                let recap = self.recap(job, &about, i, &openings, &opened)?;
                parts.extend(recap.map(|at| ("recap", at, false)));
            }
            let parts = rows(parts);
            if !parts.is_empty() {
                early(title, &parts);
            }
            found.push(Found {
                title: title.clone(),
                source: source(title),
                beside: beside.clone(),
                parts,
            });
        }

        // A film alone has only its cards to go by.
        if lacks(Kind::Credits) {
            let tail = |a: &About| Part::Tail {
                secs: tail(a.duration),
                of: a.duration,
            };
            let tails = self.each(job, &about, Kept::Tail, tail)?;
            let ends = credits(&tails);
            for ((i, _), found) in job.due.iter().zip(&mut found) {
                let (Some(about), Some(c)) = (&about[*i], ends[*i]) else {
                    continue;
                };
                if names(*i, Kind::Credits) {
                    continue;
                }
                let starts = tail(about).starts() as f32;
                let at = Stretch {
                    from: c.at.from + starts,
                    to: c.at.to + starts,
                };
                found
                    .parts
                    .extend(rows(vec![("credits", at, !c.more_after)]));
            }
        }

        for ((i, _), found) in job.due.iter().zip(&mut found) {
            let Some(about) = about[*i].as_ref().filter(|a| a.chapters.len() < 2) else {
                continue;
            };
            for at in chapters::targets(about.duration) {
                self.ask()?;
                if let Some(from) = self.evidence.scene(&found.title.path, at) {
                    found.parts.push(SegmentRow {
                        kind: "chapter".into(),
                        from,
                        to: None,
                    });
                }
            }
        }
        for f in &mut found {
            f.parts.sort_by(|a, b| a.from.total_cmp(&b.from));
        }
        Ok(found)
    }

    pub(crate) fn ask(&self) -> Result<(), Stopped> {
        if (self.go_on)() {
            Ok(())
        } else {
            Err(Stopped::Asked)
        }
    }

    /// The same part of every copy in the job, from the shelf or read now. One that cannot be read is empty, and agrees
    /// with nothing.
    fn each(
        &self,
        job: &Job,
        about: &[Option<About>],
        kept: Kept,
        part: impl Fn(&About) -> Part,
    ) -> Result<Vec<Prints>, Stopped> {
        let mut out = Vec::new();
        for (t, about) in job.lineup.iter().zip(about) {
            let Some(about) = about else {
                out.push(Prints::default());
                continue;
            };
            let name = source(t);
            let prints = match self.shelf.get(t.media_item_id, &name, kept) {
                Some(p) => p,
                None => {
                    self.ask()?;
                    let prints = self.prints(&t.path, part(about), true)?;
                    self.shelf.put(t.media_item_id, &name, kept, &prints);
                    prints
                }
            };
            out.push(prints);
        }
        Ok(out)
    }

    pub(crate) fn prints(&self, path: &str, part: Part, pictures: bool) -> Result<Prints, Stopped> {
        match self.evidence.prints(path, part, pictures) {
            Ok(p) => Ok(p),
            Err(ReadError::Start(e)) => Err(Stopped::NoFfmpeg(e)),
            Err(error) => {
                tracing::debug!(%error, "a copy could not be read");
                Ok(Prints::default())
            }
        }
    }

    /// The recap of copy `i`: clips of the episode before, or its subtitles saying so.
    fn recap(
        &self,
        job: &Job,
        about: &[Option<About>],
        i: usize,
        openings: &[Stretch],
        opened: &[Vec<Stretch>],
    ) -> Result<Option<Stretch>, Stopped> {
        let title = &job.lineup[i];
        let before = i.checked_sub(1).filter(|&j| {
            let follows = |a: i64, b: i64| a + 1 == b;
            job.lineup[j]
                .episode
                .zip(title.episode)
                .is_some_and(|(a, b)| follows(a, b))
                && about[j].is_some()
        });
        if let Some(j) = before {
            let own = self
                .shelf
                .get(title.media_item_id, &source(title), Kept::Head);
            let own = match own {
                Some(p) => p,
                None => {
                    self.ask()?;
                    let secs = about[i].as_ref().map_or(HEAD, |a| start_of(a.duration));
                    self.prints(&title.path, Part::Head(secs), true)?
                }
            };
            self.ask()?;
            let whole = self.prints(&job.lineup[j].path, Part::All, false)?;
            if let Some(at) = recap(&own, openings, &whole.sound, &opened[j]) {
                return Ok(Some(at));
            }
        }
        if about[i].as_ref().is_some_and(|a| a.text) && !openings.is_empty() {
            self.ask()?;
            return Ok(announced(&self.evidence.said(&title.path), openings));
        }
        Ok(None)
    }
}

/// How much of the start is read, in seconds.
pub fn start_of(duration: f64) -> u32 {
    (duration * START).min(f64::from(HEAD)) as u32
}

/// How much of the end is.
pub(crate) fn tail(duration: f64) -> u32 {
    (duration * (1.0 - START)).min(f64::from(TAIL)) as u32
}

fn word(kind: Kind) -> &'static str {
    match kind {
        Kind::Opening => "opening",
        Kind::Recap => "recap",
        Kind::Credits => "credits",
    }
}

/// What a copy's own chapters name, as parts.
pub(crate) fn named_rows(named: &[(Kind, Stretch)], duration: f64) -> Vec<SegmentRow> {
    let to_the_end = |at: &Stretch| f64::from(at.to) >= duration - TO_THE_END;
    rows(
        named
            .iter()
            .map(|(kind, at)| (word(*kind), *at, to_the_end(at)))
            .collect(),
    )
}

/// Parts as they are kept: what each is, where, and whether it runs to the end of the film.
pub(crate) fn rows(parts: Vec<(&str, Stretch, bool)>) -> Vec<SegmentRow> {
    let hundredths = |s: f32| (f64::from(s) * 100.0).round() / 100.0;
    parts
        .into_iter()
        .filter(|(_, at, _)| !at.is_empty())
        .map(|(kind, at, to_the_end)| SegmentRow {
            kind: kind.into(),
            from: hundredths(at.from.max(0.0)),
            to: (!to_the_end).then(|| hundredths(at.to)),
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    use sinephile_segments::look::{Look, PER_SECOND as LOOKS};
    use sinephile_segments::named::Chapter;
    use sinephile_segments::recap::Line;
    use sinephile_segments::sound::{Moment, PER_SECOND as MOMENTS};

    use super::*;

    /// `secs` seconds of something, the same for the same `seed`.
    pub(crate) fn scene(seed: u64, secs: usize) -> Prints {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut any = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        Prints {
            sound: (0..secs * MOMENTS)
                .map(|_| Moment {
                    bits: any() as u32,
                    sure: !0,
                    heard: true,
                })
                .collect(),
            looks: (0..secs * LOOKS)
                .map(|_| Look {
                    bits: any(),
                    told: !0,
                    plain: 10,
                })
                .collect(),
        }
    }

    pub(crate) fn film(scenes: &[(u64, usize)]) -> Prints {
        let mut out = Prints::default();
        for &(seed, secs) in scenes {
            let part = scene(seed, secs);
            out.sound.extend(part.sound);
            out.looks.extend(part.looks);
        }
        out
    }

    /// Copies made of [`scene`]s. Counts what is read of them.
    #[derive(Default)]
    pub(crate) struct Made {
        pub films: HashMap<String, Prints>,
        pub chapters: HashMap<String, Vec<(f32, &'static str)>>,
        pub said: HashMap<String, Vec<Line>>,
        pub no_ffmpeg: bool,
        pub read: RefCell<Vec<(String, Part)>>,
    }

    impl Evidence for Made {
        fn about(&self, target: &str) -> Option<About> {
            let film = self.films.get(target)?;
            let named = |(from, title): &(f32, &str)| Chapter {
                from: *from,
                title: Some(title.to_string()),
            };
            Some(About {
                duration: film.sound.len() as f64 / MOMENTS as f64,
                chapters: self
                    .chapters
                    .get(target)
                    .map_or(Vec::new(), |c| c.iter().map(named).collect()),
                text: self.said.contains_key(target),
            })
        }

        fn prints(&self, target: &str, part: Part, pictures: bool) -> Result<Prints, ReadError> {
            if self.no_ffmpeg {
                return Err(ReadError::Start(std::io::ErrorKind::NotFound.into()));
            }
            self.read.borrow_mut().push((target.to_string(), part));
            let film = &self.films[target];
            let whole = film.sound.len() as f64 / MOMENTS as f64;
            let secs = match part {
                Part::Head(secs) | Part::Tail { secs, .. } | Part::From { secs, .. } => {
                    f64::from(secs)
                }
                Part::All => whole,
            };
            let to = (part.starts() + secs).min(whole);
            let of = |per: usize| (part.starts() * per as f64) as usize..(to * per as f64) as usize;
            Ok(Prints {
                sound: film.sound[of(MOMENTS)].to_vec(),
                looks: if pictures {
                    film.looks[of(LOOKS)].to_vec()
                } else {
                    Vec::new()
                },
            })
        }

        fn said(&self, target: &str) -> Vec<Line> {
            self.said.get(target).cloned().unwrap_or_default()
        }

        fn scene(&self, _: &str, at: f64) -> Option<f64> {
            Some(at + 1.0)
        }
    }

    fn title(n: i64) -> LocalTitle {
        LocalTitle {
            media_item_id: n,
            series_id: Some(100),
            season: Some(1),
            episode: Some(n),
            file_id: n,
            path: format!("{n}"),
            size_bytes: 1,
            modified_at: None,
            duration_seconds: None,
        }
    }

    /// Episodes 1 to `n`, all due.
    fn whole(n: i64) -> Job {
        Job {
            lineup: (1..=n).map(title).collect(),
            due: (0..n as usize).map(|i| (i, String::new())).collect(),
        }
    }

    /// Four episodes: a scene as long as the episode's number says, thirty seconds of titles, the story, and a minute
    /// of credits.
    fn season() -> Made {
        let films = (1..=4u64).map(|n| {
            let scenes = [
                (n * 10, 20 + n as usize * 10),
                (7, 30),
                (n * 10 + 1, 1200),
                (8, 60),
            ];
            (n.to_string(), film(&scenes))
        });
        Made {
            films: films.collect(),
            ..Made::default()
        }
    }

    fn read(made: &Made, shelf: &Shelf, job: &Job) -> Result<Vec<Found>, Stopped> {
        let reader = Reader {
            evidence: made,
            shelf,
            go_on: &|| true,
        };
        reader.read(job, |_, _| {})
    }

    fn part(found: &Found, kind: &str) -> Option<(f64, Option<f64>)> {
        found
            .parts
            .iter()
            .find(|p| p.kind == kind)
            .map(|p| (p.from, p.to))
    }

    #[test]
    fn a_season_gives_each_episode_its_titles_and_its_credits() {
        let dir = tempfile::tempdir().unwrap();
        let found = read(&season(), &Shelf::new(dir.path()), &whole(4)).unwrap();
        for (n, f) in (1..=4).zip(&found) {
            let starts = 20.0 + f64::from(n) * 10.0;
            let (from, to) = part(f, "opening").expect("titles");
            assert!(
                (from - starts).abs() < 0.6 && (to.unwrap() - starts - 30.0).abs() < 0.6,
                "{n}: {from} {to:?}"
            );
            // The credits are at the end, wherever the episode's end is, and nothing follows them.
            let (from, to) = part(f, "credits").expect("credits");
            assert!(
                (from - starts - 1230.0).abs() < 0.6 && to.is_none(),
                "{n}: {from} {to:?}"
            );
            assert_eq!(part(f, "recap"), None);
            assert!(part(f, "chapter").is_some(), "it has none of its own");
        }
    }

    #[test]
    fn a_copy_whose_chapters_name_its_parts_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let mut made = season();
        for n in 1..=4 {
            let names = vec![
                (0.0, "Recap"),
                (25.0, "Opening"),
                (55.0, "Part A"),
                (1200.0, "Ending"),
                (1290.0, "Preview"),
            ];
            made.chapters.insert(n.to_string(), names);
        }
        let found = read(&made, &Shelf::new(dir.path()), &whole(4)).unwrap();
        assert!(
            found.iter().all(|f| f.parts.is_empty()),
            "the player reads those from the file"
        );
        assert!(made.read.borrow().is_empty());
        // One of them names nothing: it is compared, and the others are only its evidence.
        made.chapters.remove("2");
        let found = read(&made, &Shelf::new(dir.path()), &whole(4)).unwrap();
        assert!((part(&found[1], "opening").unwrap().0 - 40.0).abs() < 0.6);
        assert!(found[2].parts.is_empty());
    }

    #[test]
    fn a_new_episode_costs_its_own_reading_only() {
        let dir = tempfile::tempdir().unwrap();
        let (made, shelf) = (season(), Shelf::new(dir.path()));
        read(&made, &shelf, &whole(3)).unwrap();
        made.read.borrow_mut().clear();
        let job = Job {
            due: vec![(3, String::new())],
            ..whole(4)
        };
        read(&made, &shelf, &job).unwrap();
        let read = made.read.borrow();
        assert_eq!(
            read.iter().filter(|(_, p)| *p != Part::All).count(),
            2,
            "its start and its end: {read:?}"
        );
        assert!(
            read.iter()
                .all(|(t, p)| t == "4" || (t == "3" && *p == Part::All)),
            "{read:?}"
        );
    }

    #[test]
    fn a_stop_loses_nothing_that_was_printed() {
        let dir = tempfile::tempdir().unwrap();
        let (made, shelf, left) = (season(), Shelf::new(dir.path()), Cell::new(3));
        let go_on = || {
            left.set(left.get() - 1);
            left.get() >= 0
        };
        let reader = Reader {
            evidence: &made,
            shelf: &shelf,
            go_on: &go_on,
        };
        assert!(matches!(
            reader.read(&whole(4), |_, _| {}),
            Err(Stopped::Asked)
        ));
        assert_eq!(made.read.borrow().len(), 3);
        made.read.borrow_mut().clear();
        read(&made, &shelf, &whole(4)).unwrap();
        let heads = made
            .read
            .borrow()
            .iter()
            .filter(|(_, p)| matches!(p, Part::Head(_)))
            .count();
        assert_eq!(heads, 1, "the one left");
    }

    #[test]
    fn a_copy_that_cannot_be_read_says_nothing_and_a_pc_without_ffmpeg_stops() {
        let dir = tempfile::tempdir().unwrap();
        let mut made = season();
        made.films.remove("3");
        let found = read(&made, &Shelf::new(dir.path().join("a")), &whole(4)).unwrap();
        assert!(found[2].parts.is_empty());
        assert!(
            part(&found[3], "opening").is_some(),
            "the others still agree"
        );
        made.no_ffmpeg = true;
        let none = read(&made, &Shelf::new(dir.path().join("b")), &whole(4));
        assert!(matches!(none, Err(Stopped::NoFfmpeg(_))));
    }

    #[test]
    fn credits_that_stop_just_short_of_the_end_run_to_it() {
        // The chapters of a file are cut by hand: a second of black after the last of them is not something to watch.
        let ends =
            |to: f32| named_rows(&[(Kind::Credits, Stretch { from: 1200.0, to })], 1300.0)[0].to;
        assert_eq!(ends(1297.0), None);
        assert_eq!(ends(1270.0), Some(1270.0));
    }

    #[test]
    fn a_cartoons_ending_is_not_its_opening() {
        // Seven minutes, with the same card for ten seconds at the end of each and no titles in common.
        let dir = tempfile::tempdir().unwrap();
        let films = (1..=4u64).map(|n| (n.to_string(), film(&[(n, 380 + n as usize), (9, 20)])));
        let made = Made {
            films: films.collect(),
            ..Made::default()
        };
        for f in read(&made, &Shelf::new(dir.path()), &whole(4)).unwrap() {
            assert_eq!(part(&f, "opening"), None);
            assert!(part(&f, "credits").is_some());
        }
    }

    #[test]
    fn the_subtitles_say_where_a_recap_starts() {
        let dir = tempfile::tempdir().unwrap();
        let mut made = season();
        made.said.insert(
            "4".into(),
            vec![Line {
                from: 5.0,
                text: "Previously on A Show".into(),
            }],
        );
        let found = read(&made, &Shelf::new(dir.path()), &whole(4)).unwrap();
        let (from, to) = part(&found[3], "recap").expect("a recap");
        assert!(
            (from - 4.0).abs() < 0.1 && (to.unwrap() - 60.0).abs() < 0.6,
            "{from} {to:?}"
        );
        assert_eq!(part(&found[2], "recap"), None);
    }

    #[test]
    fn titles_are_told_before_the_end_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let (made, shelf) = (season(), Shelf::new(dir.path()));
        let reader = Reader {
            evidence: &made,
            shelf: &shelf,
            go_on: &|| true,
        };
        let mut told = Vec::new();
        reader
            .read(&whole(4), |t, parts| {
                let ends = made
                    .read
                    .borrow()
                    .iter()
                    .any(|(_, p)| matches!(p, Part::Tail { .. }));
                told.push((t.media_item_id, parts.len(), ends));
            })
            .unwrap();
        assert_eq!(
            told,
            [(1, 1, false), (2, 1, false), (3, 1, false), (4, 1, false)]
        );
    }
}
