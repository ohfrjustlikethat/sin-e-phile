//! Voice search (Phase 21, docs/specs/voice-search.md): Windows' own offline speech ([`sapi`]), and what was heard as
//! a search ([`clean`]).

pub mod clean;
#[cfg(windows)]
pub mod mic;
#[cfg(windows)]
pub mod sapi;
pub mod speech_end;
