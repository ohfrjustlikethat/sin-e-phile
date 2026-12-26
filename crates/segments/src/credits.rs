//! Where an episode's or a film's credits start, and whether anything follows them.
//!
//! Two kinds of evidence. A season's episodes end alike, so what they share is their credits if it runs to the end of one
//! of them: stock footage comes back in the middle, credits do not. And credits are letters on one flat colour, minute
//! after minute, which no scene is; that needs no other episode, so it works for a film.
//!
//! Every time here is counted from the start of the part that was read (the last [`TAIL`] seconds).

use crate::season::{matches, Match, SAME_EPISODE};
use crate::{look, sound, Prints, Stretch};

/// How much of the end is read, in seconds: a feature's credits run for up to eight minutes or so.
pub const TAIL: u32 = 480;

/// Shorter than this is a company's card.
const SHORTEST: f32 = 8.0;
/// What the season shares reaches this near the end of one of the two episodes, in seconds.
const NEAR_END: f32 = 20.0;
/// How much further from the end the one's may be than the other's: what follows the credits is no longer than this.
const AFTER: f32 = 90.0;
/// What may part two pieces of one episode's credits: a sponsor's card, a dedication.
const GAP: f32 = 8.0;
/// One other episode is enough if it ends this long alike.
const SURE: f32 = 20.0;

/// A picture this plain, in hundredths, may be a card.
const PLAIN: u8 = 70;
/// Cards are plainer than that: a dark scene reaches 76 at its median, and letters on black 92.
const CARDS: u8 = 88;
/// A logo or a small picture among the cards lasts no longer than this, in seconds.
const BREAK: f32 = 4.0;
/// Fewer seconds of cards than this may be a caption or a fade.
const CARDS_LAST: f32 = 20.0;
/// What follows the credits is a scene, and not a company's logo, from this many seconds.
const SCENE: f32 = 15.0;

/// An episode's credits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Credits {
    pub at: Stretch,
    /// Something is shown after them: a last scene, or what happens next time.
    pub more_after: bool,
}

/// Each episode's credits, from the ends of a season's episodes, or of one film.
pub fn credits(season: &[Prints]) -> Vec<Option<Credits>> {
    (0..season.len())
        .map(|i| {
            let own = &season[i];
            let others = (0..season.len()).filter(|&j| j != i);
            let pairs: Vec<Vec<Match>> = others
                .map(|j| endings(matches(own, &season[j]), length(own), length(&season[j])))
                .collect();
            credits_of(&pairs, own)
        })
        .collect()
}

/// How long the part that was read is.
pub fn length(p: &Prints) -> f32 {
    let sound = p.sound.len() as f32 / sound::PER_SECOND as f32;
    sound.max(p.looks.len() as f32 / look::PER_SECOND as f32)
}

/// Of what two episodes share, what belongs to their ends: the stretches that reach the end of one of them, and what
/// leads into those.
fn endings(all: Vec<Match>, own: f32, other: f32) -> Vec<Match> {
    let beside = |m: &Match| (m.later + own - other).abs() <= AFTER;
    let reaches = |m: &Match| m.at.to >= own - NEAR_END || m.at.to + m.later >= other - NEAR_END;
    let mut out: Vec<Match> = Vec::new();
    // The matches come in order, so what leads into a kept one is met after it, going backwards.
    for m in all.into_iter().rev().filter(|m| m.at.len() <= SAME_EPISODE) {
        let leads = |k: &Match| m.at.to >= k.at.from - GAP && m.at.from < k.at.from;
        if beside(&m) && (reaches(&m) || out.iter().any(leads)) {
            out.push(m);
        }
    }
    out
}

/// One episode's credits, from what its end shares with each of the others' ends, and its own pictures.
fn credits_of(pairs: &[Vec<Match>], own: &Prints) -> Option<Credits> {
    let length = length(own);
    let shared = shared_end(pairs, length);
    let cards = cards(&own.looks);
    let at = match (shared, cards) {
        // Either may see a part the other does not: a drawing under the first names, a last card over a picture.
        (Some(s), Some(c)) if c.from - s.to <= GAP && s.from - c.to <= GAP => Stretch {
            from: s.from.min(c.from),
            to: s.to.max(c.to),
        },
        // Apart, the later: the card that offers the next episode must not come up over the story.
        (Some(s), Some(c)) => {
            if s.from > c.from {
                s
            } else {
                c
            }
        }
        (s, c) => s.or(c)?,
    };
    let after = own
        .looks
        .iter()
        .skip((at.to * look::PER_SECOND as f32) as usize);
    let scene = after.filter(|l| l.plain < PLAIN).count() as f32 / look::PER_SECOND as f32;
    Some(Credits {
        at,
        more_after: scene >= SCENE && length - at.to >= SCENE,
    })
}

/// The end the others share: from where half of them have joined in. One is enough if the two end alike for long.
fn shared_end(pairs: &[Vec<Match>], length: f32) -> Option<Stretch> {
    let span = |p: &Vec<Match>| -> Option<Stretch> {
        let from = p.iter().map(|m| m.at.from).reduce(f32::min)?;
        let to = p.iter().map(|m| m.at.to).reduce(f32::max)?;
        Some(Stretch { from, to })
    };
    let mut spans: Vec<Stretch> = pairs.iter().filter_map(span).collect();
    spans.sort_by(|a, b| a.from.total_cmp(&b.from));
    let need = pairs.len().div_ceil(2).max(1);
    let to = spans.iter().map(|s| s.to).reduce(f32::max)?.min(length);
    let from = match spans.get(need - 1) {
        Some(s) => s.from,
        None => {
            let last = spans.last()?;
            (last.len() >= SURE).then_some(last.from)?
        }
    };
    let at = Stretch { from, to };
    (at.len() >= SHORTEST).then_some(at)
}

/// The last long run of cards: letters on one flat colour.
fn cards(looks: &[look::Look]) -> Option<Stretch> {
    let per = look::PER_SECOND as f32;
    let gap = (BREAK * per) as usize;
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, _) in looks.iter().enumerate().filter(|(_, l)| l.plain >= PLAIN) {
        match runs.last_mut() {
            Some((_, to)) if i <= *to + gap => *to = i + 1,
            _ => runs.push((i, i + 1)),
        }
    }
    let plain = |&(from, to): &(usize, usize)| {
        let mut of: Vec<u8> = looks[from..to].iter().map(|l| l.plain).collect();
        of.sort_unstable();
        // An empty screen is no card: somewhere in the run there are letters.
        let letters = looks[from..to].iter().filter(|l| !l.blank()).count();
        of[of.len() / 2] >= CARDS && letters * 5 >= to - from
    };
    let (from, to) = runs
        .into_iter()
        .filter(|(from, to)| (to - from) as f32 / per >= CARDS_LAST)
        .rfind(plain)?;
    Some(Stretch {
        from: from as f32 / per,
        to: to as f32 / per,
    })
}
