//! A film from this PC to a television and back: found, sent, refused, converted, and played from what really arrived.
//! The television here fetches the film as a real one does. Needs FFmpeg and libmpv, as the player's own tests do.

use std::net::Ipv4Addr;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sinephile_cast::plan::{how, Abilities, Film as Facts, How, Subtitles, Why};
use sinephile_cast::serve::{Choice, Far, Film, Table};
use sinephile_cast::session::{Kitchen, Session};
use sinephile_cast::{connect, At, Device, Do, Kind, Phase};
use sinephile_player::make::{running, Drawn};
use sinephile_player::{dll_path, Options, Player};
use sinephile_torrent::server::{DiskFile, StreamServer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const HOME: Ipv4Addr = Ipv4Addr::LOCALHOST;

fn film(to: &Path, video: &[&str], audio: &[&str]) {
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=24:d=8",
        ])
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=8"])
        .args(["-map", "0", "-map", "1", "-map", "1"])
        .args(video)
        .args(audio)
        .arg(to)
        .status()
        .expect("FFmpeg is needed for this test");
    assert!(status.success());
}

/// What the player here says of a film: the very words the plan is made from.
fn facts(file: &Path) -> Facts {
    let options = Options {
        wid: None,
        headless: true,
        hwdec: false,
        cache_dir: None,
        hdr_display: false,
        hdr_peak_detect: false,
    };
    let player = Player::new(&dll_path(), &options).unwrap();
    player.load(&file.to_string_lossy(), None).unwrap();
    player.wait_loaded(Duration::from_secs(10)).unwrap();
    player.wait_first_frame(Duration::from_secs(10)).unwrap();
    let f = player.facts();
    Facts {
        container: f.container,
        video: f.video,
        bits: f.bits,
        hdr: f.hdr,
        height: f.height,
        audio: f.audio,
        audio_is_first: true,
        subtitles: Subtitles::None,
    }
}

#[test]
fn the_player_says_what_the_plan_needs_to_know() {
    let dir = tempfile::tempdir().unwrap();
    let mp4 = dir.path().join("a.mp4");
    film(
        &mp4,
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
        &["-c:a", "aac"],
    );
    let f = facts(&mp4);
    assert_eq!(
        (f.video.as_str(), f.bits, f.height, f.audio.as_str(), f.hdr),
        ("h264", 8, 360, "aac", false)
    );
    let tv = Abilities::dlna(&["video/mp4", "video/x-matroska"]);
    let cast = Abilities::chromecast("Chromecast");
    assert_eq!(
        how(&f, &tv),
        How::AsItIs {
            content_type: "video/mp4"
        }
    );
    assert_eq!(
        how(&f, &cast),
        How::AsItIs {
            content_type: "video/mp4"
        }
    );

    let mkv = dir.path().join("b.mkv");
    film(
        &mkv,
        &[
            "-c:v",
            "libx265",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p10le",
            "-x265-params",
            "log-level=error",
        ],
        &["-c:a", "ac3"],
    );
    let f = facts(&mkv);
    assert_eq!(
        (f.video.as_str(), f.bits, f.audio.as_str()),
        ("hevc", 10, "ac3")
    );
    assert_eq!(
        how(&f, &tv),
        How::AsItIs {
            content_type: "video/x-matroska"
        }
    );
    assert_eq!(how(&f, &cast), How::Made(Why::Container));
}

/// Everything fetched from `url`, as a television fetches it: in one piece.
async fn fetch(url: &str) -> (String, Vec<u8>) {
    let (host, path) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    let mut s = TcpStream::connect(host).await.unwrap();
    let ask = format!("GET /{path} HTTP/1.0\r\nHost: {host}\r\n\r\n");
    s.write_all(ask.as_bytes()).await.unwrap();
    let mut all = Vec::new();
    s.read_to_end(&mut all).await.unwrap();
    let at = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let body = all.split_off(at);
    (String::from_utf8_lossy(&all).into_owned(), body)
}

fn probe(bytes: &[u8], dir: &Path) -> String {
    let file = dir.join("arrived");
    std::fs::write(&file, bytes).unwrap();
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name:format=duration",
            "-of",
            "compact=nk=1:p=0",
        ])
        .arg(&file)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .replace("\r\n", " ")
        .replace('\n', " ")
}

async fn table(file: &Path, choice: Choice, made_as: &'static str) -> Arc<Table> {
    let whole = DiskFile {
        path: file.into(),
        len: std::fs::metadata(file).unwrap().len(),
    };
    let film = Film {
        target: file.to_string_lossy().into_owned(),
        title: "Sunrise".into(),
        length: Some(8.0),
        whole: Some(Arc::new(whole)),
        hdr: false,
    };
    Table::lay(film, choice, made_as, dll_path(), HOME, HOME)
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_arrives_is_the_file_itself_or_the_film_from_the_place_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.mkv");
    film(
        &file,
        &[
            "-c:v",
            "libx265",
            "-preset",
            "ultrafast",
            "-x265-params",
            "log-level=error",
        ],
        &["-c:a:0", "flac", "-c:a:1", "ac3"],
    );
    let words = dir.path().join("w.srt");
    std::fs::write(&words, "1\n00:00:01,000 --> 00:00:03,000\nThe tram\n").unwrap();
    let choice = Choice {
        audio: Some(2),
        subtitles: Some(Drawn::File {
            path: words,
            after: 0,
        }),
        subtitle_delay: 0.0,
        words: Some("WEBVTT\n\n00:01.000 --> 00:03.000\nThe tram\n".into()),
    };
    let t = table(&file, choice, "video/mp4").await;
    let load = t.as_it_is("video/x-mkv", 2.0);
    assert!(!t.was_asked());
    let (head, body) = fetch(&load.url).await;
    assert!(head.contains("Content-Type: video/x-mkv"), "{head}");
    assert!(body == std::fs::read(&file).unwrap(), "byte for byte");
    assert!(t.was_asked() && load.url.ends_with("/film.mkv"));
    let (head, body) = fetch(load.subtitles.as_deref().unwrap()).await;
    assert!(
        head.contains("text/vtt") && head.contains("Access-Control-Allow-Origin: *"),
        "{head}"
    );
    assert!(body.starts_with(b"WEBVTT"));

    let load = t.made(Why::Container, 5.0);
    assert_eq!(
        (
            load.offset,
            load.start,
            load.seekable,
            load.subtitles.clone()
        ),
        (5.0, 0.0, false, None)
    );
    let (head, body) = fetch(&load.url).await;
    assert!(head.contains("Content-Type: video/mp4"), "{head}");
    let p = probe(&body, dir.path());
    assert!(p.contains("h264") && p.contains("aac"), "{p}");
    let long: f64 = p.split_whitespace().last().unwrap().parse().unwrap();
    assert!((2.5..3.7).contains(&long), "the last three seconds: {long}");
    assert_ne!(
        load.url,
        t.made(Why::Container, 5.0).url,
        "never taken for the one before"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_film_at_a_web_address_is_passed_on_without_its_address() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.mp4");
    film(&file, &["-c:v", "libx264"], &["-c:a", "aac"]);
    // Somewhere on the web, at an address that is a password.
    let web = StreamServer::start().await.unwrap();
    let len = std::fs::metadata(&file).unwrap().len();
    let secret = web.publish(
        "secret.mp4",
        Arc::new(DiskFile {
            path: file.clone(),
            len,
        }),
    );
    let far = Far::reach(&secret).await.expect("it gives parts");
    let film = Film {
        target: secret.clone(),
        title: "Sunrise".into(),
        length: Some(8.0),
        whole: Some(Arc::new(far)),
        hdr: false,
    };
    let t = Table::lay(film, Choice::default(), "video/mp4", dll_path(), HOME, HOME)
        .await
        .unwrap();
    let load = t.as_it_is("video/mp4", 0.0);
    let secret_word = secret.split('/').nth(3).unwrap();
    assert!(!load.url.contains(secret_word) && !load.url.contains("secret"));
    let (_, body) = fetch(&load.url).await;
    assert!(body == std::fs::read(&file).unwrap());
    // One that does not give parts can only be converted.
    let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/film.mp4", door.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut s, _) = door.accept().await.unwrap();
        let _ = s.read(&mut [0u8; 2048]).await;
        let _ = s
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nfilm")
            .await;
    });
    assert!(Far::reach(&at).await.is_none());
}

/// A television that says it plays Matroska and then will not: what a great many do. It fetches what it is given.
struct Tv {
    state: &'static str,
    uri: String,
    arrived: Vec<Vec<u8>>,
}

async fn stubborn_television() -> (Arc<Mutex<Tv>>, Device) {
    let tv = Arc::new(Mutex::new(Tv {
        state: "NO_MEDIA_PRESENT",
        uri: String::new(),
        arrived: vec![],
    }));
    let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = door.local_addr().unwrap();
    let shared = tv.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = door.accept().await {
            let tv = shared.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 64 * 1024];
                let mut n = 0;
                let text = loop {
                    n += s.read(&mut buf[n..]).await.unwrap();
                    let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                    if text.starts_with("GET") || text.contains("</s:Envelope>") {
                        break text;
                    }
                };
                let services = ["AVTransport", "RenderingControl", "ConnectionManager"].map(|n| {
                    format!("<service><serviceType>urn:schemas-upnp-org:service:{n}:1</serviceType><controlURL>/c</controlURL></service>")
                });
                let said = if text.starts_with("GET") {
                    format!("<root><device><friendlyName>TV</friendlyName><UDN>u</UDN><serviceList>{}</serviceList></device></root>", services.concat())
                } else {
                    let uri = text
                        .split_once("<CurrentURI>")
                        .map(|(_, r)| r.split_once('<').unwrap().0.to_string());
                    let get = |t: &Tv| (t.state, t.uri.clone());
                    if let Some(uri) = uri {
                        let mut t = tv.lock().unwrap();
                        (t.uri, t.state) = (uri, "STOPPED");
                    } else if text.contains("#Play\"") {
                        let uri = tv.lock().unwrap().uri.clone();
                        if uri.ends_with(".mkv") {
                            tv.lock().unwrap().state = "STOPPED"; // and never says why
                        } else {
                            tv.lock().unwrap().state = "PLAYING";
                            let tv = tv.clone();
                            tokio::spawn(async move {
                                let (_, body) = fetch(&uri).await;
                                tv.lock().unwrap().arrived.push(body);
                            });
                        }
                    }
                    let (state, uri) = get(&tv.lock().unwrap());
                    format!("<e><Sink>http-get:*:video/x-matroska:*</Sink><CurrentTransportState>{state}</CurrentTransportState><CurrentTransportStatus>OK</CurrentTransportStatus><RelTime>0:00:00</RelTime><TrackURI>{uri}</TrackURI></e>")
                };
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
                    said.len()
                );
                let _ = s.write_all(reply.as_bytes()).await;
            });
        }
    });
    let device = Device {
        id: "u".into(),
        name: "TV".into(),
        model: String::new(),
        kind: Kind::Dlna,
        ip: HOME,
        at: At::Description(format!("http://{at}/d.xml")),
    };
    (tv, device)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_television_that_will_not_have_the_file_plays_the_converted_one() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.mkv");
    film(&file, &["-c:v", "libx264"], &["-c:a", "aac"]);
    let (tv, device) = stubborn_television().await;
    let abilities = sinephile_cast::dlna::abilities(&device).await;
    let facts = facts(&file);
    assert!(
        matches!(how(&facts, &abilities), How::AsItIs { .. }),
        "it says it plays these"
    );
    let t = table(&file, Choice::default(), abilities.made_as()).await;
    let s = Session::begin(connect(&device).await.unwrap(), &facts, &abilities, t, 0.0);
    let mut showing = s.showing.clone();
    let playing = showing.wait_for(|s| s.seen.phase == Phase::Playing);
    let playing = tokio::time::timeout(Duration::from_secs(40), playing).await;
    assert_eq!(
        playing.expect("in time").expect("driven").made,
        Some(Why::Refused)
    );
    for _ in 0..200 {
        if !tv.lock().unwrap().arrived.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let arrived = tv.lock().unwrap().arrived.remove(0);
    let p = probe(&arrived, dir.path());
    assert!(
        p.contains("h264") && p.contains("aac") && p.trim().ends_with(|c: char| c.is_ascii_digit()),
        "{p}"
    );
    s.ask(Do::Stop).await;
    for _ in 0..100 {
        if running() == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still converting");
}
