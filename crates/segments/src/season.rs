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
/// Longer than this, it may be no longer than what came before it: a maker's logo and then a scene are not the start of
/// titles that come after the scene.
const SHORT_GAP: f32 = 2.0;
/// A story does not start this soon after the file does: an opening that begins within it begins the file.
const LEAD_IN: f32 = 5.0;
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
/// A title card is held at most this much longer in one episode than in the others. A picture that stands still for
/// longer is the story's first shot.
const HELD: f32 = 2.25;
/// Sound that a later opening must share, as well as its pictures.
const ALSO_HEARD: f32 = 3.0;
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
    /// Where each starts to.
    pub sound_from: f32,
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
                sound_from: only(sound, at.from),
                look_from: only(!sound, at.from),
                rate: only(sound, s.score as f32 / s.len as f32),
                looks_too: !sound || looks_too(&s),
            }
        })
        .collect();
    all.sort_by(|x, y| x.at.from.total_cmp(&y.at.from));
    let pictures: Vec<Match> = all.iter().filter(|m| m.seen >= CORE).copied().collect();
    let mut out: Vec<Match> = Vec::new();
    for m in all {
        // Sound and picture can be a second apart in a badly made file.
        let joins =
            |o: &&mut Match| (o.later - m.later).abs() <= 1.0 && one_opening(&o.at, m.at.from, GAP);
        match out.iter_mut().find(joins) {
            Some(o) => {
                o.at.to = o.at.to.max(m.at.to);
                if o.heard == 0.0 {
                    o.sound_from = m.sound_from;
                }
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
    looking_alike_again(&mut out, &pictures);
    out
}

/// Pictures that come back while the sound has never stopped agreeing are still the titles: what parts them is each
/// episode's own scenes, shown under the theme.
fn looking_alike_again(matches: &mut [Match], pictures: &[Match]) {
    for m in matches {
        let under_it = |p: &&Match| {
            (p.later - m.later).abs() <= 1.0 && p.at.from >= m.at.from && p.look_to <= m.sound_to
        };
        let back = pictures.iter().filter(under_it).map(|p| p.look_to);
        m.look_to = back.fold(m.look_to, f32::max);
    }
}

/// Whether what starts at `next` belongs to the same titles as the stretch before it.
fn one_opening(before: &Stretch, next: f32, gap: f32) -> bool {
    next - before.to <= gap.min(before.len().max(SHORT_GAP))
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
    let looks = |s: &Stretch| {
        let mut all = pairs.iter().flat_map(|p| p.iter());
        all.any(|m| m.seen >= 5.0 && m.at.meets(s))
    };
    let worth = |s: &Stretch| s.len() - s.from / 30.0 + if looks(s) { LONGEST } else { 0.0 };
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
    let some: Vec<Stretch> = stretches(&any, need, GAP)
        .into_iter()
        .filter(|s| s.len() >= CORE && backed(s))
        .map(led)
        .filter(fits)
        .collect();
    // Of several as good, the first: a programme with headlines before its titles opens twice.
    let best = some.iter().max_by(|a, b| worth(a).total_cmp(&worth(b)));
    let agreed = best.and_then(|best| {
        let as_good = |s: &&Stretch| looks(s) == looks(best) && s.len() >= best.len() * 0.5;
        some.iter().copied().find(|s| as_good(&s))
    });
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
    // Anything else two others show again is titles too: a compilation opens once a chapter. It is in the middle of the
    // programme, with something to miss on either side, so only what looks and sounds the same counts.
    let both: Vec<Vec<Match>> = pairs.iter().map(|p| both(p)).collect();
    let both: Vec<&[Match]> = both.iter().map(Vec::as_slice).collect();
    let again = stretches(&votes(&both, |_| true), need.max(2), GAP);
    let again = again
        .into_iter()
        .filter(|s| fits(s) && !main.is_some_and(|main| main.meets(s)));
    let mut out: Vec<Stretch> = again.collect();
    out.extend(main.map(|s| ended(pairs, own, s)));
    out.sort_by(|a, b| a.from.total_cmp(&b.from));
    out
}

/// What two episodes share both to the eye and to the ear.
fn both(pair: &[Match]) -> Vec<Match> {
    let each = pair.iter().filter_map(|m| {
        let at = Stretch {
            from: m.sound_from.max(m.look_from),
            to: m.sound_to.min(m.look_to),
        };
        let enough = m.seen >= CORE && m.heard >= ALSO_HEARD && at.len() > 0.0;
        // As long as an episode, it is one: `votes` leaves that out by its length.
        (enough && m.at.len() <= SAME_EPISODE).then_some(Match { at, ..*m })
    });
    each.collect()
}

/// An opening with its end put where the others say it is.
fn ended(pairs: &[&[Match]], own: &[look::Look], mut s: Stretch) -> Stretch {
    if let Some(end) = end_of(pairs, &s).filter(|end| end - s.from >= SHORTEST) {
        s.to = end;
    }
    let on = pairs.iter().filter_map(|p| goes_on(p, &s));
    s.to = on
        .filter(|end| end - s.from <= LONGEST)
        .fold(s.to, f32::max);
    // Where the pictures stopped agreeing well before, the one on the screen is not the titles'.
    let mut all = pairs.iter().flat_map(|p| p.iter());
    if all.any(|m| m.seen > 0.0 && m.at.meets(&s) && (m.look_to - s.to).abs() <= SAME_END) {
        s.to = held(own, s.to);
    }
    s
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
    let mut runs: Vec<Stretch> = Vec::new();
    for (k, _) in votes.iter().enumerate().filter(|(_, v)| **v >= need) {
        let from = k as f32 * STEP;
        let to = from + STEP;
        match runs.last_mut() {
            Some(run) if one_opening(run, from, gap) => run.to = to,
            _ => runs.push(Stretch { from, to }),
        }
    }
    runs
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
    // Of two places with as many, the earlier: a theme can play on, the same in every episode, over the story's first shot.
    let best = all().max_by(|a, b| votes(*a).total_cmp(&votes(*b)).then(b.total_cmp(a)))?;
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
    let most = (HELD * per) as usize;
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
    fn titles_that_change_every_other_week_are_found_two_episodes_away() {
        let season: Vec<Prints> = (0..5u64)
            .map(|n| episode(&[(1 + n % 2, 30.0), (11 + n, 60.0)]))
            .collect();
        // The third has the first's and the fifth's, and neither the one before it nor the one after.
        let found = &openings(&season)[2];
        assert!(found.len() == 1 && near(found[0].to, 30.0), "{found:?}");
    }

    #[test]
    fn a_door_that_slams_the_same_is_not_a_match_and_a_short_tune_is() {
        let shared = |secs: f32| {
            let of = |own: u64| episode(&[(own, 20.0), (1, secs), (own + 10, 20.0)]).sound;
            let only = |sound| Prints {
                sound,
                looks: Vec::new(),
            };
            matches(&only(of(2)), &only(of(3))).len()
        };
        assert_eq!(shared(2.0), 0);
        assert_eq!(shared(5.0), 1);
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
            sound_from: from,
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
    fn a_greeting_before_the_titles_is_not_theirs_and_a_worn_start_is() {
        let starts = |at: f32| from(&[pair(at, 30.0, 30.0), pair(at, 30.0, 30.0)], &[])[0].from;
        // Six seconds of someone saying what is in this week's.
        assert!(near(starts(6.3), 6.3));
        assert_eq!(starts(3.0), 0.0);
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
    fn an_act_used_twice_and_an_episode_twice_are_no_opening() {
        // Two hundred seconds of a flashback episode; the same recording under two names.
        let act = [pair(0.0, 200.0, 200.0), pair(0.0, 200.0, 200.0)];
        assert!(from(&act, &[]).is_empty(), "{:?}", from(&act, &[]));
        // The same episode under another name is no witness: of the two others, only one shows this again.
        let twice = [pair(0.0, 600.0, 600.0), pair(40.0, 70.0, 70.0), vec![]];
        assert!(from(&twice, &[]).is_empty(), "{:?}", from(&twice, &[]));
    }

    #[test]
    fn what_leads_into_nothing_much_is_no_opening() {
        // The others agree on three seconds; one of them agrees on what comes before those too.
        let mut long = pair(20.0, 33.0, 33.0);
        long.extend(pair(33.0, 36.0, 36.0));
        let sting = [long, pair(33.0, 36.0, 36.0), pair(33.0, 36.0, 36.0)];
        assert!(from(&sting, &[]).is_empty(), "{:?}", from(&sting, &[]));
    }

    #[test]
    fn ends_a_moment_apart_are_the_same_end() {
        // Three say about 40, each a little differently; two say 31, where a picture comes back.
        let pairs = [
            pair(0.0, 40.1, 0.0),
            pair(0.0, 40.8, 31.0),
            pair(0.0, 41.3, 31.0),
        ];
        assert!(
            near(from(&pairs, &[])[0].to, 41.0),
            "{:?}",
            from(&pairs, &[])
        );
    }

    #[test]
    fn a_theme_that_plays_on_the_same_in_every_episode_ends_with_the_pictures() {
        // Eleven seconds more of it, over whatever the story opens on. As many say 23 as say 35.
        let pairs = [
            pair(0.0, 35.4, 23.2),
            pair(0.0, 35.5, 23.2),
            pair(0.0, 35.6, 23.5),
        ];
        let found = from(&pairs, &[]);
        assert!(near(found[0].to, 23.5), "{found:?}");
    }

    #[test]
    fn a_card_after_the_episodes_own_scenes_is_still_the_titles() {
        // The titles, this episode's scenes, then the maker's card, under one theme that ends after them.
        let card = pair(42.0, 0.0, 52.2);
        let mut titles = pair(0.0, 58.7, 20.5);
        looking_alike_again(&mut titles, &card);
        assert_eq!(titles[0].look_to, 52.2);
        // Once the theme is over, or somewhere else in the other episode, it says nothing about these titles.
        for (theme_to, later) in [(45.0, 0.0), (58.7, 9.0)] {
            let mut titles = pair(0.0, theme_to, 20.5);
            looking_alike_again(&mut titles, &card.clone().map_later(later));
            assert_eq!(titles[0].look_to, 20.5);
        }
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
        // The card is up from 0 to 14 s, then the story; the others' cards came down at 12.
        let own = [vec![card; 56], vec![story; 40]].concat();
        let pairs = [pair(0.0, 12.0, 12.0), pair(0.0, 12.0, 12.0)];
        assert_eq!(from(&pairs, &own)[0].to, 14.0);
        // A picture that stands for longer is the story's: two people who sit where the last card was.
        let still = [vec![card; 64], vec![story; 40]].concat();
        assert_eq!(from(&pairs, &still)[0].to, 12.0);
        // And so is one where the others' pictures had gone their own way well before.
        let under = [
            pair(0.0, 12.0, 9.0),
            pair(0.0, 12.0, 9.0),
            pair(0.0, 12.0, 0.0),
        ];
        assert_eq!(from(&under, &own)[0].to, 12.0);
    }

    #[test]
    fn a_logo_before_a_scene_is_not_the_start_of_the_titles() {
        // Four seconds of logo, a scene as long as it in two of them, and then titles too short for a button.
        let logo = |scene: f32| {
            let mut p = pair(0.0, 4.0, 4.0);
            p.extend(pair(4.0 + scene, 12.0 + scene - 0.5, 12.0 + scene - 0.5));
            p
        };
        let found = from(&[logo(7.0), logo(7.0)], &[]);
        assert!(found.is_empty(), "{found:?}");
        // A card with the episode's own name, after twenty seconds of titles, is part of them.
        let mut card = pair(0.0, 20.0, 20.0);
        card.extend(pair(27.0, 35.0, 35.0));
        let found = from(&[card.clone(), card], &[]);
        assert!(found.len() == 1 && near(found[0].to, 35.0), "{found:?}");
    }

    #[test]
    fn a_programme_that_opens_twice_has_both() {
        // Headlines with their titles, a minute of talk, and longer titles.
        let twice = |talk: f32| {
            let mut p = pair(0.0, 25.0, 25.0);
            p.extend(pair(75.0, 105.0, 105.0).map_later(talk));
            p
        };
        let found = from(&[twice(3.0), twice(-5.0)], &[]);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].from == 0.0 && near(found[0].to, 25.0), "{found:?}");
        assert!(
            near(found[1].from, 75.0) && near(found[1].to, 105.0),
            "{found:?}"
        );
        // The second is only as long as both its sound and its pictures: the wide shot before it is the talk.
        let wide = |mut p: Vec<Match>| {
            p[1].look_from = 68.0;
            p[1].at.from = 68.0;
            p
        };
        let found = from(&[wide(twice(3.0)), wide(twice(-5.0))], &[]);
        assert!(near(found[1].from, 75.0), "{found:?}");
        // With pictures alone it is a frame drawn round everything the programme shows.
        let frame = |mut p: Vec<Match>| {
            p[1].heard = 0.0;
            p
        };
        let found = from(&[frame(twice(3.0)), frame(twice(-5.0))], &[]);
        assert_eq!(found.len(), 1, "{found:?}");
    }
}
