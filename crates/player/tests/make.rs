//! A film converted for another screen, by the libmpv the app ships. Needs what `playback.rs` needs.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use sinephile_player::dll_path;
use sinephile_player::make::{make, running, Drawn, Recipe, Wrapping};
use tokio::io::AsyncReadExt;

/// Twelve seconds of a 1440p film in 10-bit HEVC for an HDR screen, with two sounds, the second in Dolby's six channels.
fn film(dir: &Path) -> PathBuf {
    let out = dir.join("film.mkv");
    // Subtitles of its own too, which say something for the first second and no more.
    let inside = dir.join("inside.srt");
    std::fs::write(&inside, "1\n00:00:00,000 --> 00:00:01,000\nInside\n").unwrap();
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=gray:s=2560x1440:r=24:d=12,format=yuv420p10le",
        ])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=12",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=cl=5.1:d=12",
        ])
        .arg("-i")
        .arg(inside)
        .args([
            "-map",
            "0",
            "-map",
            "1",
            "-map",
            "2",
            "-map",
            "3",
            "-c:v",
            "libx265",
            "-preset",
            "ultrafast",
        ])
        .args([
            "-x265-params",
            "log-level=error:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc",
        ])
        .args([
            "-color_primaries",
            "bt2020",
            "-color_trc",
            "smpte2084",
            "-colorspace",
            "bt2020nc",
        ])
        .args(["-c:a:0", "flac", "-c:a:1", "ac3", "-t", "12"])
        .arg(&out)
        .status()
        .expect("FFmpeg is needed for this test");
    assert!(status.success());
    out
}

fn recipe(source: &Path) -> Recipe {
    Recipe {
        source: source.to_string_lossy().into_owned(),
        from: 0.0,
        wrapping: Wrapping::Mp4,
        audio: None,
        subtitles: None,
        subtitle_delay: 0.0,
        height: 1080,
        hdr: true,
    }
}

fn probe(file: &Path) -> String {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries"])
        .args([
            "stream=codec_name,profile,width,height,pix_fmt,channels:format=format_name,duration",
            "-of",
            "compact=nk=1:p=0",
        ])
        .arg(file)
        .output()
        .expect("ffprobe");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The brightest and darkest dots, 0 to 255, of the lowest fifth two seconds in: where subtitles are drawn. (Their
/// white and its black edge leave the average where it was.)
fn range(file: &Path) -> (u8, u8) {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", "2", "-i"])
        .arg(file)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "crop=iw:ih/5:0:ih*4/5,format=gray",
            "-f",
            "rawvideo",
            "-",
        ])
        .output()
        .expect("FFmpeg");
    let dots = out.stdout;
    (*dots.iter().max().unwrap(), *dots.iter().min().unwrap())
}

async fn made(r: &Recipe, to: &Path) -> Duration {
    let began = Instant::now();
    let mut from = make(&dll_path(), r).await.expect("made");
    let mut first = [0u8; 1];
    from.read_exact(&mut first).await.expect("a first byte");
    let first_byte = began.elapsed();
    let mut all = first.to_vec();
    from.read_to_end(&mut all).await.expect("the rest");
    std::fs::write(to, all).unwrap();
    first_byte
}

#[tokio::test(flavor = "multi_thread")]
async fn a_film_no_screen_plays_becomes_one_every_screen_does() {
    let dir = tempfile::tempdir().unwrap();
    let film = film(dir.path());
    let out = |n: &str| dir.path().join(n);
    let words = dir.path().join("words; two.srt");
    std::fs::write(
        &words,
        "1\n00:00:04,000 --> 00:00:16,000\nMMMMMMMMMMMMMMMMMMMMMMMM\n",
    )
    .unwrap();

    let file = |path: &Path| Drawn::File {
        path: path.into(),
        after: 1,
    };

    let first = made(&recipe(&film), &out("whole.mp4")).await;
    assert!(
        first < Duration::from_secs(5),
        "{first:?} to its first byte"
    );
    let p = probe(&out("whole.mp4"));
    assert!(
        p.contains("h264|High|1920|1080|yuv420p") && p.contains("aac|LC|2"),
        "{p}"
    );
    assert!(p.contains("mov,mp4"), "{p}");

    // From the ninth second, for a television, with the other sound and with subtitles drawn in.
    let some = Recipe {
        from: 9.0,
        wrapping: Wrapping::Ts,
        audio: Some(2),
        subtitles: Some(file(&words)),
        ..recipe(&film)
    };
    made(&some, &out("some.ts")).await;
    let p = probe(&out("some.ts"));
    assert!(
        p.contains("h264|High|1920|1080") && p.contains("aac|LC|2") && p.contains("mpegts"),
        "{p}"
    );
    let long: f64 = p
        .lines()
        .last()
        .unwrap()
        .rsplit('|')
        .next()
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!((2.5..3.6).contains(&long), "{long} seconds of twelve");
    let drawn = Recipe {
        // Four seconds late as written: moved back by as much, they are there two seconds in.
        subtitle_delay: -4.0,
        subtitles: Some(file(&words)),
        ..recipe(&film)
    };
    made(&drawn, &out("drawn.mp4")).await;
    let (plain, with) = (range(&out("whole.mp4")), range(&out("drawn.mp4")));
    assert!(
        plain.0 - plain.1 < 20 && with.0 > 220 && with.1 < 40,
        "words in the picture: {plain:?} and {with:?}"
    );

    // One that cannot be opened says why, at once.
    let e = make(&dll_path(), &recipe(&dir.path().join("none.mkv")))
        .await
        .err()
        .expect("nothing to make");
    assert!(!e.to_string().is_empty());

    // Let go of in the middle, it stops, though nobody reads the rest.
    let mut from = make(&dll_path(), &recipe(&film)).await.unwrap();
    from.read_exact(&mut [0u8; 1000]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(running(), 1, "it waits to be read");
    drop(from);
    for _ in 0..100 {
        if running() == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still converting for nobody");
}
