//! Finding something to read (Phase 26, ADR-0067).
//!
//! Every manga, comic and book in the catalogue is held in memory while it is wanted, some twenty thousand of them
//! ([`index`]): search asks it for a name or a maker, and the library asks it which work a file is.

pub mod browse;
pub mod elsewhere;
pub mod genres;
pub mod index;

pub use index::{plain, same_person, Because, Found, Guess, WorkIndex};
