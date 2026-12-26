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
/// What follows the last of the cards is no longer than this, in seconds: lists too dense to be plain, a last scene. A
/// night in an old film is as plain as a card, and there is more of the story after it.
const CARDS_AFTER: f32 = 120.0;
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
    let to_its_end = |m: &Match| m.at.to >= own - NEAR_END;
    let reaches = |m: &Match| to_its_end(m) || m.at.to + m.later >= other - NEAR_END;
    let mut out: Vec<Match> = Vec::new();
    // The matches come in order, so what leads into a kept one is met after it, going backwards.
    for m in all.into_iter().rev().filter(|m| m.at.len() <= SAME_EPISODE) {
        let leads = |k: &Match| m.at.to >= k.at.from - GAP && m.at.from < k.at.from;
        // A little sound under other pictures, before the end, is the last scene's.
        let credits = m.looks_too || m.heard >= SURE || to_its_end(&m);
        if credits && beside(&m) && (reaches(&m) || out.iter().any(leads)) {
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
        // Where it can be heard, from there: a host who closes every episode in the same chair looks the same, and says
        // something else.
        let sounds = p.iter().filter(|m| m.heard > 0.0).map(|m| m.sound_from);
        let from = sounds
            .reduce(f32::min)
            .or_else(|| p.iter().map(|m| m.at.from).reduce(f32::min))?;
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
    let last = (CARDS_LAST * per) as usize;
    // The first names stand alone on their colour, and the long lists after them do not: a run is cards from where
    // twenty seconds of it are. A dark scene that runs into them is the story's.
    let cards = |at: &usize| {
        let mut of: Vec<u8> = looks[*at..at + last].iter().map(|l| l.plain).collect();
        of.sort_unstable();
        // An empty screen is no card: somewhere in it there are letters.
        let letters = looks[*at..at + last].iter().filter(|l| !l.blank());
        looks[*at].plain >= CARDS && of[last / 2] >= CARDS && letters.count() * 5 >= last
    };
    let near = |to: usize| (looks.len() - to) as f32 / per <= CARDS_AFTER;
    let (from, to) = runs
        .into_iter()
        .rev()
        .filter(|&(_, to)| near(to))
        .find_map(|(from, to)| Some(((from..(to + 1).saturating_sub(last)).find(cards)?, to)))?;
    Some(Stretch {
        from: from as f32 / per,
        to: to as f32 / per,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Look;

    const LETTERS: Look = Look {
        bits: 0xF0F0,
        told: 0xFF_FFFF,
        plain: 93,
    };
    const SCENE_LOOK: Look = Look {
        bits: 0b111,
        told: u64::MAX,
        plain: 10,
    };
    /// Two people in the dark: plain, but not as plain as a card.
    const DARK: Look = Look {
        bits: 0b111,
        told: 0xFFFF,
        plain: 76,
    };
    const BLACK: Look = Look {
        bits: 0,
        told: 0,
        plain: 100,
    };

    /// The end of a film, as its pictures: what is shown, for how many seconds.
    fn film(parts: &[(Look, f32)]) -> Prints {
        let shown =
            |&(look, secs): &(Look, f32)| vec![look; (secs * look::PER_SECOND as f32) as usize];
        Prints {
            sound: Vec::new(),
            looks: parts.iter().flat_map(shown).collect(),
        }
    }

    fn alone(parts: &[(Look, f32)]) -> Option<Credits> {
        credits(&[film(parts)])[0]
    }

    fn shared(from: f32, to: f32, later: f32) -> Match {
        Match {
            at: Stretch { from, to },
            later,
            heard: to - from,
            seen: 0.0,
            sound_to: to,
            look_to: 0.0,
            sound_from: from,
            look_from: 0.0,
            rate: 20.0,
            looks_too: false,
        }
    }

    #[test]
    fn letters_on_one_colour_are_a_films_credits() {
        let found = alone(&[(SCENE_LOOK, 100.0), (LETTERS, 60.0)]).expect("credits");
        assert_eq!((found.at.from, found.at.to), (100.0, 160.0));
        assert!(!found.more_after);
        // A caption is not, nor is a scene in the dark, nor a black screen, however long.
        for (look, secs) in [(LETTERS, 12.0), (DARK, 60.0), (BLACK, 60.0)] {
            let found = alone(&[(SCENE_LOOK, 100.0), (look, secs)]);
            assert_eq!(found, None, "{look:?}");
        }
    }

    #[test]
    fn long_lists_after_the_first_names_do_not_hide_them() {
        // Names filling the screen, less plain than a card, and then more of them than are plain at all.
        let dense = Look {
            plain: 84,
            ..LETTERS
        };
        let full = Look {
            plain: 40,
            ..LETTERS
        };
        let film = [
            (SCENE_LOOK, 60.0),
            (LETTERS, 25.0),
            (dense, 60.0),
            (full, 30.0),
        ];
        assert_eq!(alone(&film).expect("credits").at.from, 60.0);
        assert_eq!(alone(&[(SCENE_LOOK, 60.0), (dense, 90.0)]), None);
    }

    #[test]
    fn a_dark_scene_that_runs_into_the_names_is_the_storys() {
        let found = alone(&[(SCENE_LOOK, 60.0), (DARK, 30.0), (LETTERS, 60.0)]).expect("credits");
        // Half of the first twenty seconds may be the scene's last, but never its first picture.
        assert_eq!(found.at.from, 90.0);
        // Nor is a caption, and then the dark, the names.
        let caption = [(SCENE_LOOK, 60.0), (LETTERS, 4.0), (DARK, 60.0)];
        assert_eq!(alone(&caption), None);
    }

    #[test]
    fn a_night_well_before_the_end_is_not_the_credits() {
        let night = |after: f32| alone(&[(SCENE_LOOK, 60.0), (LETTERS, 40.0), (SCENE_LOOK, after)]);
        assert!(night(100.0).is_some());
        assert_eq!(night(190.0), None);
    }

    #[test]
    fn a_small_picture_among_the_names_does_not_end_them_and_a_scene_does() {
        let names = |between: f32| {
            alone(&[
                (SCENE_LOOK, 60.0),
                (LETTERS, 30.0),
                (SCENE_LOOK, between),
                (LETTERS, 40.0),
            ])
            .expect("credits")
        };
        assert_eq!(names(3.0).at.from, 60.0);
        // The names over the titles of a film within the film, and then its own.
        assert_eq!(names(20.0).at.from, 110.0);
    }

    #[test]
    fn a_scene_after_them_is_worth_staying_for_and_a_logo_is_not() {
        let then = |look: Look, secs: f32| {
            let film = [(SCENE_LOOK, 60.0), (LETTERS, 60.0), (look, secs)];
            alone(&film).expect("credits").more_after
        };
        assert!(then(SCENE_LOOK, 40.0));
        assert!(!then(SCENE_LOOK, 9.0));
        assert!(!then(BLACK, 40.0));
    }

    #[test]
    fn what_two_episodes_share_is_their_credits_only_at_an_end() {
        // Both parts are 480 seconds long. A street shown again in the middle; credits that stop short of the end, as
        // a trailer for the next episode follows.
        let kept = |m: Match| !endings(vec![m], 480.0, 480.0).is_empty();
        assert!(!kept(shared(100.0, 140.0, 0.0)));
        assert!(kept(shared(430.0, 470.0, 0.0)));
        // At the end of the other one, and over a minute sooner in this one.
        assert!(kept(shared(360.0, 400.0, 70.0)));
        // Two minutes sooner is no end of this one: the same tune, played in a scene.
        assert!(!kept(shared(310.0, 350.0, 120.0)));
    }

    #[test]
    fn what_leads_into_the_end_belongs_to_it() {
        let from = |first: Match| {
            let first = Match {
                looks_too: true,
                ..first
            };
            let kept = endings(vec![first, shared(430.0, 478.0, 0.0)], 480.0, 480.0);
            kept.iter().map(|m| m.at.from).fold(f32::MAX, f32::min)
        };
        assert_eq!(from(shared(400.0, 425.0, 0.0)), 400.0);
        assert_eq!(from(shared(380.0, 405.0, 0.0)), 430.0);
    }

    #[test]
    fn a_host_in_the_same_chair_every_week_is_not_the_credits() {
        // He looks the same from 390 on, whatever he says; the closing music starts at 441.
        let chair = Match {
            seen: 80.0,
            heard: 0.0,
            looks_too: true,
            ..shared(390.0, 470.0, 0.0)
        };
        let end = |p: Vec<Match>| shared_end(&[p.clone(), p], 480.0).map(|s| s.from);
        assert_eq!(end(vec![shared(441.0, 477.0, 0.0), chair]), Some(441.0));
        // With no sound in common at all, the pictures are all there is to go by.
        assert_eq!(end(vec![chair]), Some(390.0));
    }

    #[test]
    fn a_little_sound_under_the_last_scene_is_not_the_credits() {
        // Six seconds of applause in this episode, and again over the other one's last card.
        let end = shared(434.0, 479.0, 0.0);
        let clap = Match {
            later: 40.0,
            ..shared(426.0, 432.0, 0.0)
        };
        assert_eq!(endings(vec![clap, end], 480.0, 480.0), vec![end]);
        // The same applause at this episode's own end is its end.
        assert_eq!(
            endings(vec![shared(470.0, 479.0, 0.0)], 480.0, 480.0).len(),
            1
        );
    }

    #[test]
    fn one_other_episode_is_enough_when_it_ends_alike_for_long() {
        // Of three others, one has the same ending: a season whose credits changed.
        let end = |from: f32| shared_end(&[vec![shared(from, 478.0, 0.0)], vec![], vec![]], 480.0);
        assert_eq!(end(440.0).map(|s| s.from), Some(440.0));
        assert_eq!(end(465.0), None);
        // A company's card, at the end of them all, is not credits.
        let card = vec![shared(473.0, 478.0, 0.0)];
        assert_eq!(shared_end(&[card.clone(), card.clone(), card], 480.0), None);
    }
}
