//! D100: Whisper hears Windows' own voice. Needs the model (never committed): set `SINEPHILE_WHISPER_DIR` to a folder
//! holding its three files (`sinephile_whisper::FILES`); without it the test says so and passes nothing off as heard.
#![cfg(windows)]

use std::path::PathBuf;
use std::time::Instant;

use sinephile_whisper::{present, wav, Whisper};

#[test]
fn windows_own_voice_is_heard_back() {
    let Some(dir) = std::env::var_os("SINEPHILE_WHISPER_DIR")
        .map(PathBuf::from)
        .filter(|d| present(d))
    else {
        eprintln!("no speech model here: set SINEPHILE_WHISPER_DIR to test Whisper");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let said = tmp.path().join("said.wav");
    sinephile_voice::sapi::speak_to_file("search for the seventh seal", &said)
        .expect("Windows' voice");
    let samples = wav::samples(&std::fs::read(&said).unwrap()).unwrap();

    let started = Instant::now();
    let mut whisper = Whisper::load(&dir).expect("load");
    let loaded = started.elapsed();
    let started = Instant::now();
    let text = whisper.transcribe(&samples, 32).expect("transcribe");
    eprintln!(
        "heard {text:?} in {:?} (loaded in {loaded:?})",
        started.elapsed()
    );
    assert!(text.to_lowercase().contains("seventh seal"), "{text}");
}
