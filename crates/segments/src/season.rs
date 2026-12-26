//! A season's episodes compared with each other: the stretch near the start that comes back in the others is its opening
//! titles.

use crate::compare::{heard, seen, SOUND_LEAST};
use crate::look;
use crate::sound;
use crate::{Prints, Stretch};

/// How much of an episode's start is read for its opening, in seconds.
pub const HEAD: u32 = 600;

/// An opening shorter than this is a card, which is over before anyone reaches for the button.
const SHORTEST: f32 = 8.0;
/// Longer than this is no opening: a whole act used twice.
const LONGEST: f32 = 180.0;
/// Two files that agree for this long are the same episode twice, and say nothing about its opening.
pub(crate) const SAME_EPISODE: f32 = 240.0;
/// What may part two stretches of one opening: a card with this episode's own name.
const GAP: f32 = 8.0;
/// A story does not start this soon after the file does: an opening that begins within it begins the file.
const LEAD_IN: f32 = 6.0;
/// Votes are counted this finely, in seconds.
const STEP: f32 = 0.25;

/// One alignment of two episodes: the stretch of the first, how much later it is in the second, and what agreed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    pub at: Stretch,
    pub later: f32,
    /// Seconds of it in which the sound agrees, and in which the picture does.
    pub heard: f32,
    pub seen: f32,
    /// Where the sound stops agreeing, and where the picture does. 0 where that one never agreed.
    pub sound_to: f32,
    pub look_to: f32,
}

/// What two episodes share, sound and picture together. Stretches at the same distance are one, if what parts them is
/// short.
pub fn matches(a: &Prints, b: &Prints) -> Vec<Match> {
    let sounds = heard(&a.sound, &b.sound, SOUND_LEAST)
        .into_iter()
        .map(|s| (s, true));
    let looks = seen(&a.looks, &b.looks).into_iter().map(|s| (s, false));
    let mut all: Vec<Match> = sounds
        .chain(looks)
        .map(|(s, sound)| {
            let per = if sound {
                sound::PER_SECOND
            } else {
                look::PER_SECOND
            } as f32;
            let at = Stretch {
                from: s.a as f32 / per,
                to: (s.a + s.len) as f32 / per,
            };
            let only = |mine: bool, x: f32| if mine { x } else { 0.0 };
            Match {
                at,
                later: (s.b as f32 - s.a as f32) / per,
                heard: only(sound, at.len()),
                seen: only(!sound, at.len()),
                sound_to: only(sound, at.to),
                look_to: only(!sound, at.to),
            }
        })
        .collect();
    all.sort_by(|x, y| x.at.from.total_cmp(&y.at.from));
    let mut out: Vec<Match> = Vec::new();
    for m in all {
        // Sound and picture can be a second apart in a badly made file.
        let joins = |o: &&mut Match| (o.later - m.later).abs() <= 1.0 && m.at.from - o.at.to <= GAP;
        match out.iter_mut().find(joins) {
            Some(o) => {
                o.at.to = o.at.to.max(m.at.to);
                o.heard += m.heard;
                o.seen += m.seen;
                o.sound_to = o.sound_to.max(m.sound_to);
                o.look_to = o.look_to.max(m.look_to);
            }
            None => out.push(m),
        }
    }
    out
}

/// Each episode's openings, in order: none, if nothing near its start comes back in the others. Usually one; a file that
/// holds two episodes, or a compilation, opens more than once.
pub fn openings(season: &[Prints]) -> Vec<Vec<Stretch>> {
    (0..season.len())
        .map(|i| {
            let others = (0..season.len()).filter(|&j| j != i);
            let pairs: Vec<Vec<Match>> = others.map(|j| matches(&season[i], &season[j])).collect();
            openings_of(&pairs, &season[i].looks)
        })
        .collect()
}

/// One episode's openings, from what it shares with each of the others, and its own pictures.
pub fn openings_of(pairs: &[Vec<Match>], own: &[look::Look]) -> Vec<Stretch> {
    if pairs.is_empty() {
        return Vec::new();
    }
    let need = pairs.len().div_ceil(2);
    let any = votes(pairs, |_| true);
    let fits = |s: &Stretch| (SHORTEST..=LONGEST).contains(&s.len());
    // Later is less likely to be the opening: half a minute later has to be a second longer.
    let worth = |s: &Stretch| s.len() - s.from / 30.0;
    let agreed = stretches(&any, need, GAP)
        .into_iter()
        .filter(fits)
        .max_by(|a, b| worth(a).total_cmp(&worth(b)));
    // A season with more than one opening: one other episode is enough, if it opens both, looking and sounding the same.
    let main = agreed.or_else(|| {
        let sure = votes(pairs, |m| {
            m.at.from < 30.0 && m.at.len() >= 15.0 && m.heard >= 10.0 && m.seen >= 10.0
        });
        stretches(&sure, 1, GAP)
            .into_iter()
            .filter(fits)
            .max_by(|a, b| a.len().total_cmp(&b.len()))
    });
    let mut out: Vec<Stretch> = main.into_iter().collect();
    // Anything else two others show again is titles too: a compilation opens once a chapter.
    let again = votes(pairs, |m| m.seen >= 5.0);
    for s in stretches(&again, need.max(2), GAP).into_iter().filter(fits) {
        if !out.iter().any(|o| o.meets(&s)) {
            out.push(s);
        }
    }
    for s in &mut out {
        if let Some(end) = end_of(pairs, s).filter(|end| end - s.from >= SHORTEST) {
            s.to = end;
        }
        s.to = held(own, s.to);
        // What leads into it counts if even one other episode has it: a button early costs nothing.
        for r in stretches(&any, 1, 2.0) {
            if r.from < s.from && r.to >= s.from {
                s.from = r.from;
            }
        }
        if s.from < LEAD_IN {
            s.from = 0.0;
        }
    }
    out.sort_by(|a, b| a.from.total_cmp(&b.from));
    out
}

/// How many of the others share each moment, a [`STEP`] at a time.
fn votes(pairs: &[Vec<Match>], ok: impl Fn(&Match) -> bool) -> Vec<usize> {
    let mut votes = vec![0usize; (HEAD as f32 / STEP) as usize + 1];
    for pair in pairs {
        let mut mine = vec![false; votes.len()];
        for m in pair.iter().filter(|m| m.at.len() <= SAME_EPISODE && ok(m)) {
            let from = (m.at.from / STEP).round() as usize;
            let to = ((m.at.to / STEP).round() as usize).min(mine.len());
            mine[from.min(to)..to].fill(true);
        }
        for (v, m) in votes.iter_mut().zip(mine) {
            *v += usize::from(m);
        }
    }
    votes
}

/// The stretches with `need` votes or more, joined across gaps of up to `gap` seconds.
fn stretches(votes: &[usize], need: usize, gap: f32) -> Vec<Stretch> {
    let gap = (gap / STEP) as usize;
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (k, _) in votes.iter().enumerate().filter(|(_, v)| **v >= need) {
        match runs.last_mut() {
            Some((_, to)) if k <= *to + gap => *to = k + 1,
            _ => runs.push((k, k + 1)),
        }
    }
    runs.into_iter()
        .map(|(from, to)| Stretch {
            from: from as f32 * STEP,
            to: to as f32 * STEP,
        })
        .collect()
}

/// Where the opening ends: where the most of the others stop agreeing at once, in picture or in sound.
///
/// A theme that plays on under the story stops agreeing somewhere else in every episode, while the pictures all stop at
/// the cut; and where the last card is the episode's own, it is the pictures that differ early and the sound that agrees
/// to the end. With no such place, the lower median: landing late skips the story, landing early shows a little titles.
fn end_of(pairs: &[Vec<Match>], s: &Stretch) -> Option<f32> {
    let least = (s.from + s.len() * 0.5).max(s.from + SHORTEST);
    let ends: Vec<Vec<f32>> = pairs
        .iter()
        .map(|p| {
            p.iter()
                .filter(|m| m.at.len() <= SAME_EPISODE && m.at.meets(s))
                // The same pictures under another voice are still the titles, so there the sound's end says nothing.
                .flat_map(|m| [m.sound_to.max(m.look_to), m.look_to])
                .filter(|&end| end >= least)
                .collect()
        })
        .collect();
    let agree = |end: f32| {
        let near = |p: &&Vec<f32>| p.iter().any(|x| (x - end).abs() <= 1.0);
        ends.iter().filter(near).count()
    };
    let most = ends.iter().flatten().map(|&end| agree(end)).max()?;
    let mut at: Vec<f32> = if most >= 2 {
        let top = ends
            .iter()
            .flatten()
            .copied()
            .filter(|&end| agree(end) == most);
        top.collect()
    } else {
        let each = ends
            .iter()
            .filter_map(|p| p.iter().copied().reduce(f32::max));
        each.collect()
    };
    at.sort_by(f32::total_cmp);
    if most >= 2 {
        // Of two places as many agree on, the later: the last card is part of the titles.
        let last = *at.last()?;
        at.retain(|end| last - end <= 2.0);
    }
    at.get((at.len() - 1) / 2).copied()
}

/// An end inside a picture that is standing still is really where that picture goes: a title card held a little longer
/// in this episode than in the others.
fn held(own: &[look::Look], end: f32) -> f32 {
    let per = look::PER_SECOND as f32;
    let most = (6.0 * per) as usize;
    let at = (end * per) as usize;
    // Half a second before the end, so that it is the titles' picture and not the story's first.
    let Some(last) = at.checked_sub(2).and_then(|i| own.get(i)) else {
        return end;
    };
    let still = own
        .iter()
        .skip(at)
        .take(most)
        .take_while(|l| last.apart(l).is_some_and(|far| far <= 4))
        .count();
    if still >= most {
        return end;
    }
    end.max((at + still) as f32 / per)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::tests::music;
    use crate::sound::Printer;

    /// An episode as its parts' sound: (what is heard, seconds).
    fn episode(parts: &[(u64, f32)]) -> Prints {
        let sound: Vec<i16> = parts.iter().flat_map(|&(seed, s)| music(seed, s)).collect();
        Prints {
            sound: Printer::default().print(&sound),
            looks: Vec::new(),
        }
    }

    const THEME: (u64, f32) = (1, 32.0);

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= 1.0
    }

    #[test]
    fn each_episodes_opening_is_found_where_it_is() {
        // One opens with its titles; two have a scene before them, of different lengths.
        let season = [
            episode(&[THEME, (11, 90.0)]),
            episode(&[(12, 45.0), THEME, (13, 60.0)]),
            episode(&[(14, 71.0), THEME, (15, 40.0)]),
        ];
        let found = openings(&season);
        for (opening, from) in found.iter().zip([0.0, 45.0, 71.0]) {
            assert_eq!(opening.len(), 1, "{found:?}");
            assert!(near(opening[0].from, from), "{found:?}");
            assert!(near(opening[0].to, from + 32.0), "{found:?}");
        }
    }

    #[test]
    fn an_episode_that_opens_differently_gets_no_button() {
        let season = [
            episode(&[THEME, (11, 60.0)]),
            episode(&[THEME, (12, 60.0)]),
            episode(&[(13, 92.0)]),
        ];
        let found = openings(&season);
        assert_eq!(found[0].len(), 1);
        assert!(found[2].is_empty(), "{found:?}");
    }

    #[test]
    fn the_same_episode_twice_is_not_all_opening() {
        let whole = episode(&[(11, 300.0)]);
        assert_eq!(openings(&[whole.clone(), whole]), vec![vec![], vec![]]);
    }

    #[test]
    fn a_four_second_sting_is_left_alone() {
        let season = [
            episode(&[(1, 5.0), (11, 60.0)]),
            episode(&[(1, 5.0), (12, 60.0)]),
        ];
        assert_eq!(openings(&season), vec![vec![], vec![]]);
    }

    #[test]
    fn one_episode_alone_says_nothing() {
        assert_eq!(openings(&[episode(&[THEME, (11, 60.0)])]), vec![vec![]]);
        assert!(openings(&[]).is_empty());
    }

    /// `at` with its sound and picture ending where given.
    fn pair(from: f32, sound_to: f32, look_to: f32) -> Vec<Match> {
        let to = sound_to.max(look_to);
        vec![Match {
            at: Stretch { from, to },
            later: 0.0,
            heard: (sound_to - from).max(0.0),
            seen: (look_to - from).max(0.0),
            sound_to,
            look_to,
        }]
    }

    #[test]
    fn a_theme_playing_on_under_the_story_ends_with_the_pictures() {
        // The pictures all cut at 53; the music fades out somewhere else in each.
        let pairs = [
            pair(0.0, 66.8, 53.2),
            pair(0.0, 58.0, 53.2),
            pair(0.0, 61.0, 53.5),
        ];
        let found = openings_of(&pairs, &[]);
        assert!(near(found[0].to, 53.2), "{found:?}");
    }

    #[test]
    fn a_last_card_of_its_own_ends_with_the_sound() {
        // The pictures differ from 20 on, where the episode's own scenes are shown; the theme ends at 41 in all of them.
        let pairs = [
            pair(0.0, 41.0, 20.0),
            pair(0.0, 41.2, 20.0),
            pair(0.0, 40.8, 20.2),
        ];
        let found = openings_of(&pairs, &[]);
        assert!(near(found[0].to, 41.0), "{found:?}");
    }

    #[test]
    fn the_same_pictures_under_another_voice_are_still_the_titles() {
        // The narrator changes at 85 in two of them; the pictures go on to about 105, each cut a little differently.
        let pairs = [
            pair(0.0, 85.3, 101.5),
            pair(0.0, 85.6, 106.8),
            pair(0.0, 0.0, 104.0),
        ];
        let found = openings_of(&pairs, &[]);
        assert!(near(found[0].to, 104.0), "{found:?}");
    }

    #[test]
    fn an_end_inside_a_held_card_moves_to_the_cut() {
        let card = look::Look {
            bits: 0x0F0F,
            told: u64::MAX,
            plain: 0,
        };
        let story = look::Look {
            bits: u64::MAX,
            told: u64::MAX,
            plain: 0,
        };
        // The card is up from 0 to 15 s, then the story; the others' cards came down at 12.
        let own = [vec![card; 60], vec![story; 40]].concat();
        let pairs = [pair(0.0, 12.0, 12.0), pair(0.0, 12.0, 12.0)];
        assert_eq!(openings_of(&pairs, &own)[0].to, 15.0);
        // A picture that never moves on is not a card.
        let still = vec![card; 200];
        assert!(near(openings_of(&pairs, &still)[0].to, 12.0));
    }
}
