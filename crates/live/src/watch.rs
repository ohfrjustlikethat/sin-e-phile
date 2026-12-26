//! A channel as it is being watched: what to do about it, a few times a second. A channel gives no notice. It stops
//! with the connection still open, ends as if it were a film, or comes slower than it plays, and the player waits
//! through all three without a word. What is decided here is when to wait, when to open it again, when to change the
//! picture's size, and when to say that it is not coming.

use crate::quality::{self, Playing, Size, Wish, BURNT};

/// Seconds a channel has to show its first picture.
pub const PATIENCE: f64 = 10.0;
/// Seconds it may stand still, once playing, before it is opened again.
const STILL: f64 = 12.0;
/// Opened again this often without playing for `STEADY` seconds between, it has stopped.
const TRIES: u32 = 3;
const STEADY: f64 = 30.0;
/// Within this many seconds of the present somebody is watching it live, and changing its size costs them nothing.
const LIVE: f64 = 20.0;
/// A line is measured this seldom.
const MEASURED: f64 = 120.0;
/// What is kept of a channel on the disk, at most, and the room always left on it.
pub const KEPT: f64 = 12e9;
pub const ROOM: f64 = 5e9;

/// What is known of it now. Times are in seconds, by one clock that only goes forward.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Seen {
    pub now: f64,
    /// It has shown a picture since it was last opened.
    pub started: bool,
    pub paused: bool,
    /// It wants to play and has nothing to play.
    pub waiting: bool,
    /// The stream came to an end, or broke off.
    pub over: bool,
    /// Where it is, and the end of what is here.
    pub at: f64,
    pub end: f64,
    /// Bits a second that are coming.
    pub line: f64,
    /// Bytes kept on the disk, and bytes free there.
    pub kept: f64,
    pub free: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Do {
    Nothing,
    /// Open it again, at this size: what was kept of it is lost.
    Open(usize, Why),
    /// Measure what the line would carry of this size.
    Measure(usize),
    /// It is not coming.
    GiveUp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The size is wrong for the line, or another was asked for.
    Size,
    /// It stopped.
    Stopped,
    /// There is no more room for what it was paused over.
    Full,
}

pub struct Watching {
    pub sizes: Vec<Size>,
    pub wish: Wish,
    /// The size playing, an index into `sizes`.
    pub size: usize,
    opened: f64,
    /// When it last played, and how often it was opened again since it last did for long.
    played: f64,
    steady: f64,
    tries: u32,
    /// When it last went up a size, and when it last had to come down from one it had gone up to.
    climbed: Option<f64>,
    burnt: Option<f64>,
    measured: Option<(f64, f64)>,
    /// A size that was asked for, to be opened at the next look.
    asked: bool,
}

impl Watching {
    /// `line`: what is known of the line from the channel before, in bits a second. The clock starts when the channel is
    /// asked for, so the time spent reading its sizes is part of the time it has to come.
    pub fn new(sizes: Vec<Size>, wish: Wish, line: Option<f64>) -> Self {
        let size = quality::first(&sizes, wish, line);
        Self {
            sizes,
            wish,
            size,
            opened: 0.0,
            played: 0.0,
            steady: 0.0,
            tries: 0,
            climbed: None,
            burnt: None,
            measured: None,
            asked: false,
        }
    }

    /// Where the size playing now is; `None` when the channel has one, at its own address. A size whose sound is apart
    /// needs the channel's own address too, and the player then chooses for itself.
    pub fn address(&self) -> Option<&str> {
        let size = self.sizes.get(self.size)?;
        (!size.apart).then_some(size.address.as_str())
    }

    /// Somebody chose a size, or to leave it to the app.
    pub fn choose(&mut self, height: Option<u32>) {
        self.wish.height = height;
        self.burnt = None;
        self.asked = height.is_some() && quality::first(&self.sizes, self.wish, None) != self.size;
    }

    /// The line was measured, in bits a second, or could not be.
    pub fn measured(&mut self, now: f64, line: Option<f64>) {
        self.measured = Some((now, line.unwrap_or(0.0)));
    }

    fn open(&mut self, now: f64, size: usize, why: Why) -> Do {
        self.size = size;
        self.opened = now;
        self.played = now;
        self.steady = now;
        self.measured = None;
        Do::Open(size, why)
    }

    fn again(&mut self, now: f64) -> Do {
        self.tries += 1;
        if self.tries > TRIES {
            return Do::GiveUp;
        }
        self.open(now, self.size, Why::Stopped)
    }

    pub fn look(&mut self, s: Seen) -> Do {
        let now = s.now;
        if self.asked {
            self.asked = false;
            let size = quality::first(&self.sizes, self.wish, None);
            return self.open(now, size, Why::Size);
        }
        if s.paused {
            // Standing still is what was asked for. It goes on being kept until there is no room.
            self.played = now;
            self.steady = now;
            let full = s.kept > KEPT || (s.free > 0.0 && s.free < ROOM);
            return if full {
                self.open(now, self.size, Why::Full)
            } else {
                Do::Nothing
            };
        }
        if !s.started {
            // One that never showed a picture is given up at once; one that did may come back.
            return match (now - self.opened > PATIENCE || s.over, self.tries) {
                (false, _) => Do::Nothing,
                (true, 0) => Do::GiveUp,
                (true, _) => self.again(now),
            };
        }
        if s.over && s.end - s.at < 1.0 {
            return self.again(now);
        }
        if !s.waiting {
            self.played = now;
            if now - self.steady > STEADY {
                self.tries = 0;
            }
        } else {
            self.steady = now;
        }
        if now - self.played > STILL && s.line < 1.0 {
            return self.again(now);
        }
        if s.end - s.at > LIVE {
            // Gone back: changing the size would lose the moment being watched.
            return Do::Nothing;
        }
        let playing = Playing {
            line: s.line,
            ahead: s.end - s.at,
            waiting: s.waiting,
            since: now - self.opened,
            burnt: self.burnt.map(|at| now - at),
            tried: self.measured.map(|(_, line)| line),
        };
        if let Some(size) = quality::change(&self.sizes, self.size, self.wish, playing) {
            // Down once is a line that was slow for a while, and it is tried again in a minute. Down again soon after
            // going up is a line that cannot, and trying it every minute would be a gap every minute.
            if size < self.size {
                self.climbed = Some(now);
            } else if self.climbed.is_some_and(|at| now - at < BURNT) {
                self.burnt = Some(now);
            }
            return self.open(now, size, Why::Size);
        }
        // Worth asking whether the line carries the next size up only when nothing else stands in its way.
        let hopeful = Playing {
            tried: Some(f64::MAX),
            ..playing
        };
        let stale = self.measured.is_none_or(|(at, _)| now - at > MEASURED);
        match quality::change(&self.sizes, self.size, self.wish, hopeful) {
            Some(size) if size < self.size && stale => {
                self.measured = Some((now, 0.0));
                // By the next size up: enough of it to tell, and not so much that what is playing goes short.
                Do::Measure(self.size - 1)
            }
            _ => Do::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes() -> Vec<Size> {
        [(1080, 6_000_000), (720, 3_000_000), (360, 900_000)]
            .map(|(height, bits)| Size {
                bits,
                height: Some(height),
                address: format!("https://tv.example/{height}.m3u8"),
                apart: false,
            })
            .to_vec()
    }

    fn watching(line: Option<f64>) -> Watching {
        Watching::new(sizes(), Wish::default(), line)
    }

    /// Playing as it should, a few seconds behind the present.
    fn well(now: f64) -> Seen {
        Seen {
            now,
            started: true,
            at: now,
            end: now + 8.0,
            line: 8e6,
            free: 1e12,
            ..Seen::default()
        }
    }

    #[test]
    fn one_that_never_shows_a_picture_is_given_up_in_ten_seconds() {
        let mut w = watching(None);
        let nothing = |now| Seen {
            now,
            free: 1e12,
            ..Seen::default()
        };
        assert_eq!(w.look(nothing(9.9)), Do::Nothing);
        assert_eq!(w.look(nothing(10.1)), Do::GiveUp);
        // Refused at once, it is not waited for.
        assert_eq!(
            watching(None).look(Seen {
                over: true,
                ..nothing(0.3)
            }),
            Do::GiveUp
        );
        assert_eq!(
            watching(None).look(Seen {
                paused: true,
                ..nothing(30.0)
            }),
            Do::Nothing
        );
    }

    #[test]
    fn one_that_stops_is_opened_again_and_in_the_end_given_up() {
        let mut w = watching(None);
        assert_eq!(w.look(well(1.0)), Do::Nothing);
        let still = |now| Seen {
            waiting: true,
            line: 0.0,
            at: 9.0,
            end: 9.0,
            ..well(now)
        };
        assert_eq!(w.look(still(12.9)), Do::Nothing);
        assert_eq!(w.look(still(13.1)), Do::Open(0, Why::Stopped));
        // It does not come back.
        let nothing = |now| Seen {
            started: false,
            ..still(now)
        };
        assert_eq!(w.look(nothing(20.0)), Do::Nothing);
        assert_eq!(w.look(nothing(23.2)), Do::Open(0, Why::Stopped));
        assert_eq!(w.look(nothing(33.3)), Do::Open(0, Why::Stopped));
        assert_eq!(w.look(nothing(43.4)), Do::GiveUp);
    }

    #[test]
    fn one_that_plays_well_again_is_forgiven() {
        let mut w = watching(None);
        let over = |now| Seen {
            over: true,
            at: now,
            end: now,
            ..well(now)
        };
        for round in 0..6 {
            let start = f64::from(round) * 100.0;
            assert_eq!(
                w.look(over(start + 1.0)),
                Do::Open(0, Why::Stopped),
                "round {round}"
            );
            for second in 2..40 {
                w.look(well(start + f64::from(second)));
            }
        }
    }

    #[test]
    fn one_that_plays_for_ten_seconds_at_a_time_is_given_up_too() {
        let mut w = watching(None);
        let mut said = Vec::new();
        for round in 0..4 {
            let start = f64::from(round) * 11.0;
            for second in 1..11 {
                w.look(well(start + f64::from(second)));
            }
            said.push(w.look(Seen {
                over: true,
                end: start + 11.0,
                ..well(start + 11.0)
            }));
        }
        assert_eq!(said[..3], [Do::Open(0, Why::Stopped); 3]);
        assert_eq!(said[3], Do::GiveUp);
    }

    #[test]
    fn a_stream_that_is_over_is_watched_to_its_end_first() {
        let mut w = watching(None);
        assert_eq!(
            w.look(Seen {
                over: true,
                at: 5.0,
                end: 90.0,
                ..well(5.0)
            }),
            Do::Nothing
        );
        assert_eq!(
            w.look(Seen {
                over: true,
                at: 89.5,
                end: 90.0,
                ..well(90.0)
            }),
            Do::Open(0, Why::Stopped)
        );
    }

    #[test]
    fn a_pause_lasts_as_long_as_there_is_room() {
        let mut w = watching(None);
        w.look(well(1.0));
        let paused = |now, kept| Seen {
            paused: true,
            at: 1.0,
            end: now,
            kept,
            ..well(now)
        };
        assert_eq!(w.look(paused(7200.0, 11e9)), Do::Nothing);
        // And playing on from it is not a channel that stood still.
        assert_eq!(
            w.look(Seen {
                at: 1.0,
                end: 7201.0,
                ..well(7201.0)
            }),
            Do::Nothing
        );
        assert_eq!(w.look(paused(9000.0, 12.1e9)), Do::Open(0, Why::Full));
        assert_eq!(
            w.look(Seen {
                free: 4e9,
                ..paused(9100.0, 1e9)
            }),
            Do::Open(0, Why::Full)
        );
    }

    #[test]
    fn a_line_too_slow_gets_a_smaller_picture_but_not_while_gone_back() {
        let mut w = watching(None);
        w.look(well(1.0));
        let slow = |now, end| Seen {
            line: 3.5e6,
            at: now,
            end,
            ..well(now)
        };
        assert_eq!(w.look(slow(10.0, 12.0)), Do::Open(2, Why::Size));
        // Half a minute back is a moment somebody chose; its size would cost them that.
        let mut w = watching(None);
        w.look(well(1.0));
        let back = Seen {
            waiting: true,
            at: 70.0,
            end: 100.0,
            ..slow(100.0, 100.0)
        };
        assert_eq!(w.look(back), Do::Nothing);
        assert_eq!(w.look(Seen { at: 98.0, ..back }), Do::Open(2, Why::Size));
    }

    #[test]
    fn a_larger_picture_is_tried_once_the_line_is_known_to_carry_it() {
        let mut w = watching(Some(4.5e6));
        assert_eq!(w.size, 1);
        assert_eq!(w.address(), Some("https://tv.example/720.m3u8"));
        assert_eq!(w.look(well(30.0)), Do::Nothing);
        assert_eq!(w.look(well(61.0)), Do::Measure(0));
        assert_eq!(w.look(well(62.0)), Do::Nothing, "asked once");
        w.measured(63.0, Some(5e6));
        assert_eq!(w.look(well(64.0)), Do::Nothing, "it does not carry it");
        assert_eq!(w.look(well(180.0)), Do::Nothing, "and is not asked soon");
        assert_eq!(w.look(well(190.0)), Do::Measure(0), "asked again later");
        w.measured(191.0, Some(40e6));
        assert_eq!(w.look(well(192.0)), Do::Open(0, Why::Size));
        // Too much after all, and soon: back down, and not up again for ten minutes.
        let slow = Seen {
            line: 3.9e6,
            at: 200.0,
            end: 201.0,
            ..well(200.0)
        };
        assert_eq!(w.look(slow), Do::Open(2, Why::Size));
        assert_eq!(w.look(well(400.0)), Do::Nothing);
        assert_eq!(w.look(well(801.0)), Do::Measure(1));
    }

    #[test]
    fn a_line_that_was_slow_for_a_while_has_its_picture_back_in_a_minute() {
        let mut w = watching(None);
        w.look(well(1.0));
        let slow = Seen {
            line: 1.3e6,
            at: 20.0,
            end: 21.0,
            ..well(20.0)
        };
        assert_eq!(w.look(slow), Do::Open(2, Why::Size));
        assert_eq!(w.look(well(79.0)), Do::Nothing);
        assert_eq!(w.look(well(81.0)), Do::Measure(1));
        w.measured(82.0, Some(40e6));
        assert_eq!(w.look(well(83.0)), Do::Open(0, Why::Size), "in one step");
        // An hour later it is slow again: that is another bad minute, not a line that cannot.
        w.look(well(3_600.0));
        let slow = Seen {
            line: 1.3e6,
            at: 3_700.0,
            end: 3_701.0,
            ..well(3_700.0)
        };
        assert_eq!(w.look(slow), Do::Open(2, Why::Size));
        assert_eq!(w.look(well(3_761.0)), Do::Measure(1));
    }

    #[test]
    fn a_size_asked_for_is_kept() {
        let mut w = watching(None);
        w.look(well(1.0));
        w.choose(Some(720));
        assert_eq!(w.look(well(2.0)), Do::Open(1, Why::Size));
        let slow = Seen {
            line: 1e6,
            at: 60.0,
            end: 60.5,
            ..well(60.0)
        };
        assert_eq!(w.look(slow), Do::Nothing);
        w.choose(Some(720));
        assert_eq!(w.look(well(61.0)), Do::Nothing, "it is that size already");
        w.choose(None);
        assert_eq!(
            w.look(Seen {
                at: 62.0,
                end: 62.5,
                ..slow
            }),
            Do::Open(2, Why::Size)
        );
    }

    #[test]
    fn one_whose_sound_is_apart_plays_from_its_own_address() {
        let mut apart = sizes();
        apart[0].apart = true;
        let w = Watching::new(apart, Wish::default(), None);
        assert_eq!(w.address(), None);
        assert_eq!(
            Watching::new(Vec::new(), Wish::default(), None).address(),
            None
        );
    }
}
