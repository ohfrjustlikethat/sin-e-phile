//! Watching with a friend (SPEC.md Phase 27, ADR-0071): two or more people, each with their own copy of a film, kept at
//! the same place in it.
//!
//! There is no server. One person opens a room and gives the others its [`code`]; they come to that person's own PC,
//! through their router, on a line nobody else can read ([`link`]). What is said on it is where the film is and what
//! people say to each other ([`room`]); the rules that keep the players together are [`step`]'s. Where a router lets
//! nobody in, a [`relay`] somebody runs can stand between, and none has to.

pub mod clock;
pub mod code;
pub mod link;
pub mod relay;
pub mod room;
pub mod step;
