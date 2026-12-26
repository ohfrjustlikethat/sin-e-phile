//! What two prints share: every stretch of one that is also somewhere in the other.
//!
//! The two are slid past each other. At each distance the moments that line up score points for agreeing and lose them
//! for differing, and the best-scoring run is a shared stretch, if it scores enough. A dropped second or a card with the
//! episode's own name costs a run points without ending it.

use crate::look::Look;
use crate::sound::Moment;

/// A stretch in both: from `a` in the first and `b` in the second, `len` moments long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shared {
    pub a: usize,
    pub b: usize,
    pub len: usize,
    /// How much of it, from its start, agrees about as well as the two do at their best. What follows still agrees, but
    /// only as music does under someone talking.
    pub good: usize,
    pub score: i32,
}

/// The share of the bits both are sure of that may differ, in hundredths, before a moment of sound counts against a
/// match. Unrelated sounds differ in half of them, and a worn copy of the same one in about a third.
const SOUND_ALLOWED: i32 = 38;
/// What sound scores is counted in quarters of a bit.
const QUARTERS: i32 = 4;
/// A moment heard in one and not in the other: as four bits against it.
const ONE_SILENT: i32 = -4 * QUARTERS;
/// A run of sound ends once it has lost this much since its best: about four seconds of something else.
const SOUND_DROP: i32 = 160 * QUARTERS;
/// Bits of 64 that may differ in a picture before it counts against a match. Unrelated pictures differ in 32.
const LOOK_ALLOWED: i32 = 16;
const LOOK_DROP: i32 = 100;
/// Pictures laid where the sound says need far less to be the same: about two and a half seconds.
const LOOK_WITH_SOUND: i32 = 100;
/// How far apart sound and picture may be in a badly made file, in pictures.
const OUT_OF_STEP: isize = 3;
/// The least a stretch of sound must score. Between different series the best of some seven hundred pairs scored 122,
/// and the worst copies of one theme that were measured, 355.
pub const SOUND_LEAST: i32 = 240;
/// About five seconds in which the picture does.
pub const LOOK_LEAST: i32 = 200;
/// One fixed camera matches itself wherever it is laid, so a run of pictures must beat itself this far aside.
const ASIDE: isize = 8;

/// The stretches of sound two prints share, best first, scoring `least` or more.
pub fn heard(a: &[Moment], b: &[Moment], least: i32) -> Vec<Shared> {
    runs(a.len(), b.len(), least, SOUND_DROP, |i, j| {
        let (x, y) = (a[i], b[j]);
        match (x.heard, y.heard) {
            (true, true) => {
                let both = x.sure & y.sure;
                let differ = ((x.bits ^ y.bits) & both).count_ones() as i32;
                both.count_ones() as i32 * SOUND_ALLOWED * QUARTERS / 100 - differ * QUARTERS
            }
            (false, false) => 0,
            _ => ONE_SILENT,
        }
    })
}

/// The stretches of picture two prints share, best first.
pub fn seen(a: &[Look], b: &[Look]) -> Vec<Shared> {
    let point = |i: usize, j: usize| alike(&a[i], &b[j]);
    let aside = |s: &Shared, by: isize| -> i32 {
        (0..s.len)
            .filter_map(|k| {
                let j = usize::try_from((s.b + k) as isize + by).ok()?;
                (j < b.len()).then(|| point(s.a + k, j).max(-LOOK_ALLOWED))
            })
            .sum()
    };
    let mut found = runs(a.len(), b.len(), LOOK_LEAST, LOOK_DROP, point);
    found.retain(|s| s.score - aside(s, ASIDE).max(aside(s, -ASIDE)) >= LOOK_LEAST);
    found
}

/// Whether the pictures of `part` of the first are anywhere the same as the second's `later` moments on, where the sound
/// is. A title card that stands still matches itself wherever it is laid, so pictures alone cannot say where it belongs;
/// here the sound has.
pub fn seen_with_sound(a: &[Look], b: &[Look], part: std::ops::Range<usize>, later: isize) -> bool {
    (later - OUT_OF_STEP..=later + OUT_OF_STEP).any(|later| {
        let mut sum = 0;
        part.clone().any(|i| {
            let other = usize::try_from(i as isize + later).ok();
            let points = a.get(i).zip(other.and_then(|j| b.get(j)));
            sum = (sum + points.map_or(0, |(x, y)| alike(x, y))).max(0);
            sum >= LOOK_WITH_SOUND
        })
    })
}

/// What two pictures score: for agreeing, or against it.
fn alike(a: &Look, b: &Look) -> i32 {
    match a.apart(b) {
        Some(far) => LOOK_ALLOWED - far,
        // Black, or a blank wall, in both says nothing; in only one, that they differ.
        None if a.blank() && b.blank() => 0,
        None => -8,
    }
}

/// Every distance's best runs, and of those that cover the same stretch of the first, the best. One stretch of the
/// second may come back twice in the first: a file that holds two episodes opens twice.
fn runs(
    a: usize,
    b: usize,
    least: i32,
    drop: i32,
    point: impl Fn(usize, usize) -> i32,
) -> Vec<Shared> {
    let mut found: Vec<Shared> = Vec::new();
    for by in 1 - b as isize..a as isize {
        let (a0, b0) = (by.max(0) as usize, (-by).max(0) as usize);
        let n = (a - a0).min(b - b0);
        let (mut sum, mut best, mut start, mut end) = (0i32, 0i32, 0usize, 0usize);
        for i in 0..=n {
            if i < n {
                sum += point(a0 + i, b0 + i);
                if sum > best {
                    (best, end) = (sum, i + 1);
                }
            }
            if i == n || sum <= 0 || sum < best - drop {
                if best >= least {
                    found.push(Shared {
                        a: a0 + start,
                        b: b0 + start,
                        len: end - start,
                        good: end - start,
                        score: best,
                    });
                }
                (sum, best, start, end) = (0, 0, i + 1, i + 1);
            }
        }
    }
    found.sort_by_key(|s| (-s.score, s.a, s.b));
    let mut kept: Vec<Shared> = Vec::new();
    for mut s in found {
        let over = |k: &Shared| {
            let common = (k.a + k.len).min(s.a + s.len).saturating_sub(k.a.max(s.a));
            common * 2 > k.len.min(s.len)
        };
        if !kept.iter().any(over) {
            s.good = good(s.len, |k| point(s.a + k, s.b + k));
            kept.push(s);
        }
    }
    kept
}

/// The length at which a run stops agreeing at least half as well, a moment, as it did until then.
fn good(len: usize, point: impl Fn(usize) -> i32) -> usize {
    let mut to = len;
    loop {
        let score: i64 = (0..to).map(|k| i64::from(point(k))).sum();
        // Twice the points less the average, so that the average stays a whole number: both sides times `to`.
        let (mut sum, mut best, mut end) = (0i64, 0i64, 0usize);
        for k in 0..to {
            sum += 2 * i64::from(point(k)) * to as i64 - score;
            if sum > best {
                (best, end) = (sum, k + 1);
            }
        }
        if end == to || end == 0 {
            return to;
        }
        to = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::tests::music;
    use crate::sound::Printer;

    fn print(parts: &[(u64, f32)]) -> Vec<Moment> {
        let sound: Vec<i16> = parts.iter().flat_map(|&(seed, s)| music(seed, s)).collect();
        Printer::default().print(&sound)
    }

    #[test]
    fn a_theme_is_found_wherever_it_is_in_each() {
        let one = print(&[(10, 12.0), (1, 30.0), (11, 60.0)]);
        let two = print(&[(20, 47.0), (1, 30.0), (21, 40.0)]);
        let shared = heard(&one, &two, SOUND_LEAST);
        assert_eq!(shared.len(), 1, "{shared:?}");
        let s = shared[0];
        assert!(s.a.abs_diff(120) <= 5 && s.b.abs_diff(470) <= 5, "{s:?}");
        assert!((s.a + s.len).abs_diff(420) <= 10, "{s:?}");
    }

    #[test]
    fn a_theme_heard_twice_in_one_is_found_twice() {
        let one = print(&[(1, 20.0), (11, 60.0), (1, 20.0), (12, 20.0)]);
        let two = print(&[(1, 20.0), (21, 60.0)]);
        let mut at: Vec<usize> = heard(&one, &two, SOUND_LEAST).iter().map(|s| s.a).collect();
        at.sort_unstable();
        assert_eq!(at.len(), 2, "{at:?}");
        assert!(at[0] <= 5 && at[1].abs_diff(800) <= 10, "{at:?}");
    }

    #[test]
    fn what_agrees_far_less_well_is_not_the_good_part() {
        // Twenty moments that agree well, then forty that agree a little: music under someone talking.
        let points = |k: usize| if k < 20 { 20 } else { 4 };
        assert_eq!(good(60, points), 20);
        // A worn copy agrees a little all through, and all of it is as good as it gets.
        assert_eq!(good(60, |_| 4), 60);
        // One bad second is not the end.
        assert_eq!(
            good(60, |k| if (30..40).contains(&k) { -10 } else { 20 }),
            60
        );
    }

    #[test]
    fn two_different_sounds_share_nothing() {
        assert!(heard(&print(&[(30, 120.0)]), &print(&[(31, 120.0)]), SOUND_LEAST).is_empty());
    }

    /// A picture whose shading changes every second of a `scene`, or never.
    fn film(scene: u64, seconds: usize, still: bool) -> Vec<Look> {
        (0..seconds * crate::look::PER_SECOND)
            .map(|i| {
                let step = if still {
                    0
                } else {
                    (i / crate::look::PER_SECOND) as u64
                };
                let mut s = scene
                    .wrapping_mul(31)
                    .wrapping_add(step)
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let spots: [u8; 72] = std::array::from_fn(|_| {
                    s ^= s << 13;
                    s ^= s >> 7;
                    s ^= s << 17;
                    (s >> 40) as u8
                });
                use crate::look::{BYTES, WIDTH};
                let picture: [u8; BYTES] =
                    std::array::from_fn(|i| spots[i / WIDTH / 4 * 9 + i % WIDTH / 4]);
                Look::of(&picture)
            })
            .collect()
    }

    #[test]
    fn the_same_film_matches_and_one_fixed_camera_does_not() {
        let titles = film(1, 20, false);
        let one = [film(2, 10, false), titles.clone(), film(3, 20, false)].concat();
        let two = [titles, film(4, 30, false)].concat();
        let found = seen(&one, &two);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].a.abs_diff(40) <= 1 && found[0].len.abs_diff(80) <= 2,
            "{found:?}"
        );
        // A news desk: the same set, all episode long, in both.
        assert!(seen(&film(5, 60, true), &film(5, 60, true)).is_empty());
    }

    #[test]
    fn a_still_card_is_the_same_where_the_sound_says_it_is() {
        // Three seconds of one card, two seconds later in the other film: too little for the pictures alone to go by.
        let card = film(1, 3, true);
        let one = [card.clone(), film(2, 20, false)].concat();
        let two = [film(3, 2, false), card, film(4, 20, false)].concat();
        assert!(seen(&one, &two).is_empty());
        assert!(seen_with_sound(&one, &two, 0..60, 8));
        // Half a second out of step is a badly made file; other pictures under the same tune are not the card.
        assert!(seen_with_sound(&one, &two, 0..60, 10));
        assert!(!seen_with_sound(&one, &two, 30..100, 8));
        assert!(!seen_with_sound(&one, &[], 0..60, 8));
        // Titles that move, three quarters of a second out of step with their sound, and a second and a half.
        let moving = film(1, 6, false);
        let two = [film(3, 2, false), moving.clone(), film(4, 20, false)].concat();
        assert!(seen_with_sound(&moving, &two, 0..24, 11));
        assert!(!seen_with_sound(&moving, &two, 0..24, 14));
    }
}
