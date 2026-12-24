//! Pictures without a key (Appendix F, I24) against a real file FFmpeg makes for the test. Skipped where FFmpeg is
//! not installed (it is a prerequisite of the app, checked by tools/doctor, but not of every CI runner).

use std::process::Command;

use sinephile_artwork::local::{ffmpeg, frame_args, picture};
use sinephile_artwork::Art;

fn have_ffmpeg() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn a_frame_comes_from_the_film_and_a_picture_beside_it_comes_first() {
    if !have_ffmpeg() {
        eprintln!("skipped: no ffmpeg on the PATH");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let film = dir.path().join("Test Pattern (2026).mp4");
    let made = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=4:size=320x240:rate=10",
        ])
        .arg(&film)
        .status()
        .unwrap();
    assert!(made.success());

    // No picture beside it and no cover inside: a frame, a JPEG.
    let frame = ffmpeg(&frame_args(&film, 1)).expect("a frame");
    assert_eq!(&frame[..2], &[0xFF, 0xD8], "a JPEG");
    let poster = picture(&film, Art::Poster, Some(4)).expect("a picture");
    assert_eq!(&poster[..2], &[0xFF, 0xD8]);

    // A picture beside it comes first, as it is.
    std::fs::write(dir.path().join("poster.jpg"), b"the folder's own poster").unwrap();
    assert_eq!(
        picture(&film, Art::Poster, Some(4)).unwrap(),
        b"the folder's own poster"
    );
}
