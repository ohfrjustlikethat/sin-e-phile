//! Guided View: the panels of a page, in the order they are read.
//!
//! Panels are told apart by the gutter between them: a band of the paper's colour, straight but not always level, that
//! runs from one side to the other of what it divides, with the edge of a panel along it on both sides. A page is
//! divided by its clearest gutter, and each part again, until nothing divides it. That gives rows before columns,
//! which is also how a page is read; only the direction along a row differs.
//!
//! A page whose panels cannot be told apart for certain is shown whole. That is always right, where a wrong panel
//! never is.

use image::imageops::FilterType;

/// A panel, in parts of the page's width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Panel {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Panel {
    pub const PAGE: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };
}

/// Pages are looked at this wide.
const WIDE: u32 = 800;
/// How near a colour is to the paper's to be paper: for a scan, and for a page drawn on a screen, whose pale skies are
/// not paper.
const NEAR: [u8; 2] = [52, 14];
/// How much of a gutter's length must have a panel's edge along it, on average of its two sides, and on each.
const EDGED: f32 = 0.55;
const EITHER: f32 = 0.15;
/// Below this, something that is nearly a gutter leaves the page in doubt.
const DOUBT: f32 = 0.45;
/// How much of a gutter is paper: a balloon may lie across it.
const CLEAR: f32 = 0.72;
/// The widest gutter, in parts of the page's height.
const WIDEST: f32 = 0.05;
/// The steepest: a fall of this much for each step along.
const STEEP: f32 = 0.2;
/// How unlike the paper a drawn border is.
const WALL: u8 = 140;
/// On a page that is not black at its edges, a black line narrower than this is a panel's own border and no gutter.
const INK: usize = 6;
/// Lines of paper this near one another are the gaps of a screen of dots, or of hatching, when there are several.
const SCREEN: usize = 24;
const MESH: u32 = 4;
/// How far in from its ends a gutter is looked at for a border across it, in parts of the page's width.
const ENDS: f32 = 0.012;
/// The thinnest panel, in parts of the page's width, and the smallest, in parts of its area.
const THIN: f32 = 0.06;
const SMALL: f32 = 0.012;

/// The panels of a page, or the page itself when they are not certain. `rtl` for one read from right to left.
pub fn find(page: &image::DynamicImage, rtl: bool) -> Vec<Panel> {
    let (w, h) = (page.width().max(1), page.height().max(1));
    // A strip for scrolling is not laid out in panels to step through.
    if h > w * 3 || w > h * 3 {
        return vec![Panel::PAGE];
    }
    let small = page
        .resize_exact(WIDE, (WIDE * h / w).max(1), FilterType::Triangle)
        .to_rgb8();
    // The paper is most often white, sometimes black or toned: whichever divides the page best.
    let mut best: Option<Found> = None;
    for (paper, near) in papers(&small)
        .into_iter()
        .flat_map(|p| NEAR.map(|near| (p, near)))
    {
        let found = divide(&Page::new(&small, paper, near), rtl);
        if best.as_ref().is_none_or(|b| found.better_than(b)) {
            best = Some(found);
        }
    }
    match best {
        Some(found) if found.sure && found.panels.len() > 1 => found.panels,
        _ => vec![Panel::PAGE],
    }
}

struct Found {
    panels: Vec<Panel>,
    sure: bool,
    /// The sum of what each gutter scored.
    score: f32,
}

impl Found {
    fn better_than(&self, other: &Self) -> bool {
        (self.sure, self.score) > (other.sure, other.score)
    }
}

/// What is along the page's four edges, a pixel in from them.
fn rim(page: &image::RgbImage) -> impl Iterator<Item = [u8; 3]> + '_ {
    let (w, h) = page.dimensions();
    (0..w)
        .flat_map(move |x| [(x, 1), (x, h.saturating_sub(2))])
        .chain((0..h).flat_map(move |y| [(1, y), (w.saturating_sub(2), y)]))
        .map(move |(x, y)| page.get_pixel(x.min(w - 1), y.min(h - 1)).0)
}

/// Colours the gutters could be: white, black, and what most of the page's edge is.
fn papers(page: &image::RgbImage) -> Vec<[u8; 3]> {
    let mut counts = std::collections::HashMap::<[u8; 3], u32>::new();
    for p in rim(page) {
        *counts.entry(p.map(|c| c / 16)).or_default() += 1;
    }
    let mut found = vec![[255, 255, 255], [0, 0, 0]];
    if let Some((most, _)) = counts.into_iter().max_by_key(|(_, n)| *n) {
        let toned = most.map(|c| c * 16 + 8);
        if toned.iter().any(|c| (24..232).contains(c)) {
            found.push(toned);
        }
    }
    found
}

/// The page as what is paper and what is not, with the edges between them. Everything is kept twice: once by columns,
/// for looking along level gutters, and once by rows, for upright ones. `[off][along]` is then always `along * most + off`,
/// so that a line and the ones beside it lie next to one another.
struct Page {
    w: usize,
    h: usize,
    /// The narrowest a gutter can be, in lines.
    least: usize,
    level: Edges,
    upright: Edges,
}

/// Each 1 or 0, to be counted.
struct Edges {
    paper: Vec<u8>,
    /// As unlike paper as a drawn border is.
    wall: Vec<u8>,
    /// Paper with something just before it, and just after it, or beside such paper: a line drawn by hand is off by a
    /// little here and there.
    before: Vec<u8>,
    after: Vec<u8>,
}

impl Edges {
    fn new(paper: Vec<u8>, wall: Vec<u8>, most: usize) -> Self {
        let mut edges = [vec![0; paper.len()], vec![0; paper.len()]];
        for (row, line) in paper.chunks(most).enumerate() {
            for (edge, back) in edges.iter_mut().zip([true, false]) {
                let near = |i: usize| {
                    line[i] == 1
                        && (1..=2).any(|n| {
                            if back {
                                i >= n && line[i - n] == 0
                            } else {
                                i + n < most && line[i + n] == 0
                            }
                        })
                };
                let out = &mut edge[row * most..][..line.len()];
                for i in (0..line.len()).filter(|i| near(*i)) {
                    out[i.saturating_sub(1)..(i + 2).min(most)].fill(1);
                }
            }
        }
        let [before, after] = edges;
        Self {
            paper,
            wall,
            before,
            after,
        }
    }
}

impl Page {
    fn new(page: &image::RgbImage, paper: [u8; 3], near: u8) -> Self {
        let (w, h) = (page.width() as usize, page.height() as usize);
        let dark = paper.iter().all(|c| *c < 64);
        let edge: Vec<_> = rim(page).collect();
        let black = edge.iter().filter(|p| p.iter().all(|c| *c < 64)).count();
        let least = if dark && black * 2 < edge.len() {
            INK
        } else {
            1
        };
        let unlike: Vec<u8> = page
            .pixels()
            .map(|p| {
                p.0.iter()
                    .zip(paper)
                    .map(|(a, b)| a.abs_diff(b))
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let rows: Vec<u8> = unlike.iter().map(|d| u8::from(*d < near)).collect();
        let walls: Vec<u8> = unlike.iter().map(|d| u8::from(*d >= WALL)).collect();
        let by_columns = |rows: &[u8]| {
            (0..w * h)
                .map(|i| rows[(i % h) * w + i / h])
                .collect::<Vec<u8>>()
        };
        Self {
            w,
            h,
            least,
            level: Edges::new(by_columns(&rows), by_columns(&walls), h),
            upright: Edges::new(rows, walls, w),
        }
    }

    fn is_paper(&self, x: usize, y: usize) -> bool {
        self.upright.paper[y * self.w + x] == 1
    }
}

/// A part of the page between four straight lines. Each is given by where it is at the two edges of the page.
#[derive(Clone, Copy, Debug)]
struct Part {
    top: Line,
    bottom: Line,
    left: Line,
    right: Line,
}

/// Where something is at the start and at the end of the page: a height for a level line, a distance from the left for
/// an upright one.
#[derive(Clone, Copy, Debug)]
struct Line(f32, f32);

impl Line {
    fn at(self, along: f32) -> f32 {
        self.0 + (self.1 - self.0) * along
    }
}

struct Cut {
    level: bool,
    /// The gutter's two sides.
    from: Line,
    to: Line,
    score: f32,
}

fn divide(page: &Page, rtl: bool) -> Found {
    let whole = Part {
        top: Line(0.0, 0.0),
        bottom: Line(page.h as f32, page.h as f32),
        left: Line(0.0, 0.0),
        right: Line(page.w as f32, page.w as f32),
    };
    let mut found = Found {
        panels: Vec::new(),
        sure: true,
        score: 0.0,
    };
    part(page, whole, rtl, 0, &mut found);
    found
}

fn part(page: &Page, region: Part, rtl: bool, deep: u8, found: &mut Found) {
    let Some(((x0, y0, x1, y1), region)) = trimmed(page, region) else {
        return;
    };
    let (w, h) = (x1 - x0, y1 - y0);
    if w < THIN * page.w as f32
        || h < THIN * page.w as f32
        || w * h < SMALL * (page.w * page.h) as f32
    {
        return;
    }
    let cut = [true, false]
        .into_iter()
        .filter_map(|level| gutter(page, region, (x0, y0, x1, y1), level))
        .fold(None::<Cut>, |best, cut| match best {
            // Rows first, when both would do.
            Some(b) if b.score + if b.level { 0.12 } else { 0.0 } >= cut.score => Some(b),
            _ => Some(cut),
        });
    match cut.filter(|_| deep < 12) {
        Some(cut) if cut.score >= EDGED => {
            found.score += cut.score;
            let (first, second) = if cut.level {
                (
                    Part {
                        bottom: cut.from,
                        ..region
                    },
                    Part {
                        top: cut.to,
                        ..region
                    },
                )
            } else {
                (
                    Part {
                        right: cut.from,
                        ..region
                    },
                    Part {
                        left: cut.to,
                        ..region
                    },
                )
            };
            let (first, second) = if !cut.level && rtl {
                (second, first)
            } else {
                (first, second)
            };
            part(page, first, rtl, deep + 1, found);
            part(page, second, rtl, deep + 1, found);
        }
        cut => {
            if cut.is_some_and(|c| c.score >= DOUBT) {
                found.sure = false;
            }
            let (pw, ph) = (page.w as f32, page.h as f32);
            found.panels.push(Panel {
                x: x0 / pw,
                y: y0 / ph,
                width: w / pw,
                height: h / ph,
            });
        }
    }
}

/// A part with the paper around it left off, and the box around it. `None` when it is all paper.
fn trimmed(page: &Page, mut region: Part) -> Option<((f32, f32, f32, f32), Part)> {
    let inside = |x: usize, y: usize| {
        let (ax, ay) = (
            (x as f32 + 0.5) / page.w as f32,
            (y as f32 + 0.5) / page.h as f32,
        );
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        fy > region.top.at(ax)
            && fy < region.bottom.at(ax)
            && fx > region.left.at(ay)
            && fx < region.right.at(ay)
    };
    let (mut across, mut down) = (vec![0u32; page.w], vec![0u32; page.h]);
    for (y, down) in down.iter_mut().enumerate() {
        for (x, across) in across.iter_mut().enumerate() {
            if !page.is_paper(x, y) && inside(x, y) {
                *across += 1;
                *down += 1;
            }
        }
    }
    // A speck is not where a panel begins.
    let ends = |counts: &[u32]| {
        Some((
            counts.iter().position(|n| *n > 3)?,
            counts.iter().rposition(|n| *n > 3)? + 1,
        ))
    };
    let ((x0, x1), (y0, y1)) = (ends(&across)?, ends(&down)?);
    let (x0, y0, x1, y1) = (x0 as f32, y0 as f32, x1 as f32, y1 as f32);
    region.top = Line(region.top.0.max(y0), region.top.1.max(y0));
    region.bottom = Line(region.bottom.0.min(y1), region.bottom.1.min(y1));
    region.left = Line(region.left.0.max(x0), region.left.1.max(x0));
    region.right = Line(region.right.0.min(x1), region.right.1.min(x1));
    Some(((x0, y0, x1, y1), region))
}

/// The clearest gutter across a part, level or upright.
fn gutter(
    page: &Page,
    region: Part,
    (x0, y0, x1, y1): (f32, f32, f32, f32),
    level: bool,
) -> Option<Cut> {
    // Both kinds are looked for alike: `along` the gutter, and `off` it, which is how far down or across it lies.
    let (edges, long, most) = if level {
        (&page.level, page.w, page.h)
    } else {
        (&page.upright, page.h, page.w)
    };
    let (off_from, off_to, along_from, along_to) = if level {
        (y0, y1, x0, x1)
    } else {
        (x0, x1, y0, y1)
    };
    let (near, far, low, high) = if level {
        (region.left, region.right, region.top, region.bottom)
    } else {
        (region.top, region.bottom, region.left, region.right)
    };
    let length = along_to - along_from;
    let middle = (along_from + along_to) / 2.0;
    let margin = THIN * page.w as f32 * 0.6;
    let first = off_from.max(low.at(middle / long as f32) + margin) as usize;
    let count = (off_to.min(high.at(middle / long as f32) - margin) as usize).checked_sub(first)?;
    let widest = (WIDEST * page.h as f32) as usize;

    // For each place along, the lines that are inside the part there.
    let places: Vec<(usize, usize, usize)> = (along_from as usize..along_to as usize)
        .step_by(2)
        .map(|a| {
            let inside = |off: usize| {
                let off = off as f32 / most as f32;
                a as f32 >= near.at(off) && (a as f32) < far.at(off)
            };
            let from = (0..most).find(|off| inside(*off)).unwrap_or(most);
            let to = (from..most)
                .rev()
                .find(|off| inside(*off))
                .map_or(from, |off| off + 1);
            (a, from, to)
        })
        .collect();

    // A gutter is open at both its ends. What only looks like one, inside a panel, ends at the panel's own border.
    let open_at = |i: usize, j: usize, fall: f32| {
        let paper = |a: usize, line: usize| {
            let off = (first + line) as i32 + ((a as f32 - middle) * fall).round() as i32;
            (0..most as i32).contains(&off) && {
                let part_of = off as f32 / most as f32;
                let outside = (a as f32) < near.at(part_of) || a as f32 >= far.at(part_of);
                outside || edges.wall[a * most + off as usize] == 0
            }
        };
        // The very edge of a page is often the edge of its scan.
        let rim = long / 100;
        let crossed = |a: usize| a >= rim && a + rim < long && !(i..=j).any(|line| paper(a, line));
        let end = (ENDS * page.w as f32) as usize;
        let (from, to) = (along_from as usize, along_to as usize);
        !(from..(from + end).min(to)).any(crossed)
            && !(to.saturating_sub(end).max(from)..to).any(crossed)
    };

    let steps = ((STEEP * length) / 2.0) as i32;
    let mut best: Option<Cut> = None;
    let mut sums = [
        vec![0u16; count],
        vec![0u16; count],
        vec![0u16; count],
        vec![0u16; count],
    ];
    let mut whole = vec![false; count];
    let mut runs = vec![0u32; count + 1];
    // The most level first: most gutters are, and what is found early saves looking at what cannot be better.
    for step in (0..=steps * 2).map(|n| if n % 2 == 0 { n / 2 } else { -(n + 1) / 2 }) {
        let fall = step as f32 * 2.0 / length;
        sums.iter_mut().for_each(|s| s.fill(0));
        for (a, from, to) in &places {
            let shift = first as i32 + ((*a as f32 - middle) * fall).round() as i32;
            // The lines, by their number, that are inside here.
            let (i, j) = (
                (*from as i32 - shift).max(0) as usize,
                (*to as i32 - shift).clamp(0, count as i32) as usize,
            );
            if i >= j {
                continue;
            }
            let at = (a * most) as i32 + shift;
            let here = (at + i as i32) as usize..(at + j as i32) as usize;
            let [n, clear, before, after] = &mut sums;
            for (sum, from) in [
                (clear, &edges.paper),
                (before, &edges.before),
                (after, &edges.after),
            ] {
                for (sum, one) in sum[i..j].iter_mut().zip(&from[here.clone()]) {
                    *sum += u16::from(*one);
                }
            }
            n[i..j].iter_mut().for_each(|n| *n += 1);
        }
        let [n, clear, before, after] = &sums;
        let part = |of: &[u16], i: usize| f32::from(of[i]) / f32::from(n[i].max(1));
        for i in 0..count {
            // It must run most of the way across.
            whole[i] = f32::from(n[i]) * 2.0 >= length * 0.5 && part(clear, i) >= CLEAR;
            let begins = whole[i] && (i == 0 || !whole[i - 1]);
            runs[i + 1] = runs[i] + u32::from(begins);
        }
        let screened = |i: usize, j: usize| {
            runs[(j + SCREEN).min(count)] - runs[i.saturating_sub(SCREEN)] > MESH
        };
        // Of equals, the more level.
        let lean = step.unsigned_abs() as f32 * 0.0004;
        // No gutter at this fall is better than its best two sides together.
        let sides = (0..count).filter(|j| whole[*j]);
        let most_after = sides.map(|j| part(after, j)).fold(0.0, f32::max);
        for i in (0..count).filter(|i| whole[*i]) {
            let start = part(before, i);
            let bound = |end: f32| (start + end) / 2.0 - lean;
            let could = |b: &Option<Cut>, end| b.as_ref().is_none_or(|b| bound(end) > b.score);
            if start < EITHER || !could(&best, most_after) {
                continue;
            }
            for j in (i..(i + widest).min(count)).take_while(|j| whole[*j]) {
                let end = part(after, j);
                let wide = j + 1 - i >= page.least;
                if wide
                    && end >= EITHER
                    && could(&best, end)
                    && !screened(i, j)
                    && open_at(i, j, fall)
                {
                    let line = |i: usize| {
                        let base = (first + i) as f32;
                        Line(base - middle * fall, base + (long as f32 - middle) * fall)
                    };
                    best = Some(Cut {
                        level,
                        from: line(i),
                        to: line(j + 1),
                        score: bound(end),
                    });
                }
            }
        }
    }
    best
}
