//! Finding faces: the picture made ready for YuNet, and its answer read back.
//!
//! YuNet looks at a square of [`SIDE`] pixels in three grids at once, one cell every 8, 16 and 32 pixels, so a small
//! face and a close-up are each found by the grid that suits them. Every cell says how sure it is of a face, where the
//! face's box is relative to the cell, and where the eyes, nose and mouth corners are. Neighbouring cells find the same
//! face, so [`without_repeats`] keeps the surest of each overlapping group (non-maximum suppression).

use image::RgbImage;

use crate::FaceError;

/// The square the detector looks at. A frame is shrunk to fit it, never stretched, and the rest is black.
pub const SIDE: usize = 640;

/// The three grids' cell sizes, in the square's pixels.
pub const STRIDES: [usize; 3] = [8, 16, 32];

/// How sure the detector must be. OpenCV's own demonstration asks 0.9; film faces are turned, lit from one side and
/// small, and a false face is harmless here (it matches no one), so this is lower.
pub const SURE: f32 = 0.6;

/// Two boxes overlapping more than this are one face.
const SAME: f32 = 0.3;

/// A face: its box and the five landmarks the recogniser is aligned by (the person's right eye, left eye, nose, right
/// and left mouth corners), in the pixels of whatever it was last scaled to.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub landmarks: [(f32, f32); 5],
    pub sure: f32,
}

impl Found {
    pub fn area(&self) -> f32 {
        self.width * self.height
    }

    pub fn scale(&mut self, by: f32) {
        self.x *= by;
        self.y *= by;
        self.width *= by;
        self.height *= by;
        for (x, y) in &mut self.landmarks {
            *x *= by;
            *y *= by;
        }
    }

    /// The share of the two boxes together that both cover.
    fn overlap(&self, other: &Found) -> f32 {
        let w = (self.x + self.width).min(other.x + other.width) - self.x.max(other.x);
        let h = (self.y + self.height).min(other.y + other.height) - self.y.max(other.y);
        if w <= 0.0 || h <= 0.0 {
            return 0.0;
        }
        let both = w * h;
        both / (self.area() + other.area() - both)
    }
}

/// The picture shrunk to fit the square (each square pixel the average of the picture's pixels under it), blue, green
/// and red planes one after another, 0 to 255, as the model was taught; and the scale it was shrunk by.
pub fn input_from(picture: &RgbImage) -> (Vec<f32>, f32) {
    let (w, h) = (picture.width() as usize, picture.height() as usize);
    let mut planes = vec![0.0_f32; 3 * SIDE * SIDE];
    if w == 0 || h == 0 {
        return (planes, 1.0);
    }
    let scale = SIDE as f32 / w.max(h) as f32;
    let (to_w, to_h) = (
        ((w as f32 * scale) as usize).clamp(1, SIDE),
        ((h as f32 * scale) as usize).clamp(1, SIDE),
    );
    let raw = picture.as_raw();
    // The picture's columns and rows each square pixel covers: at least one, so a small picture is enlarged by repeats.
    let span = |i: usize, to: usize, of: usize| {
        let from = i * of / to;
        (from, ((i + 1) * of / to).max(from + 1).min(of))
    };
    let columns: Vec<(usize, usize)> = (0..to_w).map(|x| span(x, to_w, w)).collect();
    for y in 0..to_h {
        let (y0, y1) = span(y, to_h, h);
        for (x, &(x0, x1)) in columns.iter().enumerate() {
            let mut sum = [0_u32; 3];
            for row in y0..y1 {
                let across = &raw[(row * w + x0) * 3..(row * w + x1) * 3];
                for p in across.as_chunks::<3>().0 {
                    sum[0] += u32::from(p[0]);
                    sum[1] += u32::from(p[1]);
                    sum[2] += u32::from(p[2]);
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as f32;
            let at = y * SIDE + x;
            planes[at] = sum[2] as f32 / n;
            planes[SIDE * SIDE + at] = sum[1] as f32 / n;
            planes[2 * SIDE * SIDE + at] = sum[0] as f32 / n;
        }
    }
    (planes, scale)
}

/// One of the detector's three grids, as it answers.
pub struct Grid<'a> {
    pub stride: usize,
    /// How face-like each cell is, and how sure it is that something is there.
    pub cls: &'a [f32],
    pub obj: &'a [f32],
    /// Four numbers a cell: the box's centre from the cell, and its size as a logarithm, all in strides.
    pub bbox: &'a [f32],
    /// Ten numbers a cell: the five landmarks from the cell, in strides.
    pub kps: &'a [f32],
}

/// The faces one grid is sure of, in the square's pixels.
pub fn decode(grid: &Grid) -> Result<Vec<Found>, FaceError> {
    let cells = SIDE / grid.stride;
    let n = cells * cells;
    if grid.cls.len() != n
        || grid.obj.len() != n
        || grid.bbox.len() != 4 * n
        || grid.kps.len() != 10 * n
    {
        return Err(FaceError::Inference(format!(
            "the detector's grid of {} has the wrong shape",
            grid.stride
        )));
    }
    let stride = grid.stride as f32;
    let mut out = Vec::new();
    for i in 0..n {
        let sure = (grid.cls[i].clamp(0.0, 1.0) * grid.obj[i].clamp(0.0, 1.0)).sqrt();
        if sure < SURE {
            continue;
        }
        let (col, row) = ((i % cells) as f32, (i / cells) as f32);
        let b = &grid.bbox[4 * i..4 * i + 4];
        let (width, height) = (b[2].exp() * stride, b[3].exp() * stride);
        let k = &grid.kps[10 * i..10 * i + 10];
        let mut landmarks = [(0.0, 0.0); 5];
        for (j, l) in landmarks.iter_mut().enumerate() {
            *l = ((k[2 * j] + col) * stride, (k[2 * j + 1] + row) * stride);
        }
        out.push(Found {
            x: (col + b[0]) * stride - width / 2.0,
            y: (row + b[1]) * stride - height / 2.0,
            width,
            height,
            landmarks,
            sure,
        });
    }
    Ok(out)
}

/// The surest of each group of boxes that overlap: one per face.
pub fn without_repeats(mut found: Vec<Found>) -> Vec<Found> {
    found.sort_by(|a, b| b.sure.total_cmp(&a.sure));
    let mut kept: Vec<Found> = Vec::new();
    for f in found {
        if kept.iter().all(|k| k.overlap(&f) <= SAME) {
            kept.push(f);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, side: f32, sure: f32) -> Found {
        Found {
            x,
            y,
            width: side,
            height: side,
            landmarks: [(x, y); 5],
            sure,
        }
    }

    #[test]
    fn a_wide_frame_fits_the_square_without_stretching() {
        let mut picture = RgbImage::from_pixel(1280, 720, image::Rgb([10, 20, 30]));
        picture.put_pixel(0, 0, image::Rgb([10, 20, 30]));
        let (input, scale) = input_from(&picture);
        assert_eq!(scale, 0.5);
        assert_eq!(input.len(), 3 * SIDE * SIDE);
        // Blue first, then green, then red.
        assert_eq!(
            (input[0], input[SIDE * SIDE], input[2 * SIDE * SIDE]),
            (30.0, 20.0, 10.0)
        );
        // 720 halves to 360 rows; the rest of the square is black.
        assert_eq!(input[359 * SIDE], 30.0);
        assert_eq!(input[360 * SIDE], 0.0);
    }

    #[test]
    fn shrinking_averages_rather_than_skipping() {
        let picture = RgbImage::from_fn(1280, 1280, |x, _| {
            image::Rgb(if x % 2 == 0 { [0; 3] } else { [200; 3] })
        });
        let (input, _) = input_from(&picture);
        assert_eq!(
            input[0], 100.0,
            "a stripe one pixel wide is half of each square pixel"
        );
    }

    #[test]
    fn a_cell_s_answer_becomes_a_box_in_the_square() {
        let cells = SIDE / 32;
        let n = cells * cells;
        let (mut cls, mut obj) = (vec![0.0; n], vec![0.0; n]);
        let (mut bbox, mut kps) = (vec![0.0; 4 * n], vec![0.0; 10 * n]);
        // Column 3, row 2: centred half a cell on, twice a cell wide and high.
        let i = 2 * cells + 3;
        cls[i] = 0.81;
        obj[i] = 1.0;
        bbox[4 * i..4 * i + 4].copy_from_slice(&[0.5, 0.5, 2.0_f32.ln(), 2.0_f32.ln()]);
        kps[10 * i] = 1.0;
        let found = decode(&Grid {
            stride: 32,
            cls: &cls,
            obj: &obj,
            bbox: &bbox,
            kps: &kps,
        })
        .expect("decode");
        assert_eq!(found.len(), 1);
        let f = &found[0];
        assert!((f.sure - 0.9).abs() < 1e-6);
        assert!(
            (f.x - (3.5 * 32.0 - 32.0)).abs() < 1e-3 && (f.y - (2.5 * 32.0 - 32.0)).abs() < 1e-3
        );
        assert!((f.width - 64.0).abs() < 1e-3);
        assert_eq!(f.landmarks[0], (4.0 * 32.0, 2.0 * 32.0));
    }

    #[test]
    fn a_grid_of_the_wrong_shape_is_an_error_not_a_panic() {
        let short = Grid {
            stride: 32,
            cls: &[1.0],
            obj: &[1.0],
            bbox: &[0.0; 4],
            kps: &[0.0; 10],
        };
        assert!(decode(&short).is_err());
    }

    #[test]
    fn one_face_found_twice_is_one_face_and_two_people_are_two() {
        let kept = without_repeats(vec![
            at(100.0, 100.0, 50.0, 0.7),
            at(104.0, 102.0, 50.0, 0.95),
            at(300.0, 100.0, 50.0, 0.8),
        ]);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].sure, 0.95, "the surest of the pair is kept");
        assert_eq!(kept[1].x, 300.0);
    }
}
