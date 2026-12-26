//! A television channel against the player, headless: a small server in the test sends a clip at the pace it plays, as a
//! service does. Needs what `playback.rs` needs.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sinephile_player::{dll_path, Channel, Options, Player, Recorder};

const SECONDS: usize = 16;

/// 16 s of television: a transport stream with a key frame each second.
fn television(dir: &Path) -> Vec<u8> {
    let out = dir.join("clip.ts");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc2=size=320x180:rate=25:duration={SECONDS}"))
        .args(["-f", "lavfi", "-i"])
        .arg(format!("sine=frequency=440:duration={SECONDS}"))
        .args(["-c:v", "libx264", "-preset", "ultrafast", "-g", "25"])
        .args(["-b:v", "400k", "-c:a", "aac", "-f", "mpegts"])
        .arg(&out)
        .status()
        .expect("FFmpeg is needed for this test");
    assert!(status.success());
    std::fs::read(out).expect("the clip")
}

/// Sends the clip at twice the pace it plays, then hangs up. Where it is, and what it was asked.
fn channel(clip: Vec<u8>) -> (String, Arc<Mutex<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let at = format!(
        "http://{}/live/ann/secret/1.ts",
        listener.local_addr().expect("its address")
    );
    let heard: Arc<Mutex<String>> = Arc::default();
    let (tell, clip) = (heard.clone(), Arc::new(clip));
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let (tell, clip) = (tell.clone(), clip.clone());
            std::thread::spawn(move || {
                let mut asked = [0u8; 2048];
                let n = stream.read(&mut asked).unwrap_or(0);
                tell.lock()
                    .expect("heard")
                    .push_str(&String::from_utf8_lossy(&asked[..n]));
                let head =
                    b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(head);
                for part in clip.chunks(clip.len() / SECONDS / 10) {
                    if stream.write_all(part).is_err() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            });
        }
    });
    (at, heard)
}

fn until(patience: u64, what: &str, done: impl Fn() -> bool) {
    let began = Instant::now();
    while !done() {
        assert!(
            began.elapsed() < Duration::from_secs(patience),
            "waited for {what}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_channel_is_kept_while_it_is_paused_and_can_be_gone_back_in() {
    let dir = tempfile::tempdir().expect("a folder");
    let (at, heard) = channel(television(dir.path()));
    let cache = dir.path().join("kept");
    let headless = Options {
        headless: true,
        ..Options::default()
    };
    let player = Player::new(&dll_path(), &headless).expect("the player");
    player.set_speed(2.0).expect("a speed left from a film");
    let asked = Channel {
        address: &at,
        user_agent: Some("Set (top, box)"),
        referrer: Some("https://tv.example/"),
    };
    player.load_channel(&asked, &cache).expect("asked for");
    player
        .wait_first_frame(Duration::from_secs(20))
        .expect("a picture");
    assert_eq!(player.state().speed, 1.0);
    let said = heard.lock().expect("heard").to_lowercase();
    assert!(said.contains("user-agent: set (top, box)"), "{said}");
    assert!(said.contains("referer: https://tv.example/"), "{said}");

    player.set_paused(true).expect("paused");
    until(10, "some of it", || player.window().is_some());
    let first = player.window().expect("some of it").to;
    until(20, "more to come while it is paused", || {
        player.window().is_some_and(|w| w.to > first + 6.0)
    });
    let w = player.window().expect("some of it");
    assert!(w.bytes > 100_000.0, "kept on the disk: {w:?}");
    player
        .seek_to_and_wait(w.to - 1.5, Duration::from_secs(10))
        .expect("forward");
    player
        .seek_to_and_wait(w.from + 0.5, Duration::from_secs(10))
        .expect("and back");
    let here = player.state().position.expect("a place");
    assert!((here - w.from - 0.5).abs() < 0.3, "{here} of {w:?}");

    drop(player);
    let left = std::fs::read_dir(&cache).expect("the folder").count();
    assert_eq!(left, 0, "what was kept goes with the channel");
}

#[test]
fn a_recording_is_a_whole_film_and_the_end_of_the_channel_is_noticed() {
    let dir = tempfile::tempdir().expect("a folder");
    let (at, _) = channel(television(dir.path()));
    let into = dir.path().join("Recordings").join("News.mkv");
    let asked = Channel {
        address: &at,
        ..Channel::default()
    };
    let recorder = Recorder::start(&dll_path(), &asked, &into).expect("started");
    recorder.begun(Duration::from_secs(20)).expect("it comes");
    until(30, "five seconds", || recorder.seconds() > 5.0);
    assert!(!recorder.over());
    recorder.finish();
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type",
            "-of",
            "csv=p=0",
        ])
        .arg(&into)
        .output()
        .expect("ffprobe");
    let said = String::from_utf8_lossy(&probe.stdout).into_owned();
    assert!(said.contains("video") && said.contains("audio"), "{said}");
    let seconds: f64 = said
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .next_back()
        .expect("a length");
    assert!(seconds > 4.5, "{seconds}");

    // One that breaks off is over, by itself.
    let again = dir.path().join("Recordings").join("Again.mkv");
    let recorder = Recorder::start(&dll_path(), &asked, &again).expect("started");
    until(60, "the end", || recorder.over());
}

#[test]
fn a_channel_that_is_not_there_says_so() {
    let dir = tempfile::tempdir().expect("a folder");
    let into = dir.path().join("Nothing.mkv");
    let asked = Channel {
        address: "http://127.0.0.1:9/none.ts",
        ..Channel::default()
    };
    let recorder = Recorder::start(&dll_path(), &asked, &into).expect("started");
    assert!(recorder.begun(Duration::from_secs(20)).is_err());
}
