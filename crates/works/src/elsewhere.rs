//! What somebody read somewhere else, as a list says it (AniList's, or MyAnimeList's file): a number of chapters, one of
//! volumes, and whether that was the end.
//!
//! The parts of the work that are here are marked read, and the number is kept beside them ([`reached`]): the chapters an
//! add-on offers are no parts of the work until one is opened, and "read to 120" is true of them as well.

use std::collections::{HashMap, HashSet};

use sinephile_persistence::repositories::{
    CredentialRepository, Numbers, Part, Work, WorkRepository,
};
use sinephile_persistence::{Db, DbError};

/// Chapters read before somebody is reading a thing, and not trying it.
const TRIED: i64 = 3;

/// How far somebody is, by a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Reached {
    pub chapter: i64,
    pub volume: i64,
    /// All of it, whatever the numbers say.
    pub all: bool,
    /// The list says it is being read or was, and not that it was put aside or is only meant to be.
    pub reading: bool,
}

/// How a profile keeps how far a list last said it is in a work: this, and the work's number here. The chapter, the
/// volume, and when they were read; no time once somebody has said they did not read it.
const KEPT: &str = "reading.reached.";

/// How far a list said somebody is in a work: its chapters and its volumes, nought where it said nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Far {
    pub chapter: i64,
    pub volume: i64,
    /// When they were read, as near as the list says.
    pub at: String,
}

async fn said(db: &Db, profile: i64, work: i64) -> Result<Far, DbError> {
    let kept = CredentialRepository::new(db)
        .get(profile, &format!("{KEPT}{work}"))
        .await?
        .unwrap_or_default();
    let mut said = kept.splitn(3, ' ');
    let mut next = || said.next().unwrap_or_default();
    Ok(Far {
        chapter: next().parse().unwrap_or(0),
        volume: next().parse().unwrap_or(0),
        at: next().to_owned(),
    })
}

async fn say(db: &Db, profile: i64, work: i64, far: &Far) -> Result<(), DbError> {
    let far = format!("{} {} {}", far.chapter, far.volume, far.at);
    CredentialRepository::new(db)
        .set(profile, &format!("{KEPT}{work}"), far.trim_end())
        .await
}

/// How far somebody is in a work by a list kept elsewhere: nowhere, once they have said they did not read it.
pub async fn reached(db: &Db, profile: i64, work: i64) -> Result<Far, DbError> {
    let far = said(db, profile, work).await?;
    Ok(if far.at.is_empty() {
        Far::default()
    } else {
        far
    })
}

/// Somebody says they have read none of it, whatever a list said. It says so again only when it says more.
pub async fn forget(db: &Db, profile: i64, work: i64) -> Result<(), DbError> {
    let mut far = said(db, profile, work).await?;
    if far.at.is_empty() {
        return Ok(());
    }
    far.at.clear();
    say(db, profile, work, &far).await
}

/// A part an add-on offers, made one of the work's own. One that is read by what a list said stays read.
pub async fn take(
    db: &Db,
    profile: i64,
    work: i64,
    numbers: Numbers,
    name: &str,
    read: bool,
) -> Result<i64, DbError> {
    let works = WorkRepository::new(db);
    let id = works.part(work, numbers, name).await?;
    let far = reached(db, profile, work).await?;
    if read && !far.at.is_empty() {
        works.read_elsewhere(profile, &[id], None, &far.at).await?;
    }
    Ok(id)
}

/// What is read here once it is known.
#[derive(Debug, PartialEq)]
struct Marks {
    read: Vec<i64>,
    /// The last part they reached, of those here.
    last: Option<i64>,
    /// A part to make, because none here says where they are.
    place: Option<(Numbers, String)>,
}

/// Read here what was read there: its parts that are here, and where somebody is when that part is not. Those in `leave`
/// stay as they are. Returns the parts that were marked. `at` is as the database keeps a time.
pub async fn read(
    db: &Db,
    profile: i64,
    work: &Work,
    parts: &[Part],
    to: Reached,
    leave: &HashSet<i64>,
    at: &str,
) -> Result<Vec<i64>, DbError> {
    let works = WorkRepository::new(db);
    let Marks {
        mut read,
        mut last,
        place,
    } = marks(&work.title, parts, to, leave);
    if let Some((numbers, name)) = place {
        let id = works.part(work.id, numbers, &name).await?;
        if !leave.contains(&id) {
            read.push(id);
            last = Some(id);
        }
    }
    if !read.is_empty() {
        works.read_elsewhere(profile, &read, last, at).await?;
    }
    let before = said(db, profile, work.id).await?;
    if to.chapter > before.chapter || to.volume > before.volume {
        let far = Far {
            chapter: to.chapter.max(before.chapter),
            volume: to.volume.max(before.volume),
            at: at.to_owned(),
        };
        say(db, profile, work.id, &far).await?;
    }
    Ok(read)
}

fn marks(title: &str, parts: &[Part], to: Reached, leave: &HashSet<i64>) -> Marks {
    let again = restarts(parts);
    let (chapter, volume) = (to.chapter as f64, to.volume as f64);
    let reached = |p: &Part| {
        let (v, c) = ends(p);
        to.all || (!again && c.is_some_and(|n| n <= chapter)) || v.is_some_and(|n| n <= volume)
    };
    let read = parts
        .iter()
        .filter(|p| !p.finished && !leave.contains(&p.id) && reached(p))
        .map(|p| p.id)
        .collect();
    let said = parts.iter().any(|p| {
        let (v, c) = ends(p);
        (to.chapter > 0 && c.is_some_and(|n| n >= chapter))
            || (to.volume > 0 && v.is_some_and(|n| n >= volume))
    });
    let numbers = |volume, chapter| Numbers { volume, chapter };
    let begun = to.reading && (to.all || to.chapter >= TRIED || to.volume >= 1);
    let place = if said || !begun {
        None
    } else if to.chapter > 0 {
        Some((
            numbers(None, Some(chapter)),
            format!("Chapter {}", to.chapter),
        ))
    } else if to.volume > 0 {
        Some((numbers(Some(volume), None), format!("Volume {}", to.volume)))
    } else if parts.is_empty() {
        Some((Numbers::default(), title.to_owned()))
    } else {
        None
    };
    Marks {
        read,
        last: parts.iter().rfind(|p| reached(p)).map(|p| p.id),
        place,
    }
}

/// The last volume and chapter in a part. "Volumes 1–3" is numbered by its first and read to its last.
pub fn ends(part: &Part) -> (Option<f64>, Option<f64>) {
    let to = part
        .name
        .strip_prefix("Volumes ")
        .or_else(|| part.name.strip_prefix("Chapters "))
        .and_then(|span| span.split(':').next()?.split_once('–'))
        .and_then(|(_, to)| to.trim().parse::<f64>().ok());
    let Numbers { volume, chapter } = part.numbers;
    match chapter {
        Some(n) => (volume, Some(to.map_or(n, |to| to.max(n)))),
        None => (volume.map(|n| to.map_or(n, |to| to.max(n))), None),
    }
}

/// Whether each volume counts its chapters from one, as comics do. Lists count them through.
pub fn restarts(parts: &[Part]) -> bool {
    let mut seen: HashMap<u64, Option<u64>> = HashMap::new();
    parts.iter().any(|p| {
        let Some(chapter) = p.numbers.chapter else {
            return false;
        };
        let volume = p.numbers.volume.map(f64::to_bits);
        *seen.entry(chapter.to_bits()).or_insert(volume) != volume
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: i64, name: &str, volume: Option<f64>, chapter: Option<f64>) -> Part {
        Part {
            id,
            numbers: Numbers { volume, chapter },
            name: name.into(),
            file: None,
            place: None,
            finished: false,
        }
    }

    fn at(chapter: i64, volume: i64) -> Reached {
        Reached {
            chapter,
            volume,
            all: false,
            reading: true,
        }
    }

    fn marked(parts: &[Part], to: Reached) -> (Vec<i64>, Option<i64>, Option<String>) {
        let m = marks("Night Ferry", parts, to, &HashSet::new());
        (m.read, m.last, m.place.map(|(_, name)| name))
    }

    #[test]
    fn what_is_here_is_read_as_far_as_there() {
        let mut parts = [
            part(1, "Chapter 1", None, Some(1.0)),
            part(2, "Chapter 2", None, Some(2.0)),
            part(3, "Chapter 2.5", None, Some(2.5)),
            part(4, "Chapter 3", None, Some(3.0)),
            part(5, "Chapter 4", None, Some(4.0)),
        ];
        assert_eq!(marked(&parts, at(3, 0)), (vec![1, 2, 3, 4], Some(4), None));
        parts[0].finished = true;
        assert_eq!(marked(&parts, at(3, 0)), (vec![2, 3, 4], Some(4), None));
        // Further than anything here: a part is made for where they are.
        let (read, last, place) = marked(&parts, at(9, 0));
        assert_eq!((read.len(), last), (4, Some(5)));
        assert_eq!(place.as_deref(), Some("Chapter 9"));
        // Marked once, and marked unread by hand since.
        let left = marks("Night Ferry", &parts, at(3, 0), &HashSet::from([2]));
        assert_eq!(left.read, [3, 4]);
    }

    #[test]
    fn volumes_are_counted_by_their_last() {
        let parts = [
            part(1, "Volumes 1–3", Some(1.0), None),
            part(2, "Volumes 4–6: The Sea", Some(4.0), None),
        ];
        assert_eq!(marked(&parts, at(0, 3)), (vec![1], Some(1), None));
        assert_eq!(marked(&parts, at(0, 5)), (vec![1], Some(1), None));
        assert_eq!(marked(&parts, at(0, 6)), (vec![1, 2], Some(2), None));
        let (_, _, place) = marked(&parts, at(0, 7));
        assert_eq!(place.as_deref(), Some("Volume 7"));
    }

    #[test]
    fn chapters_that_begin_again_with_each_volume_are_counted_by_volume() {
        let parts = [
            part(1, "Volume 1, chapter 1", Some(1.0), Some(1.0)),
            part(2, "Volume 1, chapter 2", Some(1.0), Some(2.0)),
            part(3, "Volume 2, chapter 1", Some(2.0), Some(1.0)),
        ];
        assert!(restarts(&parts) && !restarts(&parts[..2]));
        assert_eq!(marked(&parts, at(1, 0)).0, Vec::<i64>::new());
        assert_eq!(marked(&parts, at(0, 1)).0, [1, 2]);
    }

    #[test]
    fn a_look_at_a_thing_is_not_reading_it() {
        assert_eq!(marked(&[], at(2, 0)).2, None);
        assert_eq!(marked(&[], at(3, 0)).2.as_deref(), Some("Chapter 3"));
        assert_eq!(marked(&[], at(0, 1)).2.as_deref(), Some("Volume 1"));
        let aside = Reached {
            reading: false,
            ..at(40, 4)
        };
        assert_eq!(marked(&[], aside).2, None);
        // All of it, and no number said: the work itself, once.
        let whole = Reached {
            all: true,
            ..at(0, 0)
        };
        assert_eq!(marked(&[], whole).2.as_deref(), Some("Night Ferry"));
        let one = [part(1, "Night Ferry", None, None)];
        assert_eq!(marked(&one, whole), (vec![1], Some(1), None));
    }
}
