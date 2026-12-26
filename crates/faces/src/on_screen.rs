//! The pass the pause screen waits for: a frame and the title's cast in, the names that may be said out, each with
//! the face cut from the frame. All of it by a deadline, or nothing (SPEC.md Phase 23: 400 ms or abandoned).

use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{crop_imm, resize, FilterType};
use image::RgbImage;

use crate::detect::Found;
use crate::matching::{identify, Known, RULES};
use crate::{decode, FaceError, Faces};

/// SPEC.md's budget for the whole pass.
pub const BUDGET: Duration = Duration::from_millis(400);

/// The cut face's side, in pixels: drawn at 72, so sharp at 200% scale.
pub const SHOWN: u32 = 160;

/// How much of the frame is shown around a face: this many times its larger side, for the hair and the chin.
const AROUND: f32 = 1.55;

/// Someone on screen: who, how sure, and their face in this frame as a JPEG.
#[derive(Debug, Clone, PartialEq)]
pub struct OnScreen {
    pub person: i64,
    pub likeness: f32,
    pub face: Vec<u8>,
}

/// Who is in the frame, left to right as they stand in it. Empty when no one can be named.
pub fn on_screen(
    faces: &mut Faces,
    cast: &[Known],
    frame: &[u8],
    until: Instant,
) -> Result<Vec<OnScreen>, FaceError> {
    if cast.is_empty() {
        return Ok(Vec::new());
    }
    let picture = decode(frame)?;
    let seen = faces.look(&picture, Some(until))?;
    let mut named = identify(&seen, cast, &RULES);
    named.sort_by(|a, b| seen[a.face].found.x.total_cmp(&seen[b.face].found.x));
    let out = named
        .iter()
        .map(|m| {
            Ok(OnScreen {
                person: m.person,
                likeness: m.likeness,
                face: cut(&picture, &seen[m.face].found)?,
            })
        })
        .collect::<Result<Vec<_>, FaceError>>()?;
    // The last step may have run past it: late is the same as never.
    if Instant::now() > until {
        return Err(FaceError::OutOfTime);
    }
    Ok(out)
}

/// The square of the frame shown for a face: centred on it, kept inside the frame.
fn square(found: &Found, width: u32, height: u32) -> (u32, u32, u32) {
    let side = (found.width.max(found.height) * AROUND)
        .round()
        .clamp(1.0, width.min(height) as f32);
    let within =
        |centre: f32, most: u32| (centre - side / 2.0).clamp(0.0, most as f32 - side) as u32;
    (
        within(found.x + found.width / 2.0, width),
        within(found.y + found.height / 2.0, height),
        side as u32,
    )
}

fn cut(picture: &RgbImage, found: &Found) -> Result<Vec<u8>, FaceError> {
    let (x, y, side) = square(found, picture.width(), picture.height());
    let part = crop_imm(picture, x, y, side, side).to_image();
    let shown = if side > SHOWN {
        resize(&part, SHOWN, SHOWN, FilterType::Triangle)
    } else {
        part
    };
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 88)
        .encode_image(&shown)
        .map_err(|e| FaceError::Picture(e.to_string()))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(x: f32, y: f32, width: f32, height: f32) -> Found {
        Found {
            x,
            y,
            width,
            height,
            landmarks: [(0.0, 0.0); 5],
            sure: 0.9,
        }
    }

    #[test]
    fn the_square_is_centred_on_the_face_and_never_leaves_the_frame() {
        assert_eq!(
            square(&found(900.0, 400.0, 100.0, 120.0), 1920, 1080),
            (857, 367, 186)
        );
        assert_eq!(
            square(&found(0.0, 0.0, 100.0, 100.0), 1920, 1080),
            (0, 0, 155),
            "a corner"
        );
        assert_eq!(
            square(&found(1850.0, 1000.0, 100.0, 100.0), 1920, 1080),
            (1765, 925, 155),
            "the other corner"
        );
        assert_eq!(
            square(&found(200.0, 0.0, 1500.0, 1500.0), 1920, 1080),
            (410, 0, 1080),
            "a face larger than the frame is the frame"
        );
        assert_eq!(square(&found(0.0, 0.0, 0.0, 0.0), 1, 1), (0, 0, 1));
    }

    #[test]
    fn a_cut_face_is_a_small_jpeg() {
        let picture = RgbImage::from_fn(1920, 1080, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
        });
        let jpeg = cut(&picture, &found(600.0, 300.0, 300.0, 380.0)).expect("cut");
        let back = decode(&jpeg).expect("a picture");
        assert_eq!((back.width(), back.height()), (SHOWN, SHOWN));
        assert!(jpeg.len() < 40_000, "{} bytes", jpeg.len());
        // A small face is shown as it is, not enlarged into mush.
        let small = decode(&cut(&picture, &found(600.0, 300.0, 40.0, 40.0)).expect("cut"))
            .expect("a picture");
        assert_eq!(small.width(), 62);
    }
}
