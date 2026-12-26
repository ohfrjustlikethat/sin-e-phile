//! Two-way sync (SPEC.md Phase 20, 20.4; ADR-0059; `docs/specs/sync.md`). One service, Trakt, signed into with each
//! person's own Trakt app by the device flow: history, ratings and the watchlist both ways under the spec's nine rules,
//! the collection out, and scrobbling from the player. Every request goes through the app's transport with a time
//! limit, and nothing here is on the app's way: the caller runs it in the background (rule 8).
//!
//! What is read goes to AniList instead, under rules of its own ([`anilist`], Phase 26).

pub mod anilist;
pub mod api;
pub mod auth;
pub mod engine;
pub mod scrobble;

pub use api::{Client, TraktError};
pub use auth::{DeviceCode, Poll, Tokens};
pub use engine::{sync, Report};

/// The service's name in the sync tables.
pub const SERVICE: &str = "trakt";
