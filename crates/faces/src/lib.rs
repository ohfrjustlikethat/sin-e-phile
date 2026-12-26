//! Who is on screen (SPEC.md Phase 23, ADR-0064): the faces in a paused frame, matched to the film's own cast.
//!
//! Two small models on ONNX Runtime, both openly licensed and fetched once behind a button that says their size:
//! YuNet finds faces and their five landmarks (MIT), SFace turns one face into 128 numbers that sit close together for
//! the same person (Apache 2.0). Finding a face and knowing whose it is are two different problems, so they are two
//! models and two modules: [`detect`] and [`align`] get a face out of a picture the way the second model was taught
//! to see one, [`matching`] decides whether it is anybody, and [`gallery`] is what the film's cast look like.
//!
//! **A wrong name is worse than no name.** [`matching::RULES`] asks for a likeness no stranger reached in the
//! evaluation (`eval faces`), and for a clear lead over the next cast member, and otherwise says nothing.
//!
//! **What this never does.** It only ever asks "is this one of these actors?" of a film whose cast the catalogue
//! lists: there is no database of people, a face that matches no one is forgotten at once, and neither the frame nor
//! anything made from it is kept or sent anywhere. What is kept is the numbers of the cast's own published
//! photos, per title.

pub mod align;
pub mod detect;
pub mod gallery;
pub mod gather;
pub mod matching;
pub mod on_screen;

use std::path::{Path, PathBuf};
use std::time::Instant;

use image::RgbImage;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::TensorRef;

/// The two models: file, bytes, SHA-256, address (as OpenCV publishes them on Hugging Face).
pub const FILES: [(&str, u64, &str, &str); 2] = [
    (
        "face_detection_yunet_2023mar.onnx",
        232_589,
        "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4",
        "https://huggingface.co/opencv/face_detection_yunet/resolve/main/face_detection_yunet_2023mar.onnx",
    ),
    (
        "face_recognition_sface_2021dec.onnx",
        38_696_353,
        "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79",
        "https://huggingface.co/opencv/face_recognition_sface/resolve/main/face_recognition_sface_2021dec.onnx",
    ),
];

/// The numbers one face becomes.
pub const DIMENSION: usize = 128;

/// The most faces looked at in one frame, largest first: a crowd is not a cast.
pub const MOST_FACES: usize = 8;

/// The folder the models are kept in, under the app's data folder.
pub fn dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join("faces")
}

/// Whether both models are there (their hashes are checked when they are fetched).
pub fn present(dir: &Path) -> bool {
    FILES
        .iter()
        .all(|(name, bytes, ..)| std::fs::metadata(dir.join(name)).is_ok_and(|m| m.len() == *bytes))
}

#[derive(Debug, thiserror::Error)]
pub enum FaceError {
    #[error("the face model could not be loaded from {path}: {message}")]
    Load { path: String, message: String },
    #[error("the face model failed: {0}")]
    Inference(String),
    #[error("not a picture: {0}")]
    Picture(String),
    /// The time allowed ran out: the caller shows the whole cast instead (SPEC.md: 400 ms or abandoned).
    #[error("out of time")]
    OutOfTime,
}

/// One face in a picture: where it is, in the picture's own pixels, and its 128 numbers (length 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub found: detect::Found,
    pub embedding: Vec<f32>,
}

/// The two models, loaded.
pub struct Faces {
    detector: Session,
    recogniser: Session,
}

impl Faces {
    /// Load both from `dir` ([`dir_in`]).
    pub fn load(dir: &Path) -> Result<Self, FaceError> {
        let session = |name: &str| {
            let path = dir.join(name);
            let fail = |e: &dyn std::fmt::Display| FaceError::Load {
                path: path.display().to_string(),
                message: e.to_string(),
            };
            Session::builder()
                .map_err(|e| fail(&e))?
                .with_optimization_level(GraphOptimizationLevel::Level3)
                .map_err(|e| fail(&e))?
                .commit_from_file(&path)
                .map_err(|e| fail(&e))
        };
        Ok(Self {
            detector: session(FILES[0].0)?,
            recogniser: session(FILES[1].0)?,
        })
    }

    /// The faces in `picture`, largest first, at most [`MOST_FACES`]. `until` abandons the pass between steps with
    /// [`FaceError::OutOfTime`]: a step that has begun is finished, and the longest takes about 20 ms.
    pub fn look(
        &mut self,
        picture: &RgbImage,
        until: Option<Instant>,
    ) -> Result<Vec<Face>, FaceError> {
        let mut out = Vec::new();
        for found in self.find(picture, until)?.into_iter().take(MOST_FACES) {
            let embedding = self.embed(picture, &found, until)?;
            out.push(Face { found, embedding });
        }
        Ok(out)
    }

    /// Where the faces are, largest first.
    pub fn find(
        &mut self,
        picture: &RgbImage,
        until: Option<Instant>,
    ) -> Result<Vec<detect::Found>, FaceError> {
        in_time(until)?;
        let (input, scale) = detect::input_from(picture);
        let side = detect::SIDE as i64;
        in_time(until)?;
        let out = self
            .detector
            .run(ort::inputs![TensorRef::from_array_view((
                [1_i64, 3, side, side],
                input.as_slice()
            ))
            .map_err(inference)?])
            .map_err(inference)?;
        let read = |name: String| -> Result<Vec<f32>, FaceError> {
            let value = out
                .get(&name)
                .ok_or_else(|| FaceError::Inference(format!("the detector gave no {name}")))?;
            Ok(value
                .try_extract_tensor::<f32>()
                .map_err(inference)?
                .1
                .to_vec())
        };
        let mut found = Vec::new();
        for stride in detect::STRIDES {
            let grid = detect::Grid {
                stride,
                cls: &read(format!("cls_{stride}"))?,
                obj: &read(format!("obj_{stride}"))?,
                bbox: &read(format!("bbox_{stride}"))?,
                kps: &read(format!("kps_{stride}"))?,
            };
            found.extend(detect::decode(&grid)?);
        }
        let mut kept = detect::without_repeats(found);
        for f in &mut kept {
            f.scale(1.0 / scale);
        }
        kept.sort_by(|a, b| b.area().total_cmp(&a.area()));
        Ok(kept)
    }

    /// One face's 128 numbers, length 1.
    pub fn embed(
        &mut self,
        picture: &RgbImage,
        found: &detect::Found,
        until: Option<Instant>,
    ) -> Result<Vec<f32>, FaceError> {
        in_time(until)?;
        let side = align::SIDE as i64;
        let input = align::aligned(picture, &found.landmarks);
        let out = self
            .recogniser
            .run(ort::inputs![TensorRef::from_array_view((
                [1_i64, 3, side, side],
                input.as_slice()
            ))
            .map_err(inference)?])
            .map_err(inference)?;
        let (_, numbers) = out[0].try_extract_tensor::<f32>().map_err(inference)?;
        if numbers.len() != DIMENSION {
            return Err(FaceError::Inference(format!(
                "the recogniser gave {} numbers, not {DIMENSION}",
                numbers.len()
            )));
        }
        Ok(matching::unit(numbers))
    }
}

/// A picture file's pixels (the pause still, a cast member's photo).
pub fn decode(bytes: &[u8]) -> Result<RgbImage, FaceError> {
    image::load_from_memory(bytes)
        .map(|i| i.to_rgb8())
        .map_err(|e| FaceError::Picture(e.to_string()))
}

fn inference(e: ort::Error) -> FaceError {
    FaceError::Inference(e.to_string())
}

fn in_time(until: Option<Instant>) -> Result<(), FaceError> {
    match until {
        Some(at) if Instant::now() >= at => Err(FaceError::OutOfTime),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_that_is_not_one_is_refused() {
        assert!(matches!(decode(b"not a jpeg"), Err(FaceError::Picture(_))));
    }

    #[test]
    fn time_that_has_run_out_abandons_the_pass() {
        assert!(in_time(None).is_ok());
        assert!(in_time(Some(Instant::now() + std::time::Duration::from_secs(5))).is_ok());
        assert!(matches!(
            in_time(Some(Instant::now())),
            Err(FaceError::OutOfTime)
        ));
    }

    #[test]
    fn the_models_are_present_only_at_their_right_sizes() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(!present(dir.path()));
        for (name, ..) in FILES {
            std::fs::write(dir.path().join(name), b"cut short").expect("write");
        }
        assert!(!present(dir.path()), "a download cut short is not a model");
    }
}
