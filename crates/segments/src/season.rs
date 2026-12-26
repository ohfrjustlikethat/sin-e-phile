//! A season's episodes compared with each other: the stretch near the start that comes back in the others is its opening
//! titles.

use crate::compare::{heard, seen, seen_with_sound, Shared, SOUND_LEAST};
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
const LEAD_IN: f32 = 8.0;
/// What the others agree on must be at least this long by itself, before what leads into it is counted.
const CORE: f32 = 5.0;
/// Ends this close are the same end.
const SAME_END: f32 = 1.5;
/// Two pieces at distances this close, in seconds, are at one place in the other episode.
const SAME_PLACE: f32 = 20.0;
/// Episodes each side of one that it is compared with.
pub const NEIGHBOURS: usize = 3;
/// Sound that agrees less than this, a moment, is a worn copy's: a clean one scores 12 to 30.
const WORN: f32 = 8.0;
/// Sound that agrees for less than this is an effect from the same library, not a theme.
const LEAST_HEARD: f32 = 3.0;
/// The least that sound must agree where the pictures never do. A tune by itself says that a theme is playing, not that
/// the titles are up: a short one is as likely to be under the story, or under someone talking.
const SOUND_ALONE: f32 = 25.0;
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
    /// Where the picture starts to.
    pub look_from: f32,
    /// How well the sound agrees, a moment.
    pub rate: f32,
    /// Whether the picture is the same anywhere in it, laid where the sound is.
    pub looks_too: bool,
}

/// What two episodes share, sound and picture together. Stretches at the same distance are one, if what parts them is
/// short.
pub fn matches(a: &Prints, b: &Prints) -> Vec<Match> {
    let least = (LEAST_HEARD * sound::PER_SECOND as f32) as usize;
    let sounds = heard(&a.sound, &b.sound, SOUND_LEAST)
        .into_iter()
        .filter(|s| s.len >= least)
        .map(|s| (s, true));
    let looks = seen(&a.looks, &b.looks).into_iter().map(|s| (s, false));
    let looks_too = |s: &Shared| {
        let at = |moment: usize| moment * look::PER_SECOND / sound::PER_SECOND;
        let later = at(s.b) as isize - at(s.a) as isize;
        seen_with_sound(&a.looks, &b.looks, at(s.a)..at(s.a + s.len), later)
    };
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
                sound_to: only(sound, (s.a + s.good) as f32 / per),
                look_to: only(!sound, at.to),
                look_from: only(!sound, at.from),
                rate: only(sound, s.score as f32 / s.len as f32),
                looks_too: !sound || looks_too(&s),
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
                // Music that goes on far weaker is the theme under the story.
                if m.rate >= o.rate * 0.5 {
                    o.sound_to = o.sound_to.max(m.sound_to);
                    o.rate = o.rate.max(m.rate);
                }
                if m.seen > 0.0 && o.seen == 0.0 {
                    (o.look_from, o.look_to) = (m.look_from, m.look_to);
                } else if m.look_from - o.look_to <= GAP {
                    o.look_to = o.look_to.max(m.look_to);
                }
                o.seen += m.seen;
                o.looks_too |= m.looks_too;
            }
            None => out.push(m),
        }
    }
    out
}

/// Each episode's openings, in order: none, if nothing near its start comes back in the others. Usually one; a file that
/// holds two episodes, or a compilation, opens more than once. Each is compared with the [`NEIGHBOURS`] either side.
pub fn openings(season: &[Prints]) -> Vec<Vec<Stretch>> {
    let near = |i: usize| {
        (i.saturating_sub(NEIGHBOURS)..season.len().min(i + NEIGHBOURS + 1))
            .filter(move |&j| j != i)
    };
    let pairs: Vec<Vec<(usize, Vec<Match>)>> = (0..season.len())
        .map(|i| {
            near(i)
                .map(|j| (j, matches(&season[i], &season[j])))
                .collect()
        })
        .collect();
    let own: Vec<Vec<Stretch>> = (pairs.iter().zip(season))
        .map(|(p, s)| {
            let pairs: Vec<&[Match]> = p.iter().map(|(_, m)| m.as_slice()).collect();
            openings_of(&pairs, &s.looks)
        })
        .collect();
    (0..season.len())
        .map(|i| match borrowed(&pairs[i], &own) {
            // A worn copy's own word is only where it was too worn to follow.
            Some(b) if own[i].first().is_none_or(|o| o.meets(&b)) => {
                let after = own[i].iter().skip(1).filter(|o| !o.meets(&b)).copied();
                std::iter::once(b).chain(after).collect()
            }
            _ => own[i].clone(),
        })
        .collect()
}

/// The opening of an episode too worn to say for itself where it ends: where the others' openings fall in it, by the part
/// of them that could still be heard. Only if the others agree.
fn borrowed(pairs: &[(usize, Vec<Match>)], own: &[Vec<Stretch>]) -> Option<Stretch> {
    let mut there: Vec<Stretch> = Vec::new();
    for (j, matches) in pairs {
        let best = matches
            .iter()
            .max_by(|a, b| (a.heard + a.seen).total_cmp(&(b.heard + b.seen)));
        let Some(m) = best else { continue };
        if m.seen > 0.0 || m.rate >= WORN {
            return None;
        }
        // Where that stretch is in the other one, and what the other one says it belongs to.
        let in_other = Stretch {
            from: m.at.from + m.later,
            to: m.at.to + m.later,
        };
        if let Some(o) = own[*j].iter().find(|o| o.meets(&in_other)) {
            there.push(Stretch {
                from: o.from - m.later,
                to: o.to - m.later,
            });
        }
    }
    let agree = |s: &Stretch| {
        there
            .iter()
            .filter(|o| (o.to - s.to).abs() <= SAME_END)
            .count()
    };
    let best = there.iter().max_by_key(|s| agree(s)).copied()?;
    let from = if best.from < LEAD_IN { 0.0 } else { best.from };
    let found = Stretch { from, to: best.to };
    (agree(&best) >= 2 && (SHORTEST..=LONGEST).contains(&found.len())).then_some(found)
}

/// One episode's openings, from what it shares with each of the others, and its own pictures.
fn openings_of(pairs: &[&[Match]], own: &[look::Look]) -> Vec<Stretch> {
    if pairs.is_empty() {
        return Vec::new();
    }
    let need = pairs.len().div_ceil(2);
    let any = votes(pairs, |_| true);
    let fits = |s: &Stretch| (SHORTEST..=LONGEST).contains(&s.len());
    // Later is less likely to be the opening: half a minute later has to be a second longer. Looking the same as well is
    // worth more than any length: music comes from a shelf, and pictures do not.
    let worth = |s: &Stretch| {
        let looks = pairs
            .iter()
            .flat_map(|p| p.iter())
            .any(|m| m.seen >= 5.0 && m.at.meets(s));
        s.len() - s.from / 30.0 + if looks { LONGEST } else { 0.0 }
    };
    let backed = |s: &Stretch| {
        let by = |p: &&&[Match]| pieces(p, s).map(|m| within(m, s)).sum::<f32>() >= s.len() * 0.5;
        pairs.iter().filter(by).count() >= need
    };
    // What leads into it counts if even one other episode has it: a button early costs nothing.
    let alone = stretches(&any, 1, 2.0);
    let led = |mut s: Stretch| {
        for r in &alone {
            if r.from < s.from && r.to >= s.from {
                s.from = r.from;
            }
        }
        if s.from < LEAD_IN {
            s.from = 0.0;
        }
        s
    };
    let agreed = stretches(&any, need, GAP)
        .into_iter()
        .filter(|s| s.len() >= CORE && backed(s))
        .map(led)
        .filter(fits)
        .max_by(|a, b| worth(a).total_cmp(&worth(b)));
    // A season with more than one opening: one other episode is enough, if it opens both, looking and sounding the same
    // or looking the same for long.
    let main = agreed.or_else(|| {
        let sure = votes(pairs, |m| {
            let both = m.at.len() >= 15.0 && m.heard >= 10.0 && m.seen >= 10.0;
            m.at.from < 30.0 && (both || m.seen >= 20.0)
        });
        stretches(&sure, 1, GAP)
            .into_iter()
            .map(led)
            .filter(fits)
            .max_by(|a, b| a.len().total_cmp(&b.len()))
    });
    let main = main.filter(|s| {
        let heard = |p: &&[Match]| pieces(p, s).map(|m| m.heard).sum::<f32>();
        let looks_too = |p: &&[Match]| pieces(p, s).any(|m| m.looks_too);
        pairs.iter().any(looks_too) || pairs.iter().any(|p| heard(p) >= SOUND_ALONE)
    });
    let mut out: Vec<Stretch> = main.into_iter().collect();
    // Anything else two others show again is titles too: a compilation opens once a chapter.
    let again = votes(pairs, |m| m.seen >= 5.0);
    for s in stretches(&again, need.max(2), GAP)
        .into_iter()
        .map(led)
        .filter(fits)
    {
        if !out.iter().any(|o| o.meets(&s)) {
            out.push(s);
        }
    }
    for s in &mut out {
        if let Some(end) = end_of(pairs, s).filter(|end| end - s.from >= SHORTEST) {
            s.to = end;
        }
        let on = pairs.iter().filter_map(|p| goes_on(p, s));
        s.to = on.fold(s.to, |to, end| {
            if end - s.from <= LONGEST {
                to.max(end)
            } else {
                to
            }
        });
        s.to = held(own, s.to);
    }
    out.sort_by(|a, b| a.from.total_cmp(&b.from));
    out
}

/// How many of the others share each moment, a [`STEP`] at a time.
fn votes(pairs: &[&[Match]], ok: impl Fn(&Match) -> bool) -> Vec<usize> {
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

/// How much of a match is in a stretch, in seconds.
fn within(m: &Match, s: &Stretch) -> f32 {
    m.at.to.min(s.to) - m.at.from.max(s.from)
}

/// What a pair shares of a stretch. One file may be cut or run a little differently from the other, so a pair can agree
/// in several pieces, but at about one place in the other: a tune that is somewhere else in it is from the shelf, and
/// not the theme.
fn pieces<'a>(pair: &'a [Match], s: &'a Stretch) -> impl Iterator<Item = &'a Match> + 'a {
    let here = move |m: &&Match| m.at.len() <= SAME_EPISODE && m.at.meets(s);
    let at = move |later: f32| {
        let same = move |m: &&Match| (m.later - later).abs() <= SAME_PLACE;
        pair.iter().filter(here).filter(same)
    };
    let covers = move |m: &Match| at(m.later).map(|m| within(m, s)).sum::<f32>();
    let main = (pair.iter().filter(here)).max_by(|a, b| covers(a).total_cmp(&covers(b)));
    main.into_iter().flat_map(move |main| at(main.later))
}

/// How far one of the others goes on from inside a stretch both sounding and looking the same. No story does both, so
/// this is still the titles, even where the rest of the season has shorter ones.
fn goes_on(pair: &[Match], s: &Stretch) -> Option<f32> {
    let main = pieces(pair, s).max_by(|a, b| within(a, s).total_cmp(&within(b, s)))?;
    let mut both: Vec<(f32, f32)> = pair
        .iter()
        .filter(|m| (m.later - main.later).abs() <= SAME_PLACE && m.at.len() <= SAME_EPISODE)
        .filter(|m| m.heard > 0.0 && m.seen > 0.0)
        .map(|m| (m.at.from, m.sound_to.min(m.look_to)))
        .collect();
    both.sort_by(|a, b| a.0.total_cmp(&b.0));
    both.into_iter()
        .fold((s.to, None), |(to, found), (from, end)| {
            if from <= to + 1.0 && end > s.from {
                (to.max(end), Some(found.map_or(end, |f: f32| f.max(end))))
            } else {
                (to, found)
            }
        })
        .1
}

/// Where the opening ends: where the most of the others stop agreeing, in picture or in sound.
///
/// A theme that plays on under the story stops agreeing somewhere else in every episode, while the pictures all stop at
/// the cut; and where the last card is the episode's own, it is the pictures that differ early and the sound that agrees
/// to the end. With one other episode there is no telling which, so the earlier: landing late skips the story, landing
/// early shows a little titles.
fn end_of(pairs: &[&[Match]], s: &Stretch) -> Option<f32> {
    let least = (s.from + s.len() * 0.5).max(s.from + SHORTEST);
    let mut ends: Vec<Vec<(f32, f32)>> = Vec::new();
    for pair in pairs {
        let pieces = || pieces(pair, s);
        let best = pieces().map(|m| m.rate).fold(0.0, f32::max);
        let sound = pieces()
            .filter(|m| m.rate >= best * 0.5)
            .map(|m| m.sound_to)
            .fold(0.0, f32::max);
        // Pictures alike again well after they differed are the story's: the same street, the same house.
        let look = pieces().filter(|m| m.seen > 0.0).fold(0.0, |to: f32, m| {
            let on = to == 0.0 || m.look_from - to <= GAP;
            if on {
                to.max(m.look_to)
            } else {
                to
            }
        });
        // The same pictures under another voice are still the titles, so there the sound's end says less.
        let said = [
            (look, 1.0),
            (sound, if look > sound + 1.0 { 0.4 } else { 1.0 }),
        ];
        let said: Vec<(f32, f32)> = said.into_iter().filter(|(end, _)| *end >= least).collect();
        // A pair lost before halfway was too worn to say.
        if !said.is_empty() {
            ends.push(said);
        }
    }
    let all = || ends.iter().flatten().map(|&(end, _)| end);
    if ends.len() == 1 {
        return all().reduce(f32::min);
    }
    // The votes of the ends in the second and a half up to one, each pair counted once.
    let votes = |at: f32| -> f32 {
        let of = |p: &Vec<(f32, f32)>| {
            let near = p
                .iter()
                .filter(|(end, _)| (0.0..=SAME_END).contains(&(at - end)));
            near.map(|&(_, vote)| vote).fold(0.0, f32::max)
        };
        ends.iter().map(of).sum()
    };
    // Of two places with as many, the later: the last card is part of the titles.
    let best = all().max_by(|a, b| votes(*a).total_cmp(&votes(*b)).then(a.total_cmp(b)))?;
    if votes(best) > 1.0 {
        return Some(best);
    }
    // No two agree: the middle one.
    let mut sure: Vec<f32> = ends
        .iter()
        .flatten()
        .filter(|e| e.1 == 1.0)
        .map(|e| e.0)
        .collect();
    sure.sort_by(f32::total_cmp);
    sure.get((sure.len() - 1) / 2).copied()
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
            look_from: from,
            rate: 20.0,
            looks_too: look_to > from,
        }]
    }

    /// One episode's openings from its pairs alone.
    fn from(pairs: &[Vec<Match>], own: &[look::Look]) -> Vec<Stretch> {
        openings_of(&pairs.iter().map(Vec::as_slice).collect::<Vec<_>>(), own)
    }

    #[test]
    fn a_file_run_a_little_differently_agrees_in_pieces() {
        // The second half of the titles is 1.3 s earlier in the other file: still one opening, to its end.
        let mut two = pair(0.0, 26.6, 0.0);
        two.extend(pair(26.4, 43.5, 0.0).map_later(-1.3));
        let found = from(&[two, pair(0.0, 20.5, 0.0)], &[]);
        assert!(near(found[0].to, 43.5), "{found:?}");
    }

    #[test]
    fn music_from_the_shelf_is_no_theme() {
        // A minute of cues every episode uses, each somewhere else in every other one.
        let cues = |later: [f32; 3]| -> Vec<Match> {
            (0..3)
                .flat_map(|k| {
                    pair(60.0 + 22.0 * k as f32, 80.0 + 22.0 * k as f32, 0.0).map_later(later[k])
                })
                .collect()
        };
        let shelf = [cues([350.0, 120.0, -40.0]), cues([90.0, 300.0, 210.0])];
        assert!(from(&shelf, &[]).is_empty(), "{:?}", from(&shelf, &[]));
        // And one right after the titles does not lengthen them.
        let titled = |later: f32| {
            let mut p = pair(0.0, 41.0, 41.5);
            p.extend(pair(42.6, 69.0, 0.0).map_later(later));
            p
        };
        let found = from(&[titled(230.0), titled(171.0), titled(500.0)], &[]);
        assert!(found.len() == 1 && near(found[0].to, 41.5), "{found:?}");
    }

    #[test]
    fn the_same_street_again_after_the_titles_is_the_story() {
        let street = |later: f32| {
            let mut p = pair(0.0, 67.0, 53.2);
            p.extend(pair(62.8, 0.0, 67.5).map_later(later));
            p
        };
        let found = from(&[street(1.2), pair(0.0, 60.0, 53.2), street(1.2)], &[]);
        assert!(near(found[0].to, 53.2), "{found:?}");
    }

    #[test]
    fn a_worn_copy_borrows_its_end_and_a_clean_one_does_not() {
        let theirs = [
            vec![Stretch {
                from: 0.0,
                to: 25.0,
            }],
            vec![Stretch {
                from: 1.0,
                to: 26.0,
            }],
            vec![],
        ];
        let worn = |later: f32, rate: f32| {
            let mut p = pair(8.0, 15.0, 0.0).map_later(later);
            p[0].rate = rate;
            p
        };
        let pairs = [(0, worn(-1.5, 5.0)), (1, worn(-0.5, 5.0))];
        let found = borrowed(&pairs, &theirs).expect("both say the same");
        assert!(found.from == 0.0 && near(found.to, 26.5), "{found:?}");
        // A clean copy that stops agreeing at 15 has shorter titles.
        let clean = [(0, worn(-1.5, 20.0)), (1, worn(-0.5, 20.0))];
        assert_eq!(borrowed(&clean, &theirs), None);
        // Two that say different things are not believed, nor is one alone.
        assert_eq!(
            borrowed(&[(0, worn(-1.5, 5.0)), (1, worn(8.0, 5.0))], &theirs),
            None
        );
        assert_eq!(borrowed(&pairs[..1], &theirs), None);
    }

    trait Later {
        fn map_later(self, later: f32) -> Self;
    }
    impl Later for Vec<Match> {
        fn map_later(mut self, later: f32) -> Self {
            self.iter_mut().for_each(|m| m.later = later);
            self
        }
    }

    #[test]
    fn a_short_tune_with_other_pictures_is_not_the_titles() {
        // Fifteen seconds of band under the announcer, over a different picture in every episode.
        let band = [pair(0.0, 15.5, 0.0), pair(0.0, 15.2, 0.0)];
        assert!(from(&band, &[]).is_empty(), "{:?}", from(&band, &[]));
        // The same tune with the card it belongs to in one of them, or a whole theme, is.
        let mut card = band.clone();
        card[1][0].looks_too = true;
        assert!(near(from(&card, &[])[0].to, 15.5));
        let theme = [pair(0.0, 29.8, 0.0), pair(0.0, 29.1, 0.0)];
        assert!(near(from(&theme, &[])[0].to, 29.8));
    }

    #[test]
    fn titles_longer_in_some_episodes_than_in_others_go_on_to_their_end() {
        // Two episodes open with the sponsor's sketch after the titles; the rest have the titles only.
        let long = [
            pair(0.0, 105.9, 113.5),
            pair(0.0, 29.2, 25.0),
            pair(0.0, 26.2, 27.5),
        ];
        assert!(
            near(from(&long, &[])[0].to, 105.9),
            "{:?}",
            from(&long, &[])
        );
        // Only a tune going on, or only pictures, is no reason to.
        for other in [pair(0.0, 90.0, 27.0), pair(0.0, 27.0, 90.0)] {
            let short = [other, pair(0.0, 27.2, 27.0), pair(0.0, 27.2, 27.5)];
            assert!(from(&short, &[])[0].to < 29.0, "{:?}", from(&short, &[]));
        }
    }

    #[test]
    fn a_theme_playing_on_under_the_story_ends_with_the_pictures() {
        // The pictures all cut at 53; the music fades out somewhere else in each.
        let pairs = [
            pair(0.0, 66.8, 53.2),
            pair(0.0, 58.0, 53.2),
            pair(0.0, 61.0, 53.5),
        ];
        let found = from(&pairs, &[]);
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
        let found = from(&pairs, &[]);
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
        let found = from(&pairs, &[]);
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
        assert_eq!(from(&pairs, &own)[0].to, 15.0);
        // A picture that never moves on is not a card.
        let still = vec![card; 200];
        assert!(near(from(&pairs, &still)[0].to, 12.0));
    }
}
