//! Chapters for a file that has none: marks every ten minutes or so, each on the start of a scene.
//!
//! Only the half minute either side of where a mark would fall is read, so a long film costs some twelve minutes of
//! decoding and not two hours. A scene starts where the picture cuts and the sound falls away, best of all after black.

use crate::look::{Look, PER_SECOND};
use crate::sound;

/// About how far apart the marks are, in seconds.
const APART: f64 = 600.0;
/// How far either side of a mark is read for a scene's start.
pub const EITHER_SIDE: f64 = 30.0;
/// A film shorter than this needs none.
const SHORTEST: f64 = 1200.0;
/// How unlike two pictures running are at a cut, of 64.
const CUT: i32 = 18;
/// Two pictures no further apart than this are one shot, a few seconds later.
const SAME_SHOT: i32 = 10;
/// How long a shot may be away before it comes back, in seconds: two people talking are shown in turn.
const BACK: usize = 12;
/// What a mark in the middle of a scene loses: as much as a wait of 18 decibels gains.
const MID_SCENE: f32 = 18.0;

/// Where to look for the marks, in a film `duration` seconds long: the middle of each part to read.
pub fn targets(duration: f64) -> Vec<f64> {
    if duration < SHORTEST {
        return Vec::new();
    }
    let parts = (duration / APART).round().max(2.0);
    (1..parts as usize)
        .map(|i| duration * i as f64 / parts)
        .collect()
}

/// Of the part read around a target, the best place for a mark, in seconds from the part's start. `None` if it holds no
/// cut at all.
pub fn best(looks: &[Look], samples: &[i16]) -> Option<f64> {
    let per = sound::RATE / PER_SECOND;
    let loud: Vec<f32> = samples.chunks(per).map(decibels).collect();
    let mut sorted = loud.clone();
    sorted.sort_by(f32::total_cmp);
    let usual = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let middle = looks.len() as f32 / 2.0;
    let score = |i: usize| -> Option<f32> {
        let (was, is) = (&looks[i - 1], &looks[i]);
        // The first picture after black, or after a cut.
        let from_black = was.black() && !is.black();
        let cut = is.apart(was).is_some_and(|far| far >= CUT);
        if !from_black && !cut {
            return None;
        }
        let quiet = loud
            .iter()
            .skip(i.saturating_sub(2))
            .take(3)
            .map(|l| usual - l)
            .fold(0.0f32, f32::max);
        let away = (i as f32 - middle).abs() / PER_SECOND as f32;
        let scene = if from_black {
            20.0
        } else if comes_back(looks, i) {
            -MID_SCENE
        } else {
            0.0
        };
        Some(quiet.min(30.0) + scene - away / 3.0)
    };
    (1..looks.len())
        .filter_map(|i| Some((i, score(i)?)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i as f64 / PER_SECOND as f64)
}

/// Whether a shot from before the cut at `i` is seen again soon after it: then it is still the same scene.
fn comes_back(looks: &[Look], i: usize) -> bool {
    let near = BACK * PER_SECOND;
    let (before, after) = looks.split_at(i);
    let before = &before[before.len().saturating_sub(near)..];
    let same = |a: &Look, b: &Look| a.apart(b).is_some_and(|far| far <= SAME_SHOT);
    let mut after = after.iter().take(near);
    after.any(|a| before.iter().any(|b| same(a, b)))
}

fn decibels(samples: &[i16]) -> f32 {
    let power: f32 = samples
        .iter()
        .map(|&s| (f32::from(s) / 32768.0).powi(2))
        .sum();
    10.0 * (power / samples.len().max(1) as f32 + 1e-9).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_about_ten_minutes_apart() {
        assert!(targets(900.0).is_empty());
        assert_eq!(targets(1320.0), vec![660.0]);
        let film = targets(7200.0);
        assert_eq!(film.len(), 11);
        assert!((film[0] - 600.0).abs() < 1.0 && (film[10] - 6600.0).abs() < 1.0);
    }

    /// A minute of film cutting every `every` seconds, the bits of each shot unlike the last's.
    fn shots(every: usize) -> Vec<Look> {
        (0..60 * PER_SECOND)
            .map(|i| Look {
                bits: if (i / PER_SECOND / every).is_multiple_of(2) {
                    0
                } else {
                    u64::MAX
                },
                told: u64::MAX,
                plain: 10,
            })
            .collect()
    }

    fn loud(at: impl Fn(f32) -> bool) -> Vec<i16> {
        (0..60 * sound::RATE)
            .map(|i| {
                let quiet = at(i as f32 / sound::RATE as f32);
                if quiet {
                    3
                } else if i % 80 < 40 {
                    6000
                } else {
                    -6000
                }
            })
            .collect()
    }

    #[test]
    fn a_mark_goes_to_the_cut_where_the_sound_falls_away() {
        // Cuts every five seconds; the sound drops out at 40.
        let found = best(&shots(5), &loud(|t| (39.6..40.4).contains(&t)));
        assert_eq!(found, Some(40.0));
        // With no quiet place, the cut nearest the middle.
        assert_eq!(best(&shots(5), &loud(|_| false)), Some(30.0));
    }

    #[test]
    fn a_scene_after_black_is_best() {
        let mut looks = shots(5);
        for l in &mut looks[80..88] {
            *l = Look {
                bits: 0,
                told: 0,
                plain: 100,
            };
        }
        assert_eq!(best(&looks, &loud(|_| false)), Some(22.0));
    }

    #[test]
    fn two_people_talking_are_one_scene() {
        // One and then the other, five seconds each; from 40 on, two others somewhere else.
        let mut looks = shots(5);
        for l in &mut looks[40 * PER_SECOND..] {
            l.bits ^= 0xFFFF_FFFF;
        }
        assert_eq!(best(&looks, &loud(|_| false)), Some(40.0));
    }

    #[test]
    fn one_unbroken_shot_has_no_mark() {
        assert_eq!(best(&shots(100), &loud(|_| false)), None);
    }
}
