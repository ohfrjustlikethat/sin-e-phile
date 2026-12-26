//! The books that are open. Each has a number the page asks for its pages by; one not looked at for a while is closed,
//! and opened again when the next page is asked for, so nobody notices.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::archive;
use crate::book::{self, Book};
use crate::cover;
use crate::error::Refusal;
use crate::info::Direction;
use crate::panels::{self, Panel};

/// Books kept open at once: the one being read, the next, and the one just left.
const MOST: usize = 3;
/// How long one stays open with no page of it asked for.
pub const IDLE: Duration = Duration::from_secs(10 * 60);

/// Panels found, by page and by whether it is read from right to left.
type Found = HashMap<(usize, bool), Arc<Vec<Panel>>>;

pub struct Open {
    pub book: Book,
    panels: Mutex<Found>,
}

impl Open {
    /// The panels of a page, in reading order; the page itself when they are not certain, or it does not open.
    pub fn panels(&self, page: usize, direction: Direction) -> Arc<Vec<Panel>> {
        let rtl = direction == Direction::RightToLeft;
        if let Some(found) = self.found().get(&(page, rtl)) {
            return Arc::clone(found);
        }
        let found = match &self.book {
            Book::Pictures(b) => b
                .page(page, None)
                .ok()
                .and_then(|p| cover::decoded(&p.bytes))
                .map_or_else(|| vec![Panel::PAGE], |p| panels::find(&p, rtl)),
            Book::Words(_) => vec![Panel::PAGE],
        };
        let found = Arc::new(found);
        self.found().insert((page, rtl), Arc::clone(&found));
        found
    }

    fn found(&self) -> std::sync::MutexGuard<'_, Found> {
        self.panels.lock().unwrap_or_else(|e| e.into_inner())
    }
}

struct Seat {
    number: u32,
    path: PathBuf,
    open: Option<(Arc<Open>, Instant)>,
}

/// The books that are open, and those that were.
pub struct Desk {
    scratch: PathBuf,
    next: AtomicU32,
    seats: Mutex<Vec<Seat>>,
}

impl Desk {
    /// `scratch` is the desk's own folder, for what has to be unpacked.
    pub fn new(scratch: PathBuf) -> Self {
        archive::sweep(&scratch);
        Self {
            scratch,
            next: AtomicU32::new(1),
            seats: Mutex::default(),
        }
    }

    fn seats(&self) -> std::sync::MutexGuard<'_, Vec<Seat>> {
        self.seats.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Open a book, or find it open. Reading a file can take a while: not for a thread that must answer.
    pub fn open(&self, path: &Path) -> Result<(u32, Arc<Open>), Refusal> {
        let known = self
            .seats()
            .iter()
            .find(|s| s.path == path)
            .map(|s| s.number);
        let number = known.unwrap_or_else(|| self.next.fetch_add(1, Ordering::Relaxed));
        if let Some(open) = known.and_then(|n| self.here(n)) {
            return Ok((number, open));
        }
        self.sit(number, path).map(|open| (number, open))
    }

    /// A book by its number, opened again if it was closed. `None` for a number nobody was given.
    pub fn get(&self, number: u32) -> Option<Result<Arc<Open>, Refusal>> {
        if let Some(open) = self.here(number) {
            return Some(Ok(open));
        }
        let path = self
            .seats()
            .iter()
            .find(|s| s.number == number)
            .map(|s| s.path.clone())?;
        Some(self.sit(number, &path))
    }

    fn here(&self, number: u32) -> Option<Arc<Open>> {
        let mut seats = self.seats();
        let seat = seats.iter_mut().find(|s| s.number == number)?;
        let (open, used) = seat.open.as_mut()?;
        *used = Instant::now();
        Some(Arc::clone(open))
    }

    fn sit(&self, number: u32, path: &Path) -> Result<Arc<Open>, Refusal> {
        let open = Arc::new(Open {
            book: book::open(path, &self.scratch)?,
            panels: Mutex::default(),
        });
        let mut seats = self.seats();
        let now = Instant::now();
        match seats.iter_mut().find(|s| s.number == number) {
            // Two pages asked for it at once, and the other was quicker.
            Some(Seat {
                open: Some((there, used)),
                ..
            }) => {
                *used = now;
                return Ok(Arc::clone(there));
            }
            Some(seat) => seat.open = Some((Arc::clone(&open), now)),
            None => seats.push(Seat {
                number,
                path: path.to_path_buf(),
                open: Some((Arc::clone(&open), now)),
            }),
        }
        let mut used: Vec<Instant> = seats
            .iter()
            .filter_map(|s| s.open.as_ref().map(|o| o.1))
            .collect();
        used.sort_unstable();
        if used.len() > MOST {
            let oldest = used[used.len() - MOST];
            for seat in seats.iter_mut() {
                if seat.open.as_ref().is_some_and(|o| o.1 < oldest) {
                    seat.open = None;
                }
            }
        }
        Ok(open)
    }

    /// Close what nobody has looked at since `idle` ago. Returns how many.
    pub fn idle(&self, idle: Duration) -> usize {
        let mut closed = 0;
        for seat in self.seats().iter_mut() {
            if seat.open.as_ref().is_some_and(|o| o.1.elapsed() >= idle) {
                seat.open = None;
                closed += 1;
            }
        }
        closed
    }

    pub fn are_open(&self) -> usize {
        self.seats().iter().filter(|s| s.open.is_some()).count()
    }
}
