//! The openings of real series against what a person saw (Phase 24 E1): `eval intros <folder> [set]`.
//!
//! `fixtures/intros/labels.tsv` says where each episode's opening starts and ends, written by eye from its pictures; the
//! folder is the evaluator's own, with the first ten minutes or more of each as `<series>/<episode>.mp4`. Nothing of the
//! series is in the repository. What is read of them is kept in `<folder>/prints`, so a second run takes seconds.
//!
//! **What counts.** A button is right when both its edges are within two seconds of the label's. One that lands in the
//! story (late), or that is there when nothing should be, is the fault that matters; landing early shows a few seconds
//! more of the titles, and so does a button that comes up late; and no button at all is allowed, always (E4). The last
//! line but one counts the buttons that skip some of the programme.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use sinephile_binge::evidence::{Evidence, Ffmpeg};
use sinephile_binge::read::start_of;
use sinephile_binge::shelf::{Kept, Shelf};
use sinephile_segments::read::Part;
use sinephile_segments::season::openings;
use sinephile_segments::{Prints, Stretch};

use crate::error::EvalError;

const LABELS: &str = "fixtures/intros/labels.tsv";
/// E1's own number.
const NEAR: f32 = 2.0;
/// Of the buttons drawn, the most that may be wrong.
const WRONG: f64 = 0.05;

/// One line: where the opening may start and may end; `None` if there is none.
struct Label {
    episode: String,
    opening: Option<[f32; 4]>,
    /// A second opening the file really has.
    also: Option<[f32; 2]>,
    /// Too short, or too unlike the others, to be owed a button.
    optional: bool,
}

#[derive(Default, Clone, Copy)]
struct Count {
    right: usize,
    silent: usize,
    missed: usize,
    late: usize,
    never: usize,
    early: usize,
    /// It comes up during the titles, or, worse, before them, over a scene that it then skips.
    start: usize,
    before: usize,
    series: usize,
    whole: usize,
    drawn: usize,
}

impl Count {
    fn wrong(&self) -> usize {
        self.late + self.never + self.early + self.start + self.before
    }

    /// Those that skip some of the programme.
    fn skips(&self) -> usize {
        self.late + self.never + self.before
    }

    fn line(&self, name: &str) -> String {
        format!(
            "{name:<8} {:>5} right, {:>3} silent rightly, {:>3} missed; wrong: {} late, {} where there is none, {} early, {} over a scene before it, {} late to start; {} of the {} series given a button have every one right",
            self.right, self.silent, self.missed, self.late, self.never, self.early, self.before, self.start, self.whole, self.drawn
        )
    }
}

type Series = BTreeMap<(String, String), Vec<Label>>;

fn labels(only: Option<&str>) -> Result<Series, EvalError> {
    let text = std::fs::read_to_string(LABELS).map_err(|source| EvalError::Io {
        path: LABELS.into(),
        source,
    })?;
    let mut out = Series::new();
    for line in text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let f: Vec<&str> = line.split('\t').collect();
        let bad = || EvalError::Missing(format!("a label in {line:?}"));
        let [set, series, episode, rest @ ..] = f.as_slice() else {
            return Err(bad());
        };
        if only.is_some_and(|o| o != *set) {
            continue;
        }
        let number = |k: usize| rest.get(k).and_then(|x| x.parse::<f32>().ok());
        let opening = match rest.first() {
            Some(&"-") => None,
            _ => match (number(0), number(1), number(2), number(3)) {
                (Some(a), Some(b), Some(c), Some(d)) => Some([a, b, c, d]),
                _ => return Err(bad()),
            },
        };
        out.entry(((*set).into(), (*series).into()))
            .or_default()
            .push(Label {
                episode: (*episode).into(),
                opening,
                also: number(5).zip(number(6)).map(|(a, b)| [a, b]),
                optional: opening.is_none() || rest.get(4) == Some(&"o"),
            });
    }
    Ok(out)
}

/// The start of an episode, as the app reads it (`sinephile_binge::read`).
fn head(evidence: &Ffmpeg, shelf: &Shelf, file: &str) -> Option<Prints> {
    shelf.get(0, file, Kept::Head).or_else(|| {
        let duration = evidence.about(file)?.duration;
        let made = evidence
            .prints(file, Part::Head(start_of(duration)), true)
            .ok()?;
        shelf.put(0, file, Kept::Head, &made);
        Some(made)
    })
}

/// How far an opening's edges are from where the label lets them be: the start, and the end, later being positive.
fn off(o: &Stretch, [a, b, c, d]: [f32; 4]) -> (f32, f32) {
    (
        (a - o.from).max(o.from - b).max(0.0),
        (o.to - d).max(0.0) - (c - o.to).max(0.0),
    )
}

pub fn run(folder: &Path, only: Option<&str>) -> Result<bool, EvalError> {
    let (evidence, shelf) = (Ffmpeg::default(), Shelf::new(folder.join("prints")));
    let mut sets: BTreeMap<String, Count> = BTreeMap::new();
    let mut absent = Vec::new();
    let all = labels(only)?;
    let file = |series: &str, episode: &str| {
        let file = folder.join(series).join(format!("{episode}.mp4"));
        file.to_string_lossy().into_owned()
    };
    // Read several at once the first time; from the shelf after that.
    let files: Vec<String> = all
        .iter()
        .flat_map(|((_, s), labels)| labels.iter().map(move |l| file(s, &l.episode)))
        .collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                let evidence = Ffmpeg::default();
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    head(&evidence, &shelf, file);
                }
            });
        }
    });
    for ((set, series), labels) in all {
        let season: Option<Vec<Prints>> = labels
            .iter()
            .map(|l| head(&evidence, &shelf, &file(&series, &l.episode)))
            .collect();
        let Some(season) = season else {
            absent.push(series);
            continue;
        };
        let count = sets.entry(set).or_default();
        let (mut said, mut wrong, mut drawn) = (Vec::new(), 0, 0);
        for (label, found) in labels.iter().zip(openings(&season)) {
            let k = &label.episode;
            if found.is_empty() {
                if label.optional {
                    count.silent += 1;
                } else {
                    count.missed += 1;
                    said.push(format!("{k} missed"));
                }
                continue;
            }
            drawn += 1;
            let at = |o: &Stretch| format!("{:.1}-{:.1}", o.from, o.to);
            let Some(wanted) = label.opening else {
                count.never += 1;
                wrong += 1;
                said.push(format!("{k} NONE THERE, {}", at(&found[0])));
                continue;
            };
            let far = |o: &Stretch| {
                let (start, end) = off(o, wanted);
                start + end.abs()
            };
            let best = found
                .iter()
                .min_by(|x, y| far(x).total_cmp(&far(y)))
                .expect("not empty");
            let known = |o: &&Stretch| {
                let mut also = label.also.iter();
                also.any(|[a, b]| o.from >= a - NEAR && o.to <= b + NEAR)
            };
            let extra = found.iter().filter(|o| *o != best && !known(o)).count();
            let (start, end) = off(best, wanted);
            let fault = if extra > 0 {
                count.never += 1;
                "ONE TOO MANY"
            } else if end > NEAR {
                count.late += 1;
                "LATE"
            } else if end < -NEAR {
                count.early += 1;
                "early"
            } else if wanted[0] - best.from > NEAR {
                count.before += 1;
                "OVER A SCENE BEFORE IT"
            } else if start > NEAR {
                count.start += 1;
                "late to start"
            } else {
                count.right += 1;
                continue;
            };
            wrong += 1;
            said.push(format!("{k} {fault} {} ({start:.1}, {end:+.1})", at(best)));
        }
        count.series += 1;
        count.drawn += usize::from(drawn > 0);
        count.whole += usize::from(drawn > 0 && wrong == 0);
        if !said.is_empty() {
            println!("{series:<12} {}", said.join("; "));
        }
    }
    println!();
    let mut all = Count::default();
    for (set, c) in &sets {
        println!("{}", c.line(set));
        all = Count {
            right: all.right + c.right,
            silent: all.silent + c.silent,
            missed: all.missed + c.missed,
            late: all.late + c.late,
            never: all.never + c.never,
            early: all.early + c.early,
            start: all.start + c.start,
            before: all.before + c.before,
            series: all.series + c.series,
            whole: all.whole + c.whole,
            drawn: all.drawn + c.drawn,
        };
    }
    if sets.len() > 1 {
        println!("{}", all.line("all"));
    }
    if !absent.is_empty() {
        println!("not in the folder: {}", absent.join(", "));
    }
    let buttons = all.right + all.wrong();
    if buttons == 0 {
        return Err(EvalError::Missing(format!(
            "episodes in {}",
            folder.display()
        )));
    }
    let share = all.wrong() as f64 / buttons as f64;
    println!(
        "\n{} of {buttons} buttons skip some of the programme, {:.1}%",
        all.skips(),
        all.skips() as f64 * 100.0 / buttons as f64
    );
    println!(
        "{} of {buttons} buttons wrong, {:.1}% (at most {:.0}%): {}",
        all.wrong(),
        share * 100.0,
        WRONG * 100.0,
        if share <= WRONG { "met" } else { "NOT MET" }
    );
    Ok(share <= WRONG)
}
