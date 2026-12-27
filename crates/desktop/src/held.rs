//! What the page asks before the library is open (Phase 27, found by opening an update as a person would). Opening it
//! takes milliseconds, but an update may reshape it first, and that took five seconds for 4 GB on a fast disk. Every
//! question was answered "still opening" meanwhile, and a page that had asked twice kept that answer for good.
//!
//! So a question is kept until the library is open, and then all of them are answered in the order they were asked.

use std::sync::Mutex;

/// Questions kept, or no longer kept.
pub struct Held<T>(Mutex<Option<Vec<T>>>);

impl<T> Default for Held<T> {
    fn default() -> Self {
        Self(Mutex::new(Some(Vec::new())))
    }
}

impl<T> Held<T> {
    /// The question back, to be answered now; or nothing, and it is kept. `at_once`: it does not need the library.
    pub fn pass(&self, asked: T, at_once: bool) -> Option<T> {
        let mut kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match kept.as_mut() {
            Some(kept) if !at_once => {
                kept.push(asked);
                None
            }
            _ => Some(asked),
        }
    }

    /// The library is open, or will not be: what was kept, first asked first. Nothing is kept from here on.
    pub fn let_go(&self) -> Vec<T> {
        let mut kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        kept.take().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_before_the_library_is_open_is_answered_after_in_order() {
        let held = Held::default();
        assert_eq!(held.pass("watchlist", false), None, "kept");
        assert_eq!(
            held.pass("show the window", true),
            Some("show the window"),
            "what needs no library never waits"
        );
        assert_eq!(held.pass("profiles", false), None);
        assert_eq!(held.let_go(), ["watchlist", "profiles"]);
        assert_eq!(held.pass("home", false), Some("home"), "open: at once");
        assert!(held.let_go().is_empty(), "and nothing is answered twice");
    }
}
