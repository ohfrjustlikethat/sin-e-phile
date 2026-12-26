//! Whose face is it: likeness, and when a likeness is good enough to say a name.
//!
//! Two faces' numbers are compared by the angle between them ([`likeness`], 1 for the same picture, about 0 for two
//! strangers). [`identify`] says a name only when the face is like that cast member at least [`Rules::at_least`], is
//! clearly less like everyone else in the cast ([`Rules::lead`]), and is large enough to be judged; and it gives each
//! person to one face at most, because an actor is not in a picture twice.

use crate::Face;

/// When a name may be said.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    /// The least likeness to one of a person's photos.
    pub at_least: f32,
    /// How far ahead of the next cast member's likeness that must be.
    pub lead: f32,
    /// The least width of a face, in the frame's pixels: smaller ones are mostly the enlarging.
    pub smallest: f32,
}

/// Chosen from the tuning set by `eval faces --tune` (docs/eval-results.md, Phase 23).
pub const RULES: Rules = Rules {
    at_least: 0.40,
    lead: 0.08,
    smallest: 28.0,
};

/// A cast member as the frame is compared to them: each of their photos' numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    pub person: i64,
    pub photos: Vec<Vec<f32>>,
}

/// One face named.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    /// Which of the faces given.
    pub face: usize,
    pub person: i64,
    pub likeness: f32,
}

/// The numbers at length 1, so a likeness is a plain product.
pub fn unit(numbers: &[f32]) -> Vec<f32> {
    let length = numbers.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length <= f32::EPSILON {
        return numbers.to_vec();
    }
    numbers.iter().map(|v| v / length).collect()
}

/// How alike two faces are: the cosine of the angle between their numbers.
pub fn likeness(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// A face's likeness to a person: to whichever of their photos it is most like.
fn best(face: &Face, known: &Known) -> f32 {
    known
        .photos
        .iter()
        .map(|p| likeness(&face.embedding, p))
        .fold(-1.0, f32::max)
}

/// The names that may be said, the surest first.
pub fn identify(faces: &[Face], cast: &[Known], rules: &Rules) -> Vec<Match> {
    let mut said: Vec<Match> = Vec::new();
    for (i, face) in faces.iter().enumerate() {
        if face.found.width < rules.smallest {
            continue;
        }
        let mut first: Option<(i64, f32)> = None;
        let mut second = -1.0_f32;
        for known in cast.iter().filter(|k| !k.photos.is_empty()) {
            let like = best(face, known);
            match first {
                Some((_, top)) if like <= top => second = second.max(like),
                _ => {
                    if let Some((_, top)) = first {
                        second = second.max(top);
                    }
                    first = Some((known.person, like));
                }
            }
        }
        if let Some((person, like)) = first {
            if like >= rules.at_least && like - second >= rules.lead {
                said.push(Match {
                    face: i,
                    person,
                    likeness: like,
                });
            }
        }
    }
    said.sort_by(|a, b| b.likeness.total_cmp(&a.likeness));
    // An actor is not in a picture twice: the likelier face keeps the name, the other says nothing.
    let mut named = std::collections::HashSet::new();
    said.retain(|m| named.insert(m.person));
    said
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Found;

    fn face(numbers: &[f32], width: f32) -> Face {
        Face {
            found: Found {
                x: 0.0,
                y: 0.0,
                width,
                height: width,
                landmarks: [(0.0, 0.0); 5],
                sure: 0.9,
            },
            embedding: unit(numbers),
        }
    }

    fn known(person: i64, photos: &[&[f32]]) -> Known {
        Known {
            person,
            photos: photos.iter().map(|p| unit(p)).collect(),
        }
    }

    const R: Rules = Rules {
        at_least: 0.5,
        lead: 0.1,
        smallest: 28.0,
    };

    #[test]
    fn a_clear_likeness_is_named_and_a_stranger_is_not() {
        let cast = [known(1, &[&[1.0, 0.0, 0.0]]), known(2, &[&[0.0, 1.0, 0.0]])];
        let faces = [face(&[0.9, 0.1, 0.1], 100.0), face(&[0.0, 0.1, 1.0], 100.0)];
        let said = identify(&faces, &cast, &R);
        assert_eq!(said.len(), 1);
        assert_eq!((said[0].face, said[0].person), (0, 1));
    }

    #[test]
    fn two_cast_members_equally_alike_give_no_name() {
        // Siblings, or a poor photo: guessing would be wrong half the time.
        let cast = [known(1, &[&[1.0, 0.1]]), known(2, &[&[1.0, -0.1]])];
        assert!(identify(&[face(&[1.0, 0.0], 100.0)], &cast, &R).is_empty());
        // The order of the cast makes no difference to that.
        let cast = [
            known(2, &[&[1.0, 0.3]]),
            known(1, &[&[1.0, 0.0]]),
            known(3, &[&[1.0, 0.1]]),
        ];
        assert!(identify(&[face(&[1.0, 0.0], 100.0)], &cast, &R).is_empty());
    }

    #[test]
    fn any_one_of_a_person_s_photos_is_enough() {
        // Young in one, old in the other: the film matches the first.
        let cast = [known(1, &[&[0.0, 1.0], &[1.0, 0.0]])];
        assert_eq!(identify(&[face(&[1.0, 0.1], 100.0)], &cast, &R).len(), 1);
    }

    #[test]
    fn one_person_is_named_once_on_the_likelier_face() {
        let cast = [known(1, &[&[1.0, 0.0]])];
        let faces = [face(&[0.8, 0.5], 200.0), face(&[1.0, 0.1], 100.0)];
        let said = identify(&faces, &cast, &R);
        assert_eq!(said.len(), 1);
        assert_eq!(said[0].face, 1);
    }

    #[test]
    fn a_face_too_small_to_judge_is_not_judged() {
        let cast = [known(1, &[&[1.0, 0.0]])];
        assert!(identify(&[face(&[1.0, 0.0], 20.0)], &cast, &R).is_empty());
    }

    #[test]
    fn a_cast_member_without_a_photo_is_never_named_and_an_empty_cast_names_no_one() {
        assert!(identify(&[face(&[1.0, 0.0], 100.0)], &[known(1, &[])], &R).is_empty());
        assert!(identify(&[face(&[1.0, 0.0], 100.0)], &[], &R).is_empty());
    }
}
