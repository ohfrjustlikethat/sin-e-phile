//! A series that runs on (SPEC.md Phase 24): which copies to read for their openings, recaps, credits and chapters
//! ([`next`], [`read`]), a stream's as far as it has come ([`live`]), what a person wants done about them ([`habit`]),
//! and which episodes to fetch or to play when any will do ([`season`]).
//!
//! How a copy is read is `sinephile-segments`'; what is known is kept by `SegmentRepository`. The reading runs behind
//! everything else, one season at a time, and never says anything it is not sure of.

pub mod evidence;
pub mod habit;
pub mod live;
pub mod next;
pub mod parts;
pub mod read;
pub mod season;
pub mod shelf;

/// Which version of the rules reads a copy now. Raise it when the rules in `sinephile-segments` change what they find,
/// and every copy is read again in its turn.
pub const RULES: i64 = 1;

/// The name of a file on this PC, as this copy of it: the same path holding another file is another copy.
pub fn file_source(file_id: i64, size_bytes: i64, modified_at: Option<&str>) -> String {
    format!("file:{file_id}:{size_bytes}:{}", modified_at.unwrap_or(""))
}

/// The name of a web stream, as this copy of an episode: its size, or its length when the server does not say. Never its
/// address, which may carry a key.
pub fn web_source(item: i64, bytes: Option<u64>, duration: f64) -> String {
    match bytes {
        Some(bytes) => format!("web:{item}:{bytes}"),
        None => format!("web:{item}:{duration:.1}s"),
    }
}

/// The name of one file of a torrent, from its route on this PC's stream server (its hash and its file).
pub fn torrent_source(route: &str) -> String {
    format!("torrent:{route}")
}
