//! A recap: short clips of the episode before, one after another, near the start of this one.
//!
//! What gives it away is that the clips come from different places in the earlier episode and follow close on each
//! other. A tune the series uses twice is one long stretch, and stock footage is far from the next of its kind.
//!
//! Subtitles say it outright ("Previously on..."), but only where it starts, so they need an opening after it to say
//! where it ends.

use crate::compare::heard;
use crate::{look, sound, Prints, Stretch};

/// A recap is over by this many seconds in.
pub const WITHIN: f32 = 300.0;

/// The least a clip must score: about a second in which the sound agrees well.
const CLIP: i32 = 150;
/// How well it must agree, a moment: the clips of a real recap score 11 to 18, and a tune heard again under dialogue 2
/// to 8.
const GOOD: i32 = 10;
/// The fewest clips.
const CLIPS: usize = 4;
/// The most between two clips, in seconds: one of them had music over it and did not match.
const BETWEEN: f32 = 6.0;
/// A clip longer than this is a scene or a tune used again.
const LONGEST_CLIP: f32 = 25.0;
/// Two clips from nearer than this in the earlier episode are one place.
const PLACE: f32 = 20.0;
/// How far before the first clip that matched the recap may have begun.
const LEAD: f32 = 45.0;
/// And how soon after the last it is over.
const TRAIL: f32 = 3.0;

/// The recap in an episode whose first minutes are `own`, given the whole sound of the episode before it. `openings`
/// are both episodes' own: titles are shared too, and are no clip.
pub fn recap(
    own: &Prints,
    openings: &[Stretch],
    before: &[sound::Moment],
    before_openings: &[Stretch],
) -> Option<Stretch> {
    let per = sound::PER_SECOND as f32;
    let head = own.sound.len().min((WITHIN * per) as usize);
    let mut clips: Vec<(Stretch, f32)> = heard(&own.sound[..head], before, CLIP)
        .into_iter()
        .filter(|s| s.score >= GOOD * s.len as i32)
        .map(|s| {
            let at = |i: usize| Stretch {
                from: i as f32 / per,
                to: (i + s.len) as f32 / per,
            };
            (at(s.a), at(s.b))
        })
        .filter(|(a, b)| {
            a.len() <= LONGEST_CLIP
                && !openings.iter().any(|o| o.meets(a))
                && !before_openings.iter().any(|o| o.meets(b))
        })
        .map(|(a, b)| (a, b.from))
        .collect();
    clips.sort_by(|x, y| x.0.from.total_cmp(&y.0.from));
    let mut runs: Vec<Vec<(Stretch, f32)>> = Vec::new();
    for clip in clips {
        match runs.last_mut() {
            Some(run) if run.last().is_some_and(|l| clip.0.from - l.0.to <= BETWEEN) => {
                run.push(clip)
            }
            _ => runs.push(vec![clip]),
        }
    }
    let places = |run: &Vec<(Stretch, f32)>| {
        let mut from: Vec<f32> = run.iter().map(|c| c.1).collect();
        from.sort_by(f32::total_cmp);
        from.dedup_by(|b, a| *b - *a < PLACE);
        from.len()
    };
    let run = runs.into_iter().find(|run| places(run) >= CLIPS)?;
    let clips = Stretch {
        from: run.first()?.0.from,
        to: run.iter().map(|c| c.0.to).reduce(f32::max)?,
    };
    // Titles before it are not part of it.
    let after = openings
        .iter()
        .map(|o| o.to)
        .filter(|&to| to <= clips.from)
        .fold(0.0, f32::max);
    Some(Stretch {
        from: black_before(&own.looks, clips.from)
            .unwrap_or(clips.from)
            .max(after),
        to: black_after(&own.looks, clips.to).unwrap_or(clips.to),
    })
}

/// The end of the last black screen before `at`, within [`LEAD`].
fn black_before(looks: &[look::Look], at: f32) -> Option<f32> {
    let per = look::PER_SECOND as f32;
    let (from, to) = (((at - LEAD).max(0.0) * per) as usize, (at * per) as usize);
    let to = to.min(looks.len());
    // Two pictures running: a single one is a cut between two dark shots.
    let last = (from + 1..to)
        .rev()
        .find(|&i| looks[i].black() && looks[i - 1].black())?;
    Some((last + 1) as f32 / per)
}

/// The start of the first black screen after `at`, within [`TRAIL`].
fn black_after(looks: &[look::Look], at: f32) -> Option<f32> {
    let per = look::PER_SECOND as f32;
    let from = (at * per) as usize;
    let to = (((at + TRAIL) * per) as usize).min(looks.len());
    (from..to)
        .find(|&i| looks[i].black())
        .map(|i| i as f32 / per)
}

/// A line of subtitles: when, and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub from: f32,
    pub text: String,
}

/// How a recap announces itself, in the languages subtitles come in most.
const SAID: [&str; 14] = [
    "previously on",
    "previously in",
    "last time on",
    "last week on",
    "précédemment dans",
    "was bisher geschah",
    "anteriormente en",
    "anteriormente em",
    "nelle puntate precedenti",
    "nos episódios anteriores",
    "wat voorafging",
    "tidigare i",
    "в предыдущих сериях",
    "w poprzednich odcinkach",
];

/// The recap the subtitles announce, if titles after it say where it ends.
pub fn announced(lines: &[Line], openings: &[Stretch]) -> Option<Stretch> {
    let said = |l: &&Line| {
        let text = l.text.to_lowercase();
        l.from <= WITHIN && SAID.iter().any(|s| text.contains(s))
    };
    let from = lines.iter().find(said)?.from;
    let titles = openings
        .iter()
        .find(|o| o.from > from + 5.0 && o.from <= WITHIN)?;
    Some(Stretch {
        from: (from - 1.0).max(0.0),
        to: titles.from,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::tests::music;
    use crate::sound::{Printer, RATE};

    fn print(sound: &[i16]) -> Prints {
        Prints {
            sound: Printer::default().print(sound),
            looks: Vec::new(),
        }
    }

    /// `secs` seconds of `sound`, from `from`.
    fn clip(sound: &[i16], from: f32, secs: f32) -> Vec<i16> {
        let at = (from * RATE as f32) as usize;
        sound[at..at + (secs * RATE as f32) as usize].to_vec()
    }

    #[test]
    fn clips_of_the_episode_before_are_its_recap() {
        let before = music(1, 400.0);
        let own = [
            music(2, 20.0),
            clip(&before, 300.0, 4.0),
            clip(&before, 40.0, 5.0),
            clip(&before, 200.0, 4.0),
            clip(&before, 120.0, 5.0),
            music(3, 60.0),
        ]
        .concat();
        let found = recap(&print(&own), &[], &print(&before).sound, &[]).unwrap();
        assert!(
            (found.from - 20.0).abs() <= 1.0 && (found.to - 38.0).abs() <= 1.0,
            "{found:?}"
        );
    }

    #[test]
    fn a_tune_used_again_is_no_recap() {
        let before = music(1, 300.0);
        // One long cue, and two clips far apart from each other.
        for own in [
            [music(2, 20.0), clip(&before, 100.0, 20.0), music(3, 60.0)].concat(),
            [
                clip(&before, 100.0, 5.0),
                music(2, 30.0),
                clip(&before, 200.0, 5.0),
                music(3, 30.0),
                clip(&before, 50.0, 5.0),
                music(4, 30.0),
            ]
            .concat(),
        ] {
            assert_eq!(recap(&print(&own), &[], &print(&before).sound, &[]), None);
        }
    }

    #[test]
    fn a_recap_is_short_clips_from_all_over_soon_after_the_start() {
        let before = music(1, 400.0);
        let found =
            |parts: &[Vec<i16>]| recap(&print(&parts.concat()), &[], &print(&before).sound, &[]);
        let four = |at: [f32; 4], secs: f32| at.map(|from| clip(&before, from, secs)).concat();
        // Six minutes in, it is a memory and not a recap.
        assert_eq!(
            found(&[music(2, 320.0), four([300.0, 40.0, 200.0, 120.0], 5.0)]),
            None
        );
        // Half a minute each is the scene again, not clips of it.
        assert_eq!(
            found(&[music(2, 10.0), four([300.0, 40.0, 200.0, 120.0], 30.0)]),
            None
        );
        // Four pieces of one scene are that scene, cut shorter.
        assert_eq!(
            found(&[music(2, 20.0), four([100.0, 107.0, 114.0, 121.0], 4.0)]),
            None
        );
    }

    #[test]
    fn clips_with_the_story_between_them_are_no_recap() {
        // Someone remembers, four times, twelve seconds apart.
        let before = music(1, 400.0);
        let own: Vec<i16> = [300.0, 40.0, 200.0, 120.0]
            .iter()
            .enumerate()
            .flat_map(|(i, &from)| {
                let mut part = music(10 + i as u64, 12.0);
                part.extend(clip(&before, from, 5.0));
                part
            })
            .collect();
        assert_eq!(recap(&print(&own), &[], &print(&before).sound, &[]), None);
    }

    #[test]
    fn a_recap_starts_after_the_black_before_it() {
        let black = look::Look {
            bits: 0,
            told: 0,
            plain: 100,
        };
        let scene = look::Look {
            bits: 7,
            told: u64::MAX,
            plain: 10,
        };
        let looks = [
            vec![scene; 40],
            vec![black; 8],
            vec![scene; 60],
            vec![black; 4],
            vec![scene; 40],
        ]
        .concat();
        assert_eq!(black_before(&looks, 20.0), Some(12.0));
        assert_eq!(black_after(&looks, 26.0), Some(27.0));
        assert_eq!(black_before(&looks[..40], 9.0), None);
        // Black a while after the last clip is another cut's.
        assert_eq!(black_after(&looks, 20.0), None);
    }

    #[test]
    fn subtitles_say_where_it_starts_and_the_titles_where_it_ends() {
        let line = |from: f32, text: &str| Line {
            from,
            text: text.into(),
        };
        let lines = [
            line(2.0, "PREVIOUSLY ON..."),
            line(9.0, "Where is he?"),
            line(80.0, "Good morning."),
        ];
        let titles = Stretch {
            from: 41.0,
            to: 74.0,
        };
        assert_eq!(
            announced(&lines, &[titles]),
            Some(Stretch {
                from: 1.0,
                to: 41.0
            })
        );
        assert_eq!(announced(&lines, &[]), None, "nothing says where it ends");
        assert_eq!(announced(&lines[1..], &[titles]), None);
    }
}
