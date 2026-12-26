//! One face turned upright and cut to the size the recogniser was taught on.
//!
//! SFace saw every face with its eyes, nose and mouth corners in the same places in a 112-pixel square, so a face
//! must be put there first: turned, scaled and moved (a similarity transform), never stretched, which would change its
//! proportions. Five points give ten equations for the transform's four numbers; [`Similarity::between`] is their least
//! squares answer, which for points in a plane has a closed form.

use image::RgbImage;

/// The square the recogniser looks at.
pub const SIDE: usize = 112;

/// Where the five landmarks go in it (the template every ArcFace-style model is trained with).
const PLACES: [(f32, f32); 5] = [
    (38.2946, 51.6963),
    (73.5318, 51.5014),
    (56.0252, 71.7366),
    (41.5493, 92.3655),
    (70.7299, 92.2041),
];

/// `x' = a x - b y + tx`, `y' = b x + a y + ty`: a turn and a scale (a, b), then a move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Similarity {
    pub a: f32,
    pub b: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Similarity {
    /// The transform that brings `from` closest to `to`, by least squares. `None` if the points are all one point.
    pub fn between(from: &[(f32, f32); 5], to: &[(f32, f32); 5]) -> Option<Self> {
        let mean = |p: &[(f32, f32); 5]| {
            let (x, y) = p.iter().fold((0.0, 0.0), |(x, y), q| (x + q.0, y + q.1));
            (x / 5.0, y / 5.0)
        };
        let (fx, fy) = mean(from);
        let (tx, ty) = mean(to);
        let (mut along, mut across, mut size) = (0.0, 0.0, 0.0);
        for (f, t) in from.iter().zip(to) {
            let (x, y) = (f.0 - fx, f.1 - fy);
            let (u, v) = (t.0 - tx, t.1 - ty);
            along += x * u + y * v;
            across += x * v - y * u;
            size += x * x + y * y;
        }
        if size <= f32::EPSILON {
            return None;
        }
        let (a, b) = (along / size, across / size);
        Some(Self {
            a,
            b,
            tx: tx - (a * fx - b * fy),
            ty: ty - (b * fx + a * fy),
        })
    }

    pub fn apply(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            self.a * x - self.b * y + self.tx,
            self.b * x + self.a * y + self.ty,
        )
    }

    /// The transform back.
    pub fn back(&self) -> Self {
        let size = self.a * self.a + self.b * self.b;
        let (a, b) = (self.a / size, -self.b / size);
        Self {
            a,
            b,
            tx: -(a * self.tx - b * self.ty),
            ty: -(b * self.tx + a * self.ty),
        }
    }

    /// How many of the source's pixels one pixel of the result spans.
    fn stretch(&self) -> f32 {
        let back = self.back();
        (back.a * back.a + back.b * back.b).sqrt()
    }
}

/// The face at `landmarks`, upright in its square: red, green and blue planes, 0 to 255, as the model was taught.
///
/// A close-up is shrunk several times over, so each pixel is the average of several samples; one sample each would
/// turn fine detail into noise the recogniser reads as a different face. Outside the picture is black.
pub fn aligned(picture: &RgbImage, landmarks: &[(f32, f32); 5]) -> Vec<f32> {
    let mut planes = vec![0.0; 3 * SIDE * SIDE];
    let Some(to_square) = Similarity::between(landmarks, &PLACES) else {
        return planes;
    };
    let back = to_square.back();
    let steps = (to_square.stretch().ceil() as usize).clamp(1, 6);
    let share = 1.0 / (steps * steps) as f32;
    for y in 0..SIDE {
        for x in 0..SIDE {
            let mut sum = [0.0; 3];
            for sy in 0..steps {
                for sx in 0..steps {
                    let within = |i: usize| (i as f32 + 0.5) / steps as f32 - 0.5;
                    let p = sample(
                        picture,
                        back.apply((x as f32 + within(sx), y as f32 + within(sy))),
                    );
                    for (s, v) in sum.iter_mut().zip(p) {
                        *s += v * share;
                    }
                }
            }
            for (plane, v) in sum.into_iter().enumerate() {
                planes[plane * SIDE * SIDE + y * SIDE + x] = v;
            }
        }
    }
    planes
}

/// The picture's colour at a point between pixels: the four around it, by nearness.
fn sample(picture: &RgbImage, (x, y): (f32, f32)) -> [f32; 3] {
    let (w, h) = (picture.width() as i64, picture.height() as i64);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let mut out = [0.0; 3];
    for (dx, dy, share) in [
        (0, 0, (1.0 - fx) * (1.0 - fy)),
        (1, 0, fx * (1.0 - fy)),
        (0, 1, (1.0 - fx) * fy),
        (1, 1, fx * fy),
    ] {
        let (px, py) = (x0 as i64 + dx, y0 as i64 + dy);
        if px >= 0 && py >= 0 && px < w && py < h {
            for (o, v) in out
                .iter_mut()
                .zip(picture.get_pixel(px as u32, py as u32).0)
            {
                *o += f32::from(v) * share;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
    }

    #[test]
    fn a_turned_enlarged_and_moved_face_is_brought_back_to_its_places() {
        // The template itself, turned 30 degrees, four times larger, and moved.
        let (sin, cos) = 30.0_f32.to_radians().sin_cos();
        let there = Similarity {
            a: 4.0 * cos,
            b: 4.0 * sin,
            tx: 500.0,
            ty: 90.0,
        };
        let landmarks = PLACES.map(|p| there.apply(p));
        let found = Similarity::between(&landmarks, &PLACES).expect("five different points");
        for (l, place) in landmarks.iter().zip(PLACES) {
            assert!(
                close(found.apply(*l), place),
                "{l:?} went to {:?}",
                found.apply(*l)
            );
        }
        assert!(close(found.back().apply(PLACES[0]), landmarks[0]));
        assert!((found.stretch() - 4.0).abs() < 0.01);
    }

    #[test]
    fn a_mirrored_face_is_never_mirrored_back() {
        // Landmarks the wrong way round are a bad detection; turning is allowed, flipping is not.
        let mirrored = PLACES.map(|(x, y)| (112.0 - x, y));
        let found = Similarity::between(&mirrored, &PLACES).expect("points");
        assert!(found.a > 0.0 && found.b.abs() < 0.05, "{found:?}");
        assert!(!close(found.apply(mirrored[0]), PLACES[0]));
    }

    #[test]
    fn landmarks_that_are_one_point_give_black_not_a_panic() {
        let picture = RgbImage::from_pixel(50, 50, image::Rgb([255; 3]));
        assert!(aligned(&picture, &[(5.0, 5.0); 5])
            .iter()
            .all(|v| *v == 0.0));
    }

    #[test]
    fn the_square_holds_the_picture_s_colours_red_first() {
        let picture = RgbImage::from_pixel(400, 400, image::Rgb([200, 100, 50]));
        let landmarks = PLACES.map(|(x, y)| (x * 2.0 + 60.0, y * 2.0 + 60.0));
        let square = aligned(&picture, &landmarks);
        let middle = 56 * SIDE + 56;
        for (plane, want) in [200.0, 100.0, 50.0].into_iter().enumerate() {
            assert!((square[plane * SIDE * SIDE + middle] - want).abs() < 0.01);
        }
    }

    #[test]
    fn a_face_at_the_edge_is_black_where_there_is_no_picture() {
        let picture = RgbImage::from_pixel(60, 60, image::Rgb([255; 3]));
        // The square's left half lies outside the picture.
        let landmarks = PLACES.map(|(x, y)| (x - 56.0, y - 56.0));
        let square = aligned(&picture, &landmarks);
        assert_eq!(square[60 * SIDE + 5], 0.0);
        assert!(square[80 * SIDE + 90] > 250.0);
    }
}
