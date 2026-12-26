//! What an episode is made of: its opening titles, its recap, its credits and its chapters (SPEC.md Phase 24).
//!
//! A season's episodes are the evidence. What they share near the start is the opening, and what they share at the end is
//! the credits ([`season`]); what an episode shares with the middle of the one before it is a recap ([`recap`]). A file
//! whose own chapters are named says the same without any comparing ([`named`]).
//!
//! **Silent when unsure.** Every answer here ends in a button that jumps over part of a film, so nothing is returned that
//! the evidence does not carry: no button is a small loss, and a wrong one skips the story.
//!
//! Sound decides where it can, and small grey pictures agree or decide where the sound differs (a dub, a silent logo).
//! `docs/specs/binge.md` has the method and its measured results.

pub mod chapters;
pub mod compare;
pub mod credits;
pub mod look;
pub mod named;
pub mod read;
pub mod recap;
pub mod season;
pub mod sound;

use serde::{Deserialize, Serialize};

/// Part of a film, in seconds from its start.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Stretch {
    pub from: f32,
    pub to: f32,
}

impl Stretch {
    pub fn len(&self) -> f32 {
        self.to - self.from
    }

    pub fn is_empty(&self) -> bool {
        self.to <= self.from
    }

    /// Whether the two have any moment in common.
    pub fn meets(&self, other: &Self) -> bool {
        self.from < other.to && other.from < self.to
    }
}

/// The prints of one part of an episode: its sound, and its pictures (none on a PC too small to make them).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prints {
    pub sound: Vec<sound::Moment>,
    pub looks: Vec<look::Look>,
}
