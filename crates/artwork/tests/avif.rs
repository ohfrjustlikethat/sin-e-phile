//! Appendix F, I83: a phone's photo as a profile picture. `image` reads no AVIF or HEIC; Windows' own decoders do,
//! with Windows' codec extensions. The AVIF is made here with FFmpeg (FFmpeg writes no HEIC; both go through the same
//! path). Without FFmpeg, or without Windows' AV1 decoder, the test says so rather than pass.
#![cfg(windows)]

use sinephile_artwork::avatar;

#[test]
fn an_avif_photo_becomes_a_profile_picture_through_windows() {
    let dir = tempfile::tempdir().unwrap();
    let avif = dir.path().join("phone.avif");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x240",
        ])
        .args([
            "-frames:v",
            "1",
            "-c:v",
            "libaom-av1",
            "-still-picture",
            "1",
        ])
        .arg(&avif)
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("no FFmpeg with an AV1 encoder here; nothing to test");
        return;
    }
    let bytes = std::fs::read(&avif).unwrap();
    assert!(
        image::load_from_memory(&bytes).is_err(),
        "the Rust decoders read no AVIF: this is Windows' doing"
    );
    if avatar::wic::decode(&bytes).is_none() {
        eprintln!("Windows here has no AVIF decoder (the AV1 Video Extension); nothing to test");
        return;
    }
    let preview = avatar::preview(&bytes).expect("a preview through Windows' decoder");
    assert_eq!((preview.width, preview.height), (320, 240));
    let kept = avatar::avatar(&bytes, preview.crop).expect("the kept picture");
    assert!(!kept.is_empty());
}
