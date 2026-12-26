//! Live television from a playlist the person supplies (SPEC.md Phase 25). The app ships with no channel, no playlist
//! and no guide, and suggests none (SPEC.md §2.1): everything here reads what somebody pasted.
//!
//! - `m3u` and `xtream` read what channels a service has; `names` tells a channel's name from what is written round it.
//! - `xmltv` reads the guide, and `guide` says whose programmes are whose.
//! - `archive` asks for what a channel has already shown; `record` says when to record and what to call it.
//! - `fetch` asks a service for them, `bring` puts them in the database, `plays` keeps where a channel plays from, which
//!   is as secret as a password, and `titles` finds the catalogue's films among what is on.
//! - `answer` tells a channel that is there from one that is not, `check` asks a whole list, and `quality` says which of
//!   its pictures to play.
//! - `zap` says which channel is up, down, or meant by a number.
//! - `watch` says what to do about the channel being watched, and `desk` makes the recordings.

pub mod answer;
pub mod archive;
pub mod bring;
pub mod check;
pub mod desk;
pub mod fetch;
pub mod guide;
pub mod m3u;
pub mod names;
pub mod plays;
pub mod quality;
pub mod record;
pub mod titles;
pub mod watch;
pub mod xmltv;
pub mod xtream;
pub mod zap;
