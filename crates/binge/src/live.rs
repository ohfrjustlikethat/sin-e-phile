//! A stream, read as it comes.
//!
//! Nothing is fetched for this. The player runs ahead of the picture, so minutes of the episode are here before they are
//! seen, and only those are read ([`Live`] keeps count). What they are compared with are the prints kept from the
//! episodes watched before. So the first episode of a season streamed gets no button, and every later one can.

use sinephile_persistence::repositories::SegmentRow;
use sinephile_segments::credits::credits;
use sinephile_segments::read::Part;
use sinephile_segments::recap::recap;
use sinephile_segments::season::{openings, NEIGHBOURS};
use sinephile_segments::{Prints, Stretch};

use crate::read::{rows, start_of, tail, Reader, Stopped};
use crate::shelf::Kept;

/// The start is read when this many seconds of it are here, and again when more are: titles in the first minute are
/// known within it.
const STEPS: [u32; 3] = [60, 120, 240];
/// The player counts what is here by the last picture of it, so a little less is read.
const EDGE: f64 = 5.0;
/// The last second or two are often a hole in the sound or the picture.
const END: f64 = 2.0;

/// A part of the stream that is here and worth reading now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// This much of its start; `whole` when that is all there is to read of it.
    Head { secs: u32, whole: bool },
    /// Its end; `whole` when everything before it is here too.
    End { whole: bool },
}

/// How much of a stream is here, followed as it plays.
#[derive(Debug, Default)]
pub struct Live {
    /// From where to where, in one piece.
    here: Option<(f64, f64)>,
    head: u32,
    end: bool,
}

impl Live {
    /// The player is `at` seconds in, with everything up to `buffered` here, of `duration`. Says what to read, once.
    pub fn see(&mut self, at: f64, buffered: f64, duration: f64) -> Option<Due> {
        let (from, to) = match self.here {
            Some((from, to)) if at >= from - 1.0 && at <= to + 1.0 => (from, to.max(buffered)),
            // A jump past what is here leaves a hole, and reading over a hole would fetch it. What the player says is
            // buffered may still be the old place's, so it counts from the next time.
            _ => (at, at),
        };
        self.here = Some((from, to));
        let whole = start_of(duration);
        if from <= 1.0 && self.head < whole {
            let ready = |secs: &u32| *secs < whole && to >= f64::from(*secs) + EDGE;
            let secs = if to >= f64::from(whole) + EDGE {
                whole
            } else {
                STEPS.into_iter().filter(ready).max().unwrap_or(0)
            };
            if secs > self.head {
                self.head = secs;
                return Some(Due::Head {
                    secs,
                    whole: secs == whole,
                });
            }
        }
        if !self.end && to >= duration - END && from <= duration - f64::from(tail(duration)) {
            self.end = true;
            return Some(Due::End { whole: from <= 1.0 });
        }
        None
    }
}

/// An episode being streamed.
#[derive(Debug, Clone)]
pub struct Stream {
    pub item: i64,
    /// This copy's name ([`crate::torrent_source`]).
    pub source: String,
    /// Where FFmpeg reads it.
    pub target: String,
    pub duration: f64,
    /// Its season's episodes in order, itself among them. Empty for a film.
    pub season: Vec<i64>,
}

impl Stream {
    /// Itself and the episodes near it, in order, and which is itself.
    fn near(&self) -> (Vec<i64>, usize) {
        match self.season.iter().position(|&id| id == self.item) {
            Some(i) => {
                let from = i.saturating_sub(NEIGHBOURS);
                (
                    self.season[from..self.season.len().min(i + NEIGHBOURS + 1)].to_vec(),
                    i - from,
                )
            }
            None => (vec![self.item], 0),
        }
    }
}

impl Reader<'_> {
    /// Read what is due of a stream: its opening and recap, or its credits. Its prints are kept for the episodes after
    /// it.
    pub fn stream(&self, s: &Stream, due: Due) -> Result<Vec<SegmentRow>, Stopped> {
        self.ask()?;
        let (near, own) = s.near();
        let lineup = |prints: Prints, kept: Kept| -> Vec<Prints> {
            let mut all: Vec<Prints> = near
                .iter()
                .enumerate()
                .map(|(i, &id)| {
                    if i == own {
                        None
                    } else {
                        self.shelf.any(id, kept)
                    }
                    .unwrap_or_default()
                })
                .collect();
            all[own] = prints;
            all
        };
        match due {
            Due::Head { secs, whole } => {
                let prints = self.prints(&s.target, Part::Head(secs), true)?;
                if whole {
                    self.shelf.put(s.item, &s.source, Kept::Head, &prints);
                }
                let all = lineup(prints, Kept::Head);
                let opened = openings(&all);
                // One that runs to the edge of what is here has not shown its end yet.
                let known = |at: &&Stretch| whole || f64::from(at.to) <= f64::from(secs) - EDGE;
                let own_openings: Vec<Stretch> =
                    opened[own].iter().filter(known).copied().collect();
                let mut parts: Vec<_> = own_openings
                    .iter()
                    .map(|&at| ("opening", at, false))
                    .collect();
                if let Some(before) = own.checked_sub(1) {
                    let heard = self
                        .shelf
                        .any(near[before], Kept::Whole)
                        .unwrap_or_default()
                        .sound;
                    let clips = recap(&all[own], &own_openings, &heard, &opened[before]);
                    parts.extend(clips.iter().filter(known).map(|&at| ("recap", at, false)));
                }
                Ok(rows(parts))
            }
            Due::End { whole } => {
                let part = Part::Tail {
                    secs: tail(s.duration),
                    of: s.duration,
                };
                let prints = self.prints(&s.target, part, true)?;
                self.shelf.put(s.item, &s.source, Kept::Tail, &prints);
                let found = credits(&lineup(prints, Kept::Tail))[own];
                if whole && near.len() > 1 {
                    self.ask()?;
                    let all = self.prints(&s.target, Part::All, false)?;
                    self.shelf.put(s.item, &s.source, Kept::Whole, &all);
                }
                let starts = part.starts() as f32;
                let at = |c: Stretch| Stretch {
                    from: c.from + starts,
                    to: c.to + starts,
                };
                Ok(rows(
                    found
                        .into_iter()
                        .map(|c| ("credits", at(c.at), !c.more_after))
                        .collect(),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::tests::{film, Made};
    use crate::shelf::Shelf;

    #[test]
    fn a_stream_is_read_as_it_comes_and_each_part_once() {
        let mut live = Live::default();
        assert_eq!(live.see(0.0, 80.0, 2700.0), None, "it has only just begun");
        assert_eq!(live.see(0.2, 30.0, 2700.0), None);
        assert_eq!(
            live.see(1.0, 66.0, 2700.0),
            Some(Due::Head {
                secs: 60,
                whole: false
            })
        );
        assert_eq!(live.see(1.2, 70.0, 2700.0), None, "once");
        // A burst: the shorter parts are passed over.
        assert_eq!(
            live.see(2.0, 500.0, 2700.0),
            Some(Due::Head {
                secs: 240,
                whole: false
            })
        );
        assert_eq!(
            live.see(3.0, 700.0, 2700.0),
            Some(Due::Head {
                secs: 600,
                whole: true
            })
        );
        assert_eq!(live.see(600.0, 2690.0, 2700.0), None);
        assert_eq!(
            live.see(700.0, 2699.0, 2700.0),
            Some(Due::End { whole: true })
        );
        assert_eq!(live.see(701.0, 2700.0, 2700.0), None);
    }

    #[test]
    fn a_jump_past_what_is_here_is_never_read_over() {
        let mut live = Live::default();
        live.see(0.0, 40.0, 2700.0);
        // To the middle, and the end comes: the end can be read, and the whole of it cannot.
        assert_eq!(live.see(1500.0, 2700.0, 2700.0), None);
        assert_eq!(
            live.see(1501.0, 2700.0, 2700.0),
            Some(Due::End { whole: false })
        );
        // Into the last minutes: its end is not all here either.
        let mut live = Live::default();
        live.see(0.0, 40.0, 2700.0);
        live.see(2500.0, 2700.0, 2700.0);
        assert_eq!(live.see(2500.2, 2700.0, 2700.0), None);
        // Going back to the start, the start is here again.
        live.see(0.0, 2700.0, 2700.0);
        assert_eq!(
            live.see(0.2, 80.0, 2700.0),
            Some(Due::Head {
                secs: 60,
                whole: false
            })
        );
        // A jump within what is here is no hole.
        assert_eq!(
            live.see(75.0, 130.0, 2700.0),
            Some(Due::Head {
                secs: 120,
                whole: false
            })
        );
    }

    /// Episode `n`: a cold open, thirty seconds of titles, the story, and a minute of credits.
    fn episode(n: u64) -> Prints {
        film(&[
            (n * 10, 20 + n as usize * 10),
            (7, 30),
            (n * 10 + 1, 1200),
            (8, 60),
        ])
    }

    #[test]
    fn a_streamed_episode_is_told_from_those_watched_before() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(dir.path());
        let made = Made {
            films: (1..=3).map(|n| (n.to_string(), episode(n))).collect(),
            ..Made::default()
        };
        let reader = Reader {
            evidence: &made,
            shelf: &shelf,
            go_on: &|| true,
        };
        let stream = |n: i64| Stream {
            item: n,
            source: format!("torrent:{n}"),
            target: n.to_string(),
            duration: 1310.0 + n as f64 * 10.0,
            season: vec![1, 2, 3],
        };
        let whole = Due::Head {
            secs: 600,
            whole: true,
        };
        assert!(
            reader.stream(&stream(1), whole).unwrap().is_empty(),
            "nothing to go by yet"
        );
        assert!(reader
            .stream(&stream(1), Due::End { whole: true })
            .unwrap()
            .is_empty());
        // The second: its titles are at 40 to 70. They are not told while they may go on.
        let at_60 = reader
            .stream(
                &stream(2),
                Due::Head {
                    secs: 60,
                    whole: false,
                },
            )
            .unwrap();
        assert!(at_60.is_empty(), "{at_60:?}");
        let at_120 = reader
            .stream(
                &stream(2),
                Due::Head {
                    secs: 120,
                    whole: false,
                },
            )
            .unwrap();
        assert!((at_120[0].from - 40.0).abs() < 0.6 && (at_120[0].to.unwrap() - 70.0).abs() < 0.6);
        let ends = reader.stream(&stream(2), Due::End { whole: true }).unwrap();
        assert!(
            (ends[0].from - 1270.0).abs() < 0.6 && ends[0].to.is_none(),
            "{ends:?}"
        );
    }

    #[test]
    fn a_film_has_no_season_to_go_by() {
        let film = Stream {
            item: 9,
            source: String::new(),
            target: String::new(),
            duration: 5400.0,
            season: vec![],
        };
        assert_eq!(film.near(), (vec![9], 0));
        let last = Stream {
            item: 12,
            season: (1..=12).collect(),
            ..film
        };
        assert_eq!(last.near(), (vec![9, 10, 11, 12], 3));
    }
}
