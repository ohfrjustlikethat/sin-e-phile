//! The model films are heard with (D100): OpenAI's Whisper, small, of many languages, quantised (MIT), with the decoder
//! that keeps its memory. The voice key's (`FILES`, the base size, English) is a third of the size and hears a spoken
//! title as well; a film is harder, and may not be in English.

use std::path::{Path, PathBuf};

/// Name, bytes, SHA-256, as Hugging Face publishes them for Xenova/whisper-small.
pub const FILES: [(&str, u64, &str); 4] = [
    (
        "encoder_model_quantized.onnx",
        92_324_809,
        "969f5ac12974340386bf7a02ea6626003e5e2dee396ffc6ab0eec282bf55ba06",
    ),
    (
        "decoder_model_merged_quantized.onnx",
        156_780_950,
        "fcfc6100dc7339e7507e10f8b274350be7c4f8d8b575f0293f94cc0e156d6d24",
    ),
    (
        "tokenizer.json",
        2_480_466,
        "27fc476bfe7f17299480be2273fc0608e4d5a99aba2ab5dec5374b4482d1a566",
    ),
    (
        "generation_config.json",
        3_837,
        "0b7407a4e53a677f826e03c75d409e6f830663932bf43dda3b08c5efa2223279",
    ),
];

pub const SOURCE: &str = "https://huggingface.co/Xenova/whisper-small/resolve/main";

pub fn url_of(name: &str) -> String {
    let folder = if name.ends_with(".onnx") { "/onnx" } else { "" };
    format!("{SOURCE}{folder}/{name}")
}

/// The folder the files are kept in, under the app's data folder.
pub fn dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join("whisper-films")
}

/// Whether all of them are there (their hashes are checked when they are fetched).
pub fn present(dir: &Path) -> bool {
    FILES
        .iter()
        .all(|(name, bytes, _)| std::fs::metadata(dir.join(name)).is_ok_and(|m| m.len() == *bytes))
}

/// What fetching them takes.
pub fn bytes() -> u64 {
    FILES.iter().map(|f| f.1).sum()
}
