//! Where somebody is in what they read (Phase 26): the part to open next, what is around it, and keeping their place.
//!
//! A place is kept where a film's is: the page or the character reached in the seconds, and how many there are in the
//! length. A part is finished when its last page was in front of somebody, which is recorded as a film watched to its end
//! is, so that everything that knows of a film watched knows of a book read.

use sinephile_persistence::repositories::profiles::PlaybackPosition;
use sinephile_persistence::repositories::{
    LastRead, Part, PartFile, Place, ProfileRepository, WorkRepository,
};
use sinephile_persistence::{Db, DbError};

/// Seconds with a book open before it counts as having been read at all.
const A_SITTING: i64 = 30;
/// Works looked at for what is being read. More than anybody reads at once, and one left alone this long is not.
const LOOKED_AT: i64 = 200;

/// How a part stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Unread,
    /// Somewhere in it: again, perhaps.
    Begun,
    Finished,
}

pub fn standing(part: &Part) -> Standing {
    match &part.place {
        Some(place) if place.at < place.of => Standing::Begun,
        _ if part.finished => Standing::Finished,
        // The end was reached and never recorded: the app was closed on the last page.
        Some(place) if place.of > 0 => Standing::Finished,
        _ => Standing::Unread,
    }
}

/// The part of a work to open next.
#[derive(Debug, Clone, PartialEq)]
pub struct Going {
    pub work: i64,
    pub part: Part,
    /// Whether anything of the work was read before.
    pub begun: bool,
    /// The file whose cover it wears: the part's own, or where that was only fetched to be read, the first of the
    /// person's own. `None` where none of the work is theirs.
    pub cover: Option<PartFile>,
}

impl Going {
    fn to(work: i64, part: &Part, among: &[Part], begun: bool) -> Self {
        let own = |p: &Part| p.file.clone().filter(|f| !f.fetched);
        Self {
            work,
            part: part.clone(),
            begun,
            cover: own(part).or_else(|| among.iter().find_map(own)),
        }
    }
}

/// What somebody should open of a work: the part they are in, else the first unread one after the last they read, else
/// the first unread one. `None` when all of it was read, or none of it is here.
pub fn next_of(work: i64, parts: &[Part], last: Option<i64>) -> Option<Going> {
    next_among(work, parts, last, |p| p.file.is_some())
}

/// The same, where `there` says which parts can be opened: one that a source has is as good as one with a file here.
pub fn next_among(
    work: i64,
    parts: &[Part],
    last: Option<i64>,
    there: impl Fn(&Part) -> bool,
) -> Option<Going> {
    let at = last.and_then(|id| parts.iter().position(|p| p.id == id));
    let begun = at.is_some() || parts.iter().any(|p| standing(p) != Standing::Unread);
    let going = |part: &Part| Going::to(work, part, parts, begun);
    if let Some(at) = at {
        if standing(&parts[at]) == Standing::Begun && there(&parts[at]) {
            return Some(going(&parts[at]));
        }
    }
    let unread = |p: &&Part| there(p) && standing(p) != Standing::Finished;
    let after = at.map_or(0, |at| at + 1);
    parts[after..]
        .iter()
        .find(unread)
        .or_else(|| parts[..after].iter().find(unread))
        .map(going)
}

/// What a profile is reading, the last read first. A work with nothing left to read here is not in it, nor one taken off
/// it by hand until it is read again.
pub async fn being_read(db: &Db, profile: i64, limit: usize) -> Result<Vec<Going>, DbError> {
    let works = WorkRepository::new(db);
    let hidden = ProfileRepository::new(db)
        .hidden_from_continue(profile)
        .await?;
    let mut out = Vec::new();
    for LastRead { work, part, .. } in works.last_read(profile, LOOKED_AT).await? {
        if out.len() >= limit {
            break;
        }
        if hidden.contains(&work) {
            continue;
        }
        let parts = works.parts(profile, work).await?;
        out.extend(next_of(work, &parts, Some(part)));
    }
    Ok(out)
}

/// What to open of a work, of the parts that are `there`: the next of it, or when all of those were read, the first of
/// them again.
pub fn to_open_among(work: i64, parts: &[Part], there: impl Fn(&Part) -> bool) -> Option<Going> {
    next_among(work, parts, last_of(parts), &there).or_else(|| {
        let first = parts.iter().find(|p| there(p))?;
        Some(Going::to(work, first, parts, false))
    })
}

/// The parts that are `there` before and after one.
pub fn around_among(
    parts: &[Part],
    part: i64,
    there: impl Fn(&Part) -> bool,
) -> (Option<&Part>, Option<&Part>) {
    let Some(at) = parts.iter().position(|p| p.id == part) else {
        return (None, None);
    };
    (
        parts[..at].iter().rfind(|p| there(p)),
        parts[at + 1..].iter().find(|p| there(p)),
    )
}

/// The part of a work read last: the latest place among its parts.
pub fn last_of(parts: &[Part]) -> Option<i64> {
    parts
        .iter()
        .filter_map(|p| p.place.as_ref().map(|at| (&at.read_at, p.id)))
        .max()
        .map(|(_, id)| id)
}

/// What to open of one work: the next of it, or when all that is here was read, its first part again. `None` when none
/// of it is here.
pub async fn to_open(db: &Db, profile: i64, work: i64) -> Result<Option<Going>, DbError> {
    let works = WorkRepository::new(db);
    let parts = works.parts(profile, work).await?;
    Ok(to_open_among(work, &parts, |p| p.file.is_some()))
}

/// The parts with files before and after one.
pub fn around(parts: &[Part], part: i64) -> (Option<&Part>, Option<&Part>) {
    around_among(parts, part, |p| p.file.is_some())
}

/// Keep the place somebody is at: `at` of `of`, counted from 1 when they are pages.
pub async fn keep_place(db: &Db, profile: i64, part: i64, at: i64, of: i64) -> Result<(), DbError> {
    ProfileRepository::new(db)
        .save_position(
            profile,
            &PlaybackPosition {
                media_item_id: part,
                position_seconds: at.clamp(0, of.max(0)),
                duration_seconds: Some(of.max(0)),
                audio_language: None,
                subtitle_language: None,
            },
        )
        .await
}

/// A sitting ends, having lasted `seconds`: the book was put down, or its last page was read. Returns whether that
/// finished it.
pub async fn put_down(
    db: &Db,
    profile: i64,
    part: i64,
    place: &Place,
    seconds: i64,
) -> Result<bool, DbError> {
    keep_place(db, profile, part, place.at, place.of).await?;
    let finished = place.of > 0 && place.at >= place.of;
    if finished || seconds >= A_SITTING {
        ProfileRepository::new(db)
            .record_viewing(profile, part, seconds.max(0), finished, place.at)
            .await?;
    }
    Ok(finished)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sinephile_persistence::repositories::Numbers;

    fn part(id: i64, here: bool, place: Option<(i64, i64)>, finished: bool) -> Part {
        Part {
            id,
            numbers: Numbers::default(),
            name: format!("Volume {id}"),
            file: here.then(|| PartFile {
                id,
                path: String::new(),
                size: 1,
                fetched: false,
            }),
            place: place.map(|(at, of)| Place {
                at,
                of,
                read_at: String::new(),
            }),
            finished,
        }
    }

    fn opens(parts: &[Part], last: Option<i64>) -> Option<i64> {
        next_of(9, parts, last).map(|g| g.part.id)
    }

    #[test]
    fn a_part_a_source_has_is_gone_on_to_like_one_that_is_here() {
        let read = part(1, true, Some((20, 20)), true);
        let parts = [
            read,
            part(-1, false, None, false),
            part(3, true, None, false),
        ];
        let there = |p: &Part| p.file.is_some() || p.id == -1;
        let id = |g: Option<Going>| g.map(|g| g.part.id);
        assert_eq!(id(to_open_among(9, &parts, there)), Some(-1));
        assert_eq!(id(to_open_among(9, &parts, |p| p.file.is_some())), Some(3));
        let beside = |(a, b): (Option<&Part>, Option<&Part>)| (a.map(|p| p.id), b.map(|p| p.id));
        assert_eq!(beside(around_among(&parts, 1, there)), (None, Some(-1)));
        assert_eq!(beside(around(&parts, 3)), (Some(1), None));
        // All read: the first of those there, again.
        let done = [part(1, false, None, true), part(2, true, None, true)];
        let again = to_open_among(9, &done, |p| p.file.is_some()).unwrap();
        assert_eq!((again.part.id, again.begun), (2, false));
    }

    #[test]
    fn a_chapter_fetched_to_be_read_wears_the_cover_of_the_persons_own() {
        let mut lent = part(3, true, Some((4, 12)), false);
        lent.file.as_mut().unwrap().fetched = true;
        let worn = |parts: &[Part], last| {
            let cover = next_of(9, parts, Some(last)).unwrap().cover;
            cover.map(|f| f.id)
        };
        let read = |id| part(id, true, Some((20, 20)), true);
        assert_eq!(worn(&[read(1), read(2), lent.clone()], 3), Some(1));
        assert_eq!(worn(&[lent], 3), None);
        assert_eq!(worn(&[read(1), part(2, true, None, false)], 1), Some(2));
    }

    #[test]
    fn the_next_to_open_is_the_one_being_read_then_the_one_after() {
        let read = |id| part(id, true, Some((200, 200)), true);
        let new = |id| part(id, true, None, false);
        // Nothing read: the first.
        assert_eq!(opens(&[new(1), new(2)], None), Some(1));
        // In the middle of the second.
        let middle = part(2, true, Some((30, 200)), false);
        assert_eq!(opens(&[read(1), middle, new(3)], Some(2)), Some(2));
        // The second finished: the third, whatever is unread before it.
        assert_eq!(opens(&[new(1), read(2), new(3)], Some(2)), Some(3));
        // Nothing after: what was passed over.
        assert_eq!(opens(&[new(1), read(2), read(3)], Some(3)), Some(1));
        // One that is not here is stepped over, and one that was read long ago too.
        let away = part(2, false, None, false);
        assert_eq!(opens(&[read(1), away, read(3), new(4)], Some(1)), Some(4));
        assert_eq!(opens(&[read(1), read(2)], Some(2)), None);
        assert_eq!(opens(&[], None), None);
        // All of it read: the first that is here, again.
        let gone = part(1, false, None, true);
        let first =
            to_open_among(9, &[gone.clone(), read(2), read(3)], |p| p.file.is_some()).unwrap();
        assert_eq!((first.part.id, first.begun), (2, false));
        assert_eq!(to_open_among(9, &[gone], |p| p.file.is_some()), None);
        // One with no length was never read.
        assert_eq!(
            standing(&part(1, true, Some((0, 0)), false)),
            Standing::Unread
        );
        assert_eq!(
            standing(&part(1, true, Some((9, 9)), false)),
            Standing::Finished
        );
        // Being read again is being read.
        let again = part(1, true, Some((5, 200)), true);
        assert_eq!(standing(&again), Standing::Begun);
        assert_eq!(opens(&[again, new(2)], Some(1)), Some(1));
    }

    #[test]
    fn the_parts_around_one_are_those_that_are_here() {
        let parts = [
            part(1, true, None, false),
            part(2, false, None, false),
            part(3, true, None, false),
        ];
        let ids = |p: i64| {
            let (before, after) = around(&parts, p);
            (before.map(|p| p.id), after.map(|p| p.id))
        };
        assert_eq!(ids(1), (None, Some(3)));
        assert_eq!(ids(2), (Some(1), Some(3)));
        assert_eq!(ids(3), (Some(1), None));
        assert_eq!(ids(4), (None, None));
    }
}
