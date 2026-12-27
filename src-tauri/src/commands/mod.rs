//! The Tauri IPC surface — SPEC.md §7: **thin, no logic here.**
//!
//! Every command delegates. If a command starts making decisions, that decision
//! belongs in a module the command calls, so it can be tested without an app
//! handle and reused from somewhere that is not IPC.

pub mod anilist;
pub mod artwork;
pub mod assets;
pub mod backup;
pub mod binge;
pub mod browse;
pub mod cast;
pub mod catalogue;
pub mod closing;
pub mod desktop;
pub mod downloads;
pub mod faces;
pub mod home;
pub mod imports;
pub mod library;
pub mod library_health;
pub mod lists;
pub mod live;
pub mod made;
pub mod offers;
pub mod overlay;
pub mod playback;
pub mod player;
pub mod profiles;
pub mod ratings;
pub mod reading;
pub mod reset;
pub mod search;
pub mod season;
pub mod series;
pub mod shell;
pub mod sources;
pub mod stats;
pub mod subtitles;
pub mod sync;
pub mod system;
pub mod taste;
pub mod thumbs;
pub mod title;
pub mod together;
pub mod torrent;
pub mod voice;
