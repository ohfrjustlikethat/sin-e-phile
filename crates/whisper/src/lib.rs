//! Speech to text on the PC (D100): OpenAI's Whisper, quantised, on ONNX Runtime. Nothing leaves the PC.
//!
//! Two uses, two models, each downloaded once behind a button that says its size (ADR-0014) and checked against pinned
//! hashes. **A film's subtitles** (SPEC.md section 14's last step): the small size, of many languages
//! ([`film_model`]). [`film::listen`] cuts the sound into windows at its silences ([`voices`]), [`timed::Timed`] hears
//! each and says when every phrase was spoken, [`film`] drops what it was only guessing at, [`cues`] makes the lines
//! readable, and [`draft`] keeps them in order as they come, from where the viewer is. **The TV keyboard's voice key**
//! (ADR-0043): the base size, English (`FILES`), and the rest of this file.
//!
//! For the voice key, audio in (16 kHz mono), text out: [`mel::log_mel`] makes the encoder's input, the encoder runs once, then the
//! decoder runs once per token over the whole sequence so far (the plain decoder, without the cache a long
//! transcript would want: a spoken title is a dozen tokens), each next token chosen by [`decode::next`].

pub mod cues;
pub mod decode;
pub mod draft;
pub mod film;
pub mod film_model;
pub mod mel;
pub mod timed;
pub mod voices;
pub mod wav;

use std::path::{Path, PathBuf};

use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::TensorRef;

/// The model's three files: name, bytes, SHA-256 (as Hugging Face publishes them for Xenova/whisper-base.en).
pub const FILES: [(&str, u64, &str); 3] = [
    (
        "encoder_model_quantized.onnx",
        23_200_856,
        "d0d4e59e2842617b39787cece73d7e8f76f99b1697d3386c0e682eca2269f4a1",
    ),
    (
        "decoder_model_quantized.onnx",
        53_309_365,
        "295b8ae738ab8b39612e7ee1ee8cef31e865733f3ecf33d5d319a11df66bf8d0",
    ),
    (
        "tokenizer.json",
        2_128_494,
        "c6ee8f089220a5b1188f6426456772572671c6141ae007eecb83c6a8349f5deb",
    ),
];

/// Where they come from.
pub const SOURCE: &str = "https://huggingface.co/Xenova/whisper-base.en/resolve/main";

/// A file's address at `SOURCE`: the models live under `onnx/`.
pub fn url_of(name: &str) -> String {
    if name.ends_with(".onnx") {
        format!("{SOURCE}/onnx/{name}")
    } else {
        format!("{SOURCE}/{name}")
    }
}

/// The folder the files are kept in, under the app's data folder.
pub fn dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join("whisper")
}

/// Whether all three files are there (their hashes are checked when they are fetched).
pub fn present(dir: &Path) -> bool {
    FILES
        .iter()
        .all(|(name, bytes, _)| std::fs::metadata(dir.join(name)).is_ok_and(|m| m.len() == *bytes))
}

#[derive(Debug, thiserror::Error)]
pub enum WhisperError {
    #[error("the speech model could not be loaded from {path}: {message}")]
    Load { path: String, message: String },
    #[error("the speech model failed: {0}")]
    Inference(String),
}

pub struct Whisper {
    encoder: Session,
    decoder: Session,
    tokenizer: tokenizers::Tokenizer,
}

impl Whisper {
    /// Load the model from `dir` (`dir_in`).
    pub fn load(dir: &Path) -> Result<Self, WhisperError> {
        let session = |name: &str| {
            let path = dir.join(name);
            let fail = |e: &dyn std::fmt::Display| WhisperError::Load {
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
        let tokenizer_path = dir.join(FILES[2].0);
        Ok(Self {
            encoder: session(FILES[0].0)?,
            decoder: session(FILES[1].0)?,
            tokenizer: tokenizers::Tokenizer::from_file(&tokenizer_path).map_err(|e| {
                WhisperError::Load {
                    path: tokenizer_path.display().to_string(),
                    message: e.to_string(),
                }
            })?,
        })
    }

    /// The text spoken in `samples` (16 kHz mono, -1..1, at most 30 s), up to `max_tokens` tokens of it.
    pub fn transcribe(
        &mut self,
        samples: &[f32],
        max_tokens: usize,
    ) -> Result<String, WhisperError> {
        let map = |e: ort::Error| WhisperError::Inference(e.to_string());
        let features = mel::log_mel(samples);
        let shape = [1_i64, mel::N_MELS as i64, mel::N_FRAMES as i64];
        let encoded = self
            .encoder
            .run(ort::inputs!["input_features" => TensorRef::from_array_view((shape, features.as_slice())).map_err(map)?])
            .map_err(map)?;
        let (hidden_shape, hidden) = encoded[0].try_extract_tensor::<f32>().map_err(map)?;
        let hidden_shape: Vec<i64> = hidden_shape.iter().copied().collect();
        let hidden = hidden.to_vec();

        let mut tokens: Vec<u32> = decode::PROMPT.to_vec();
        for step in 0..max_tokens {
            let ids: Vec<i64> = tokens.iter().map(|t| i64::from(*t)).collect();
            let out = self
                .decoder
                .run(ort::inputs![
                    "input_ids" => TensorRef::from_array_view(([1_i64, ids.len() as i64], ids.as_slice())).map_err(map)?,
                    "encoder_hidden_states" => TensorRef::from_array_view((hidden_shape.clone(), hidden.as_slice())).map_err(map)?,
                ])
                .map_err(map)?;
            let (shape, logits) = out[0].try_extract_tensor::<f32>().map_err(map)?;
            let vocab = *shape.last().unwrap_or(&0) as usize;
            if vocab == 0 || logits.len() < vocab {
                return Err(WhisperError::Inference("the decoder gave no scores".into()));
            }
            let last = &logits[logits.len() - vocab..];
            tokens.push(decode::next(last, step));
            if decode::stuck_or_done(&tokens[decode::PROMPT.len()..]) {
                break;
            }
        }
        let mut said = tokens[decode::PROMPT.len()..].to_vec();
        if let Some(keep) = decode::looping(&said) {
            said.truncate(keep);
        }
        let text: Vec<u32> = said.into_iter().filter(|t| *t < decode::END).collect();
        let said = self
            .tokenizer
            .decode(&text, true)
            .map_err(|e| WhisperError::Inference(e.to_string()))?;
        Ok(said.trim().to_string())
    }
}
