//! What to do about one work, from what each side says of it. No network and no database: a table of cases.

/// How far somebody is: chapters and whole volumes read through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Far {
    pub chapter: i64,
    pub volume: i64,
}

impl Far {
    pub const NOWHERE: Far = Far {
        chapter: 0,
        volume: 0,
    };

    fn past(self, other: Far) -> bool {
        self.chapter > other.chapter || self.volume > other.volume
    }

    fn or_further(self, other: Far) -> Far {
        Far {
            chapter: self.chapter.max(other.chapter),
            volume: self.volume.max(other.volume),
        }
    }
}

/// How long a work is, once it has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Length {
    pub chapters: Option<i64>,
    pub volumes: Option<i64>,
}

impl Length {
    /// Whether this far is all of it.
    pub fn read_by(self, far: Far) -> bool {
        self.chapters.is_some_and(|n| n > 0 && far.chapter >= n)
            || self.volumes.is_some_and(|n| n > 0 && far.volume >= n)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Current,
    Planning,
    Completed,
    Dropped,
    Paused,
    Repeating,
}

impl Status {
    const ALL: [(Status, &'static str); 6] = [
        (Status::Current, "CURRENT"),
        (Status::Planning, "PLANNING"),
        (Status::Completed, "COMPLETED"),
        (Status::Dropped, "DROPPED"),
        (Status::Paused, "PAUSED"),
        (Status::Repeating, "REPEATING"),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    pub fn of(name: &str) -> Option<Status> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(s, _)| *s)
    }

    /// It was read to its end there, once at least.
    pub fn finished(self) -> bool {
        matches!(self, Status::Completed | Status::Repeating)
    }
}

/// A work as it stands here. Times are in seconds since 1970.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Here {
    pub far: Far,
    /// All of it is read.
    pub whole: bool,
    /// When some of it was last read through.
    pub read_at: Option<i64>,
    /// On the Watchlist.
    pub saved: bool,
    /// Half stars, 1 to 10.
    pub halves: Option<i64>,
    pub rated_at: Option<i64>,
}

/// And as it stands there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct There {
    pub status: Status,
    pub far: Far,
    /// Its score as half stars.
    pub halves: Option<i64>,
    /// When anything of it last changed.
    pub at: i64,
}

/// What the two agreed on when they last met.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Last {
    pub at: i64,
    pub halves: Option<i64>,
    pub saved: bool,
}

/// What to write there. A field that is nothing is not sent, and stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tell {
    pub status: Option<Status>,
    pub chapter: Option<i64>,
    pub volume: Option<i64>,
    /// Half stars, 0 to take the score away.
    pub halves: Option<i64>,
}

/// Two ratings, both newer than the last meeting: the one kept and the other, offered back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conflict {
    pub kept: i64,
    pub other: i64,
    pub other_at: i64,
    /// The one not kept was here.
    pub other_here: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settled {
    pub tell: Option<Tell>,
    /// Take it off the list there.
    pub forget: bool,
    /// Rate it here: the half stars, or no rating.
    pub rate: Option<Option<i64>>,
    /// Put it on the Watchlist here, or take it off.
    pub save: Option<bool>,
    pub conflict: Option<Conflict>,
}

pub fn settle(here: &Here, there: Option<&There>, last: Option<&Last>, length: Length) -> Settled {
    match there {
        Some(there) => both(here, there, last, length),
        None => only_here(here, last, length),
    }
}

/// It is not on the list there: new to it, or taken off it.
fn only_here(here: &Here, last: Option<&Last>, length: Length) -> Settled {
    let mut out = Settled::default();
    let newer = |at: Option<i64>| match last {
        None => true,
        Some(last) => at.is_some_and(|at| at > last.at),
    };
    let read = (here.whole || here.far != Far::NOWHERE) && newer(here.read_at);
    let rated = here.halves.filter(|_| newer(here.rated_at));
    if last.is_some_and(|l| l.saved) && here.saved && !read {
        // What somebody takes off their list there is not waiting here either.
        out.save = Some(false);
    }
    let status = if here.whole && read {
        Status::Completed
    } else if read {
        Status::Current
    } else if rated.is_some() {
        // A score says it was read, but not how far when there is more of it to come.
        if length == Length::default() {
            Status::Current
        } else {
            Status::Completed
        }
    } else if here.saved && last.is_none_or(|l| !l.saved) {
        Status::Planning
    } else {
        return out;
    };
    let far = reached(here, length);
    out.tell = Some(Tell {
        status: Some(status),
        chapter: Some(far.chapter).filter(|n| read && *n > 0),
        volume: Some(far.volume).filter(|n| read && *n > 0),
        halves: rated,
    });
    out
}

/// How far to say: to the end, when all of it is read, in chapters and volumes both.
fn reached(here: &Here, length: Length) -> Far {
    if here.whole {
        here.far.or_further(Far {
            chapter: length.chapters.unwrap_or(0),
            volume: length.volumes.unwrap_or(0),
        })
    } else {
        here.far
    }
}

fn both(here: &Here, there: &There, last: Option<&Last>, length: Length) -> Settled {
    let mut out = Settled::default();
    let mut tell = Tell::default();

    // The furthest wins. What was finished there is finished, whatever is being read again here.
    let far = reached(here, length);
    let ends = here.whole && !there.status.finished();
    let ahead = !there.status.finished() && (ends || far.past(there.far));
    if ahead {
        tell.chapter = Some(far.chapter).filter(|n| *n > there.far.chapter);
        tell.volume = Some(far.volume).filter(|n| *n > there.far.volume);
        tell.status = if ends {
            Some(Status::Completed)
        } else {
            Some(Status::Current).filter(|s| *s != there.status)
        };
    }

    rating(here, there, last, &mut tell, &mut out);

    let was = last.is_some_and(|l| l.saved);
    if there.status == Status::Planning && !ahead {
        match (here.saved, was) {
            (false, false) => out.save = Some(true),
            // Taken off the Watchlist here since. Anything else said of it there is kept, and it with that.
            (false, true) => {
                out.forget =
                    there.far == Far::NOWHERE && there.halves.is_none() && tell == Tell::default();
            }
            _ => {}
        }
    }
    out.tell = Some(tell).filter(|t| *t != Tell::default());
    out
}

/// The score: whichever side changed it since they last met, and the newer when both did, with the other kept.
fn rating(here: &Here, there: &There, last: Option<&Last>, tell: &mut Tell, out: &mut Settled) {
    if here.halves == there.halves {
        return;
    }
    let before = last.and_then(|l| l.halves);
    let (mine, theirs) = (here.halves != before, there.halves != before);
    let keep_mine = match (mine, theirs) {
        (true, true) => match (here.halves, there.halves) {
            (Some(kept), Some(other)) => {
                let mine = here.rated_at.unwrap_or(0) >= there.at;
                out.conflict = Some(if mine {
                    Conflict {
                        kept,
                        other,
                        other_at: there.at,
                        other_here: false,
                    }
                } else {
                    Conflict {
                        kept: other,
                        other: kept,
                        other_at: here.rated_at.unwrap_or(0),
                        other_here: true,
                    }
                });
                mine
            }
            // One took it away and the other changed it: the change is what somebody still thinks.
            (mine, _) => mine.is_some(),
        },
        (mine, _) => mine,
    };
    if keep_mine {
        tell.halves = Some(here.halves.unwrap_or(0));
    } else {
        out.rate = Some(there.halves);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENDED: Length = Length {
        chapters: Some(162),
        volumes: Some(18),
    };
    const GOING: Length = Length {
        chapters: None,
        volumes: None,
    };

    fn far(chapter: i64, volume: i64) -> Far {
        Far { chapter, volume }
    }

    fn read(chapter: i64, volume: i64) -> Here {
        Here {
            far: far(chapter, volume),
            read_at: Some(500),
            ..Here::default()
        }
    }

    fn there(status: Status, chapter: i64, volume: i64) -> There {
        There {
            status,
            far: far(chapter, volume),
            halves: None,
            at: 400,
        }
    }

    fn told(s: &Settled) -> (Option<Status>, Option<i64>, Option<i64>, Option<i64>) {
        let t = s.tell.unwrap_or_default();
        (t.status, t.chapter, t.volume, t.halves)
    }

    #[test]
    fn a_status_has_one_name() {
        for (status, name) in Status::ALL {
            assert_eq!((status.name(), Status::of(name)), (name, Some(status)));
        }
        assert_eq!(Status::of("READING"), None);
    }

    #[test]
    fn what_is_new_to_the_list_goes_on_it_as_it_stands() {
        let new = |here: &Here, length| told(&settle(here, None, None, length));
        let (current, completed) = (Some(Status::Current), Some(Status::Completed));
        assert_eq!(new(&read(12, 0), GOING), (current, Some(12), None, None));
        assert_eq!(new(&read(0, 3), ENDED), (current, None, Some(3), None));
        // All of it, by its volumes: its chapters are read too.
        let whole = Here {
            whole: true,
            ..read(0, 18)
        };
        assert_eq!(new(&whole, ENDED), (completed, Some(162), Some(18), None));
        let saved = Here {
            saved: true,
            ..Here::default()
        };
        assert_eq!(
            new(&saved, GOING),
            (Some(Status::Planning), None, None, None)
        );
        let rated = Here {
            halves: Some(9),
            ..Here::default()
        };
        assert_eq!(new(&rated, ENDED), (completed, None, None, Some(9)));
        assert_eq!(new(&rated, GOING), (current, None, None, Some(9)));
        assert_eq!(
            settle(&Here::default(), None, None, ENDED),
            Settled::default()
        );
    }

    #[test]
    fn the_furthest_place_wins_and_none_is_taken_back() {
        let meet = |here: &Here, there: &There| settle(here, Some(there), None, ENDED);
        let reading = there(Status::Current, 40, 4);
        // Further here, by one count or the other.
        assert_eq!(
            told(&meet(&read(41, 0), &reading)),
            (None, Some(41), None, None)
        );
        assert_eq!(
            told(&meet(&read(0, 5), &reading)),
            (None, None, Some(5), None)
        );
        // As far, or not as far: nothing is said.
        assert_eq!(meet(&read(40, 4), &reading), Settled::default());
        assert_eq!(meet(&read(2, 1), &reading), Settled::default());
        // Read on after it was left, or only meant to be read.
        for status in [Status::Paused, Status::Dropped, Status::Planning] {
            let said = told(&meet(&read(41, 0), &there(status, 40, 4)));
            assert_eq!(
                said,
                (Some(Status::Current), Some(41), None, None),
                "{status:?}"
            );
        }
        // The end.
        let whole = Here {
            whole: true,
            ..read(162, 0)
        };
        let end = (Some(Status::Completed), Some(162), Some(18), None);
        assert_eq!(told(&meet(&whole, &reading)), end);
        // Finished there: finished, whatever is read again here.
        for status in [Status::Completed, Status::Repeating] {
            assert_eq!(meet(&whole, &there(status, 0, 0)), Settled::default());
            assert_eq!(meet(&read(5, 0), &there(status, 3, 0)), Settled::default());
        }
    }

    #[test]
    fn a_rating_is_the_newer_and_the_other_is_offered() {
        let here = |halves, rated_at| Here {
            halves,
            rated_at: Some(rated_at),
            ..Here::default()
        };
        let scored = |halves| There {
            halves,
            ..there(Status::Completed, 9, 1)
        };
        let last = |halves| Last {
            at: 300,
            halves,
            saved: false,
        };
        let meet = |here: &Here, there: &There, last: Option<Last>| {
            let s = settle(here, Some(there), last.as_ref(), ENDED);
            (s.tell.and_then(|t| t.halves), s.rate, s.conflict.is_some())
        };
        // The first meeting: what either has, both have.
        assert_eq!(
            meet(&here(Some(8), 1), &scored(None), None),
            (Some(8), None, false)
        );
        assert_eq!(
            meet(&here(None, 1), &scored(Some(7)), None),
            (None, Some(Some(7)), false)
        );
        assert_eq!(
            meet(&here(Some(7), 1), &scored(Some(7)), None),
            (None, None, false)
        );
        // One changed since: that one.
        let was = Some(last(Some(6)));
        assert_eq!(
            meet(&here(Some(8), 1), &scored(Some(6)), was.clone()),
            (Some(8), None, false)
        );
        assert_eq!(
            meet(&here(Some(6), 1), &scored(Some(7)), was.clone()),
            (None, Some(Some(7)), false)
        );
        // Taken away: taken away on the other side.
        assert_eq!(
            meet(&here(None, 1), &scored(Some(6)), was.clone()),
            (Some(0), None, false)
        );
        assert_eq!(
            meet(&here(Some(6), 1), &scored(None), was.clone()),
            (None, Some(None), false)
        );
        // Taken away on one and changed on the other: the change.
        assert_eq!(
            meet(&here(None, 1), &scored(Some(7)), was.clone()),
            (None, Some(Some(7)), false)
        );
        assert_eq!(
            meet(&here(Some(8), 1), &scored(None), was.clone()),
            (Some(8), None, false)
        );
        // Both changed: the newer, a tie to here, and the other is kept. It was changed there at 400.
        assert_eq!(
            meet(&here(Some(8), 400), &scored(Some(7)), was.clone()),
            (Some(8), None, true)
        );
        assert_eq!(
            meet(&here(Some(8), 399), &scored(Some(7)), was.clone()),
            (None, Some(Some(7)), true)
        );
        let s = settle(
            &here(Some(8), 399),
            Some(&scored(Some(7))),
            was.as_ref(),
            ENDED,
        );
        let kept = Conflict {
            kept: 7,
            other: 8,
            other_at: 399,
            other_here: true,
        };
        assert_eq!(s.conflict, Some(kept));
        let s = settle(
            &here(Some(8), 401),
            Some(&scored(Some(7))),
            was.as_ref(),
            ENDED,
        );
        let kept = Conflict {
            kept: 8,
            other: 7,
            other_at: 400,
            other_here: false,
        };
        assert_eq!(s.conflict, Some(kept));
    }

    #[test]
    fn what_waits_to_be_read_waits_on_both() {
        let saved = Here {
            saved: true,
            ..Here::default()
        };
        let planning = there(Status::Planning, 0, 0);
        let last = |saved| Last {
            at: 300,
            halves: None,
            saved,
        };
        let none = Here::default();
        assert_eq!(settle(&none, Some(&planning), None, GOING).save, Some(true));
        assert_eq!(
            settle(&saved, Some(&planning), None, GOING),
            Settled::default()
        );
        // Taken off here since.
        let off = settle(&none, Some(&planning), Some(&last(true)), GOING);
        assert_eq!((off.forget, off.save), (true, None));
        // But not when more is said of it there.
        let scored = There {
            halves: Some(7),
            ..planning.clone()
        };
        let kept = Last {
            halves: Some(7),
            ..last(true)
        };
        let rated = Here {
            halves: Some(7),
            ..Here::default()
        };
        assert!(!settle(&rated, Some(&scored), Some(&kept), GOING).forget);
        assert!(
            !settle(
                &none,
                Some(&there(Status::Planning, 3, 0)),
                Some(&last(true)),
                GOING
            )
            .forget
        );
        // Taken off there since.
        let off = settle(&saved, None, Some(&last(true)), GOING);
        assert_eq!((off.save, off.tell), (Some(false), None));
        // Saved here since it was last there.
        let on = settle(&saved, None, Some(&last(false)), GOING);
        assert_eq!(told(&on).0, Some(Status::Planning));
        // Begun there: it stays on the Watchlist until somebody takes it off.
        assert_eq!(
            settle(
                &saved,
                Some(&there(Status::Current, 2, 0)),
                Some(&last(true)),
                GOING
            ),
            Settled::default()
        );
    }

    #[test]
    fn what_was_taken_off_the_list_there_stays_off_until_more_is_read() {
        let last = Last {
            at: 500,
            halves: Some(8),
            saved: false,
        };
        let here = Here {
            halves: Some(8),
            rated_at: Some(100),
            ..read(12, 0)
        };
        assert_eq!(settle(&here, None, Some(&last), GOING), Settled::default());
        let more = Here {
            read_at: Some(501),
            ..here.clone()
        };
        let said = told(&settle(&more, None, Some(&last), GOING));
        assert_eq!(said, (Some(Status::Current), Some(12), None, None));
        let rated = Here {
            rated_at: Some(501),
            ..here
        };
        let said = told(&settle(&rated, None, Some(&last), GOING));
        assert_eq!(said, (Some(Status::Current), None, None, Some(8)));
    }

    #[test]
    fn a_work_is_read_when_as_much_is_read_as_there_is() {
        assert!(ENDED.read_by(far(162, 0)) && ENDED.read_by(far(0, 18)));
        assert!(!ENDED.read_by(far(161, 17)));
        assert!(!GOING.read_by(far(900, 90)));
        let none = Length {
            chapters: Some(0),
            volumes: None,
        };
        assert!(!none.read_by(Far::NOWHERE));
    }
}
