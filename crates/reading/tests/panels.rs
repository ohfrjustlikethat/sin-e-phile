//! Guided View on pages whose panels are known (E7): those of the fixture set, labelled by hand, and pages drawn here
//! as a manga is laid out. What it got right is written down, so that a change that costs any of it is seen.

use image::{DynamicImage, Rgb, RgbImage};
use sinephile_reading::panels::{find, Panel};

type Box4 = [f32; 4];

fn overlap(a: &Box4, b: &Box4) -> f32 {
    let (w, h) = (
        a[2].min(b[2]) - a[0].max(b[0]),
        a[3].min(b[3]) - a[1].max(b[1]),
    );
    let both = w.max(0.0) * h.max(0.0);
    let area = |r: &Box4| (r[2] - r[0]) * (r[3] - r[1]);
    both / (area(a) + area(b) - both)
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Count {
    right: usize,
    /// In doubt, and shown whole.
    whole: usize,
    wrong: usize,
}

impl Count {
    /// Right is every panel and no other, in the order they are read.
    fn add(&mut self, found: &[Panel], want: &[Box4]) {
        let got: Vec<Box4> = found
            .iter()
            .map(|p| [p.x, p.y, p.x + p.width, p.y + p.height].map(|v| v * 100.0))
            .collect();
        let whole = found == [Panel::PAGE];
        if want.len() == got.len() && want.iter().zip(&got).all(|(a, b)| overlap(a, b) >= 0.7)
            || whole && want.len() == 1
        {
            self.right += 1;
        } else if whole {
            self.whole += 1;
        } else {
            self.wrong += 1;
        }
    }
}

#[test]
fn the_pages_of_the_fixture_set() {
    let folder = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/reading/panels"
    ));
    let labels = std::fs::read(folder.join("labels.json")).unwrap();
    let labels: serde_json::Value = serde_json::from_slice(&labels).unwrap();
    let mut modern = Count::default();
    let mut newspaper = Count::default();
    for page in labels.as_array().unwrap() {
        let bytes = std::fs::read(folder.join(page["page"].as_str().unwrap())).unwrap();
        let want: Vec<Box4> = serde_json::from_value(page["panels"].clone()).unwrap();
        let found = find(&image::load_from_memory(&bytes).unwrap(), false);
        if page["series"] == "modern" {
            modern.add(&found, &want);
        } else {
            newspaper.add(&found, &want);
        }
    }
    // The full pages: 22 and 1 (docs/eval-results.md). A strip of 1908, whose panels touch, is beyond it.
    let count = |right, whole, wrong| Count {
        right,
        whole,
        wrong,
    };
    assert_eq!(modern, count(23, 0, 2));
    assert_eq!(newspaper, count(1, 0, 4));
}

/// A number that is the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, from: i32, to: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        from + (self.0 % (to - from + 1) as u64) as i32
    }
}

const WIDE: i32 = 900;
const HIGH: i32 = 1350;
const INK: Rgb<u8> = Rgb([18, 18, 20]);

/// A page of rows, each of one to three panels, with a leaning gutter here and there, pictures of several kinds, and
/// balloons that lie across borders. Returns it with its panels from right to left.
fn drawn(dice: &mut Dice) -> (DynamicImage, Vec<Box4>) {
    let mut page = RgbImage::from_pixel(WIDE as u32, HIGH as u32, Rgb([250, 249, 246]));
    let mut panels = Vec::new();
    let gutter = dice.roll(12, 26);
    let (left, right) = (dice.roll(24, 60), WIDE - dice.roll(24, 60));
    let rows = dice.roll(2, 4);
    let mut top = dice.roll(24, 50);
    for row in 0..rows {
        let left_over = HIGH - 40 - top - (rows - row - 1) * gutter;
        let tall = if row + 1 == rows {
            left_over
        } else {
            left_over / (rows - row) + dice.roll(-50, 50)
        };
        let columns = dice.roll(1, 3);
        // Where each panel ends on the left, at its top and at its foot: a gutter may lean.
        let mut edge = (right, right);
        for column in 0..columns {
            let end = if column + 1 == columns {
                (left, left)
            } else {
                let at = edge.0 - (edge.0 - left) / (columns - column) + dice.roll(-30, 30);
                let lean = if dice.roll(0, 2) == 0 {
                    dice.roll(-40, 40)
                } else {
                    0
                };
                (at + lean, at - lean)
            };
            panel(&mut page, dice, (end, edge), (top, top + tall));
            let part = |x: i32, y: i32| {
                (
                    x as f32 * 100.0 / WIDE as f32,
                    y as f32 * 100.0 / HIGH as f32,
                )
            };
            let (x0, y0) = part(end.0.min(end.1), top);
            let (x1, y1) = part(edge.0.max(edge.1), top + tall);
            panels.push([x0, y0, x1, y1]);
            edge = (end.0 - gutter, end.1 - gutter);
        }
        top += tall + gutter;
    }
    for _ in 0..dice.roll(1, 4) {
        balloon(&mut page, dice);
    }
    (DynamicImage::ImageRgb8(page), panels)
}

/// One panel, between two sides given at its top and its foot, with a border and something in it.
fn panel(
    page: &mut RgbImage,
    dice: &mut Dice,
    sides: ((i32, i32), (i32, i32)),
    (top, foot): (i32, i32),
) {
    let kind = dice.roll(0, 3);
    let (step, dark) = (dice.roll(5, 14), dice.roll(40, 200));
    let middle = (dice.roll(200, 700), (top + foot) / 2, dice.roll(40, 160));
    for y in top..foot {
        let along = |(a, b): (i32, i32)| a + (b - a) * (y - top) / (foot - top).max(1);
        let (from, to) = (along(sides.0), along(sides.1));
        for x in from..to {
            let border = x - from < 4 || to - x <= 4 || y - top < 4 || foot - y <= 4;
            let inside = (x - middle.0).pow(2) + (y - middle.1).pow(2) < middle.2.pow(2);
            let ink = match kind {
                _ if border => 18,
                _ if inside => 235 - dark / 2,
                // Speed lines, a screen of dots, a sky that pales, and an empty room.
                0 => {
                    if (x + 2 * y) % step < 2 {
                        30
                    } else {
                        246
                    }
                }
                1 => {
                    if x % 6 < 3 && y % 6 < 3 {
                        60
                    } else {
                        225
                    }
                }
                2 => 90 + (y - top) * 150 / (foot - top).max(1),
                _ => 246,
            };
            page.put_pixel(x as u32, y as u32, Rgb([ink as u8; 3]));
        }
    }
}

fn balloon(page: &mut RgbImage, dice: &mut Dice) {
    let (at_x, at_y) = (dice.roll(120, WIDE - 120), dice.roll(120, HIGH - 120));
    let (wide, high) = (dice.roll(40, 85) as f32, dice.roll(35, 70) as f32);
    for y in at_y - high as i32..=at_y + high as i32 {
        for x in at_x - wide as i32..=at_x + wide as i32 {
            let far = ((x - at_x) as f32 / wide).powi(2) + ((y - at_y) as f32 / high).powi(2);
            if far <= 1.0 {
                let words = (y - at_y).abs() < 30 && (y - at_y).rem_euclid(14) < 6 && far < 0.5;
                let ink = if far > 0.9 || words && x % 9 < 6 {
                    INK
                } else {
                    Rgb([255; 3])
                };
                page.put_pixel(x as u32, y as u32, ink);
            }
        }
    }
}

#[test]
fn pages_laid_out_as_a_manga_is() {
    let mut dice = Dice(0x5EED_0026);
    let pages: Vec<_> = (0..60).map(|_| drawn(&mut dice)).collect();
    let found = std::thread::scope(|s| {
        let some = pages
            .chunks(8)
            .map(|pages| s.spawn(|| pages.iter().map(|(p, _)| find(p, true)).collect::<Vec<_>>()));
        let all: Vec<_> = some.collect();
        all.into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect::<Vec<_>>()
    });
    let mut count = Count::default();
    for (found, (_, panels)) in found.iter().zip(&pages) {
        count.add(found, panels);
    }
    // Of the six it gets wrong, five have a leaning gutter with a balloon or a screen of dots against it.
    assert!(count.right >= 52 && count.wrong <= 6, "{count:?}");
}

#[test]
fn only_the_direction_along_a_row_differs() {
    let mut dice = Dice(7);
    // The first page with two panels side by side at its top.
    let page = loop {
        let (page, panels) = drawn(&mut dice);
        if panels.len() > 2
            && (panels[0][1] - panels[1][1]).abs() < 1.0
            && find(&page, true).len() == panels.len()
        {
            break page;
        }
    };
    let (theirs, ours) = (find(&page, true), find(&page, false));
    assert_eq!(theirs.len(), ours.len());
    assert!(theirs[0].x > theirs[1].x && ours[0].x < ours[1].x);
}

#[test]
fn a_page_with_no_panels_is_shown_whole() {
    let mut dice = Dice(3);
    let sky = RgbImage::from_fn(700, 1000, |x, y| {
        Rgb([
            (120 + x / 9) as u8,
            (90 + y / 12) as u8,
            (150 + dice.roll(0, 9)) as u8,
        ])
    });
    assert_eq!(find(&DynamicImage::ImageRgb8(sky), false), [Panel::PAGE]);
    let empty = RgbImage::from_pixel(700, 1000, Rgb([255; 3]));
    assert_eq!(find(&DynamicImage::ImageRgb8(empty), true), [Panel::PAGE]);
    // A strip is scrolled, not stepped through.
    let strip = RgbImage::from_pixel(400, 4000, Rgb([255; 3]));
    assert_eq!(find(&DynamicImage::ImageRgb8(strip), false), [Panel::PAGE]);
}
