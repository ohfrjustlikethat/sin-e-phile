//! What a title's cast look like: each member's photos as numbers, made once per title and kept (SPEC.md Phase 23:
//! "cached per title, computed lazily on first play").
//!
//! One small JSON file per title in the app's cache. A photo's numbers are kept, never the photo: the pause screen
//! shows the face from the film's own frame. The file names the model it was made with, since another model's numbers
//! mean nothing to this one, and each person's photos are asked for again after [`GOOD_FOR`], because a person without
//! a photo today may have one next month.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::detect::Found;
use crate::matching::Known;
use crate::{decode, Faces, FILES};

/// How long an answer about a person's photos stands.
pub const GOOD_FOR: Duration = Duration::from_secs(60 * 60 * 24 * 60);

/// The most titles kept: the least recently made go first. About 40 KB each.
pub const MOST_TITLES: usize = 400;

/// A second face at least this share of the first one's size makes a photo two people's.
const SECOND_FACE: f32 = 0.5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Person {
    id: i64,
    /// When their photos were asked for, in seconds since 1970.
    asked: u64,
    /// Whether the profile's own TMDB key was among those asked.
    #[serde(default)]
    keyed: bool,
    photos: Vec<Vec<f32>>,
}

/// One title's cast, as numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gallery {
    model: String,
    people: Vec<Person>,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            model: FILES[1].0.to_string(),
            people: Vec::new(),
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A cast photo's numbers: the largest face in it. `None` if it is not a picture, has no face, or has a second face
/// nearly as large, which leaves it unsure whose photo it is.
pub fn portrait(faces: &mut Faces, bytes: &[u8]) -> Option<Vec<f32>> {
    let picture = decode(bytes).ok()?;
    let found = faces.find(&picture, None).ok()?;
    let mine = whose(&found)?;
    faces.embed(&picture, mine, None).ok()
}

/// The face a portrait is of, largest first as [`Faces::find`] gives them.
fn whose(found: &[Found]) -> Option<&Found> {
    match found {
        [] => None,
        [one] => Some(one),
        [one, next, ..] => (next.area() < one.area() * SECOND_FACE).then_some(one),
    }
}

/// Where a title's file is.
pub fn path_of(cache: &Path, title: i64) -> PathBuf {
    cache.join(format!("{title}.json"))
}

impl Gallery {
    /// A title's, as kept; empty if there is none, it cannot be read, or another model made it.
    pub fn open(cache: &Path, title: i64) -> Self {
        std::fs::read(path_of(cache, title))
            .ok()
            .and_then(|b| serde_json::from_slice::<Gallery>(&b).ok())
            .filter(|g| g.model == FILES[1].0)
            .unwrap_or_default()
    }

    /// Keep it, written whole and then moved into place, and let the oldest titles go past [`MOST_TITLES`].
    pub fn save(&self, cache: &Path, title: i64) -> std::io::Result<()> {
        std::fs::create_dir_all(cache)?;
        let to = path_of(cache, title);
        let part = to.with_extension("part");
        std::fs::write(&part, serde_json::to_vec(self)?)?;
        std::fs::rename(&part, &to)?;
        trim(cache, MOST_TITLES)
    }

    /// Which of `cast` have not been asked about, or not for [`GOOD_FOR`], or, `keyed`, not with a TMDB key.
    pub fn missing(&self, cast: &[i64], keyed: bool) -> Vec<i64> {
        let fresh_since = now().saturating_sub(GOOD_FOR.as_secs());
        cast.iter()
            .copied()
            .filter(|id| {
                !self
                    .people
                    .iter()
                    .any(|p| p.id == *id && p.asked >= fresh_since && (p.keyed || !keyed))
            })
            .collect()
    }

    /// A person's photos' numbers, none if they have no photo: recorded either way, so they are not asked for again
    /// at every play.
    pub fn record(&mut self, id: i64, photos: Vec<Vec<f32>>, keyed: bool) {
        self.people.retain(|p| p.id != id);
        self.people.push(Person {
            id,
            asked: now(),
            keyed,
            photos,
        });
    }

    /// The cast members with a photo to compare a face to.
    pub fn known(&self) -> Vec<Known> {
        self.people
            .iter()
            .filter(|p| !p.photos.is_empty())
            .map(|p| Known {
                person: p.id,
                photos: p.photos.clone(),
            })
            .collect()
    }
}

/// Keep the `most` newest files.
fn trim(cache: &Path, most: usize) -> std::io::Result<()> {
    let mut files: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(cache)?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if files.len() <= most {
        return Ok(());
    }
    files.sort();
    for (_, path) in &files[..files.len() - most] {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cast_is_asked_about_once_photo_or_not() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut g = Gallery::open(dir.path(), 7);
        assert_eq!(g.missing(&[1, 2, 3], false), [1, 2, 3]);
        g.record(1, vec![vec![1.0; 4]], false);
        g.record(2, vec![], false);
        g.save(dir.path(), 7).expect("save");

        let again = Gallery::open(dir.path(), 7);
        assert_eq!(
            again.missing(&[1, 2, 3], false),
            [3],
            "2 has no photo, and is not asked about again today"
        );
        assert_eq!(again.known().len(), 1, "but cannot be compared to");
        assert!(Gallery::open(dir.path(), 8).known().is_empty());
    }

    #[test]
    fn an_answer_too_old_is_asked_for_again() {
        let mut g = Gallery::default();
        g.record(1, vec![], false);
        g.people[0].asked -= GOOD_FOR.as_secs() + 60;
        assert_eq!(g.missing(&[1], false), [1]);
        g.record(1, vec![vec![0.5]], false);
        assert_eq!(g.people.len(), 1, "asked again, not listed twice");
    }

    #[test]
    fn another_model_s_numbers_are_not_compared_to_this_one_s() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut g = Gallery {
            model: "some-other-model.onnx".into(),
            ..Default::default()
        };
        g.record(1, vec![vec![1.0]], false);
        g.save(dir.path(), 7).expect("save");
        assert!(Gallery::open(dir.path(), 7).known().is_empty());
        std::fs::write(path_of(dir.path(), 7), b"{ half a fi").expect("write");
        assert!(
            Gallery::open(dir.path(), 7).known().is_empty(),
            "a broken file is an empty one"
        );
    }

    #[test]
    fn a_photo_of_two_people_is_no_one_s_portrait() {
        let face = |side: f32| Found {
            x: 0.0,
            y: 0.0,
            width: side,
            height: side,
            landmarks: [(0.0, 0.0); 5],
            sure: 0.9,
        };
        assert!(whose(&[]).is_none());
        assert_eq!(whose(&[face(90.0)]).map(|f| f.width), Some(90.0));
        assert!(whose(&[face(90.0), face(80.0)]).is_none(), "side by side");
        assert_eq!(
            whose(&[face(90.0), face(30.0)]).map(|f| f.width),
            Some(90.0),
            "someone behind"
        );
    }

    #[test]
    fn the_oldest_titles_go_first() {
        let dir = tempfile::tempdir().expect("tempdir");
        for title in 0..4_u64 {
            let path = path_of(dir.path(), title as i64);
            std::fs::write(&path, b"{}").expect("write");
            let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + title);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .expect("open")
                .set_modified(at)
                .expect("time");
        }
        trim(dir.path(), 2).expect("trim");
        assert!(!path_of(dir.path(), 0).exists() && !path_of(dir.path(), 1).exists());
        assert!(path_of(dir.path(), 2).exists() && path_of(dir.path(), 3).exists());
    }
}
