//! A DLNA television made here: it answers a search, describes itself, takes a film's address, fetches from it, and says
//! where it is. Everything the app does with a real one goes over real sockets, on loopback.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sinephile_cast::plan::Abilities;
use sinephile_cast::stage::{Chosen, Film, Now, Over, Stage};
use sinephile_cast::{connect, ssdp, Device, Do, Load, Phase, Remote};
use sinephile_player::{Facts, Track};
use sinephile_torrent::server::DiskFile;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

/// What the television is doing, and what it was asked.
#[derive(Default)]
struct Tv {
    state: String,
    status: String,
    uri: String,
    about: String,
    at: u32,
    long: u32,
    volume: String,
    asked: Vec<String>,
    refuses: Option<&'static str>,
    silent: bool,
    /// Switched off at the wall.
    off: bool,
    /// It comes for what it is told to play.
    fetches: bool,
}

type Shared = Arc<Mutex<Tv>>;

const DESCRIPTION: &str = r#"<?xml version="1.0"?><root><device><friendlyName>Living &amp; dining</friendlyName>
<modelName>TV 1</modelName><UDN>uuid:tv-1</UDN><serviceList>
<service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/av</controlURL></service>
<service><serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType><controlURL>/rc</controlURL></service>
<service><serviceType>urn:schemas-upnp-org:service:ConnectionManager:1</serviceType><controlURL>/cm</controlURL></service>
</serviceList></device></root>"#;

async fn television() -> (Shared, SocketAddr) {
    let tv: Shared = Arc::new(Mutex::new(Tv {
        state: "NO_MEDIA_PRESENT".into(),
        status: "OK".into(),
        long: 5400,
        volume: "12".into(),
        ..Tv::default()
    }));
    let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = http.local_addr().unwrap();
    let shared = tv.clone();
    tokio::spawn(async move {
        while let Ok((socket, _)) = http.accept().await {
            tokio::spawn(answer(socket, shared.clone()));
        }
    });
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let whom = udp.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        while let Ok((n, who)) = udp.recv_from(&mut buf).await {
            let ask = String::from_utf8_lossy(&buf[..n]);
            assert!(
                ask.starts_with("M-SEARCH * HTTP/1.1") && ask.contains("MediaRenderer:1"),
                "{ask}"
            );
            let say = format!("HTTP/1.1 200 OK\r\nLOCATION: http://{at}/d.xml\r\nST: x\r\n\r\n");
            udp.send_to(say.as_bytes(), who).await.unwrap();
            // Another that sends this PC somewhere else: it must not be followed.
            udp.send_to(
                b"HTTP/1.1 200 OK\r\nLOCATION: http://192.0.2.1/d.xml\r\n\r\n",
                who,
            )
            .await
            .unwrap();
        }
    });
    (tv, whom)
}

async fn answer(mut socket: TcpStream, tv: Shared) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let (head, body) = loop {
        let n = socket.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&buf).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let long: usize = head
            .to_ascii_lowercase()
            .lines()
            .find_map(|l| {
                l.strip_prefix("content-length:")
                    .and_then(|v| v.trim().parse().ok())
            })
            .unwrap_or(0);
        if body.len() >= long {
            break (head.to_string(), body.to_string());
        }
    };
    if tv.lock().unwrap().off {
        return;
    }
    if tv.lock().unwrap().silent {
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
    let (status, said) = if head.starts_with("GET /d.xml") {
        (200, DESCRIPTION.to_string())
    } else {
        soap(&head, &body, &tv)
    };
    let reply = format!(
        "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
        said.len()
    );
    let _ = socket.write_all(reply.as_bytes()).await;
}

fn soap(head: &str, body: &str, tv: &Shared) -> (u16, String) {
    let action = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase().starts_with("soapaction").then(|| {
                l.rsplit('#')
                    .next()
                    .unwrap()
                    .trim_end_matches('"')
                    .to_string()
            })
        })
        .expect("an action");
    let args: HashMap<String, String> = sinephile_cast::xml::leaves(body)
        .into_iter()
        .map(|(p, t)| (p.rsplit('/').next().unwrap().to_string(), t))
        .collect();
    let mut t = tv.lock().unwrap();
    if !action.starts_with("Get") {
        t.asked.push(match args.get("Target") {
            Some(to) => format!("{action} {to}"),
            None => action.clone(),
        });
    }
    let clock = |s: u32| format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    let said = match action.as_str() {
        "GetProtocolInfo" => "<Sink>http-get:*:video/mp4:*,http-get:*:video/x-matroska:DLNA.ORG_PN=X,http-get:*:audio/mpeg:*</Sink>".into(),
        "SetAVTransportURI" => {
            if let Some(why) = t.refuses {
                return (500, format!("<e><errorDescription>{why}</errorDescription></e>"));
            }
            (t.uri, t.about) = (args["CurrentURI"].clone(), args["CurrentURIMetaData"].clone());
            (t.state, t.at) = ("STOPPED".into(), 0);
            String::new()
        }
        "Play" => {
            t.state = "PLAYING".into();
            if t.fetches {
                let uri = t.uri.strip_prefix("http://").unwrap().to_string();
                tokio::spawn(async move {
                    let (host, path) = uri.split_once('/').unwrap();
                    let mut s = TcpStream::connect(host).await.unwrap();
                    let ask = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n");
                    s.write_all(ask.as_bytes()).await.unwrap();
                    let _ = s.read(&mut [0u8; 64]).await;
                });
            }
            String::new()
        }
        "GetVolume" => format!("<CurrentVolume>{}</CurrentVolume>", t.volume),
        "Pause" => { t.state = "PAUSED_PLAYBACK".into(); String::new() }
        "Stop" => { t.state = "STOPPED".into(); String::new() }
        "Seek" => {
            let p: Vec<u32> = args["Target"].split(':').map(|x| x.parse().unwrap()).collect();
            t.at = p[0] * 3600 + p[1] * 60 + p[2];
            String::new()
        }
        "SetVolume" => { t.volume = args["DesiredVolume"].clone(); String::new() }
        "GetTransportInfo" => format!("<CurrentTransportState>{}</CurrentTransportState><CurrentTransportStatus>{}</CurrentTransportStatus>", t.state, t.status),
        "GetPositionInfo" => format!("<TrackDuration>{}</TrackDuration><RelTime>{}</RelTime><TrackURI>{}</TrackURI>", clock(t.long), clock(t.at), sinephile_cast::xml::escape(&t.uri)),
        other => panic!("asked {other}"),
    };
    (
        200,
        format!("<s:Envelope><s:Body><u:R>{said}</u:R></s:Body></s:Envelope>"),
    )
}

async fn found() -> (Shared, Device) {
    let (tv, whom) = television().await;
    let mut all = ssdp::search_at(&[Ipv4Addr::LOCALHOST], whom, Duration::from_millis(700)).await;
    assert_eq!(all.len(), 1, "the one that is on its own address: {all:?}");
    (tv, all.remove(0))
}

fn film() -> Load {
    Load {
        url: "http://127.0.0.1:9/t/film?a&b".into(),
        content_type: "video/mp4".into(),
        title: "Sunrise & <more>".into(),
        length: Some(5400.0),
        start: 0.0,
        offset: 0.0,
        seekable: true,
        subtitles: None,
    }
}

async fn until(r: &Remote, what: impl Fn(&sinephile_cast::Seen) -> bool) -> sinephile_cast::Seen {
    let mut seen = r.seen.clone();
    let waited = tokio::time::timeout(Duration::from_secs(8), seen.wait_for(|s| what(s))).await;
    let waited = waited.map(|s| s.expect("still driven").clone());
    waited.unwrap_or_else(|_| panic!("it stayed at {:?}", r.now()))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_television_is_found_and_played_on_from_the_middle_to_the_end() {
    let (tv, device) = found().await;
    assert_eq!(
        (
            device.name.as_str(),
            device.model.as_str(),
            device.id.as_str()
        ),
        ("Living & dining", "TV 1", "uuid:tv-1")
    );
    let types = vec!["video/mp4".to_string(), "video/x-matroska".to_string()];
    assert_eq!(
        sinephile_cast::dlna::abilities(&device).await,
        Abilities::Dlna { types }
    );

    let r = connect(&device).await.unwrap();
    assert!(
        r.ask(Do::Load(Load {
            start: 600.0,
            ..film()
        }))
        .await
    );
    let s = until(&r, |s| s.phase == Phase::Playing && s.at >= 600.0).await;
    assert_eq!((s.length, s.volume), (Some(5400.0), Some(0.12)));
    {
        let t = tv.lock().unwrap();
        assert_eq!(
            t.asked[1..],
            ["SetAVTransportURI", "Play", "Seek 0:10:00"],
            "sought once it plays, and once"
        );
        assert_eq!(t.uri, film().url);
        assert!(
            t.about
                .contains("<dc:title>Sunrise &amp; &lt;more&gt;</dc:title>"),
            "{}",
            t.about
        );
    }
    r.ask(Do::Pause).await;
    until(&r, |s| s.phase == Phase::Paused).await;
    r.ask(Do::Play).await;
    r.ask(Do::Seek(3723.0)).await;
    until(&r, |s| s.phase == Phase::Playing && s.at == 3723.0).await;
    r.ask(Do::Volume(0.35)).await;
    until(&r, |s| s.volume == Some(0.35)).await;
    assert_eq!(tv.lock().unwrap().volume, "35");
    // It plays to the end and stops by itself.
    tv.lock().unwrap().at = 5398;
    until(&r, |s| s.at == 5398.0).await;
    tv.lock().unwrap().state = "STOPPED".into();
    until(&r, |s| s.phase == Phase::Ended).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_somebody_does_at_the_television_is_seen_here() {
    let (tv, device) = found().await;
    let r = connect(&device).await.unwrap();
    r.ask(Do::Load(film())).await;
    until(&r, |s| s.phase == Phase::Playing).await;
    tv.lock().unwrap().state = "PAUSED_PLAYBACK".into();
    until(&r, |s| s.phase == Phase::Paused).await;
    // Something else put on, in the middle.
    {
        let mut t = tv.lock().unwrap();
        (t.state, t.uri) = ("PLAYING".into(), "http://127.0.0.1:9/other".into());
    }
    until(&r, |s| s.phase == Phase::Taken).await;
    // And stopped there, a long way from the end.
    r.ask(Do::Load(film())).await;
    until(&r, |s| s.phase == Phase::Playing).await;
    tv.lock().unwrap().state = "STOPPED".into();
    until(&r, |s| s.phase == Phase::Taken).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_will_not_play_it_says_so_and_one_that_goes_away_is_noticed() {
    let (tv, device) = found().await;
    let r = connect(&device).await.unwrap();
    tv.lock().unwrap().refuses = Some("Illegal MIME-type");
    r.ask(Do::Load(film())).await;
    until(&r, |s| s.phase == Phase::Failed("Illegal MIME-type".into())).await;
    {
        // Taken, and then not played: the other way televisions refuse.
        let mut t = tv.lock().unwrap();
        (t.refuses, t.status) = (None, "ERROR_OCCURRED".into());
    }
    r.ask(Do::Load(film())).await;
    until(
        &r,
        |s| matches!(&s.phase, Phase::Failed(w) if w.contains("cannot play")),
    )
    .await;

    let at = sinephile_cast::At::Description("http://127.0.0.1:9/d.xml".into());
    assert!(
        connect(&Device { at, ..device }).await.is_err(),
        "switched off"
    );
}

/// A film with two sounds and one track of subtitles, by what is chosen of it.
fn chosen(sound: i64, words: bool) -> Chosen {
    let track = |kind: &str, id, selected| Track {
        id,
        kind: kind.into(),
        selected,
        codec: Some("aac".into()),
        ..Track::default()
    };
    let tracks = [
        track("audio", 1, sound == 1),
        track("audio", 2, sound == 2),
        track("sub", 1, words),
    ];
    Chosen::of(&tracks, 0.0)
}

async fn on_stage(device: Device, dir: &std::path::Path) -> Stage {
    let path = dir.join("a.mp4");
    std::fs::write(&path, b"a film, as far as anyone here looks").unwrap();
    let film = Film {
        target: path.to_string_lossy().into_owned(),
        title: "Sunrise".into(),
        length: Some(5400.0),
        whole: Some(Arc::new(DiskFile { path, len: 35 })),
        facts: Facts {
            container: "mov,mp4,m4a,3gp,3g2,mj2".into(),
            video: "h264".into(),
            bits: 8,
            height: 1080,
            ..Facts::default()
        },
    };
    let dll = sinephile_player::dll_path();
    Stage::begin(device, film, chosen(1, false), 600.0, dll)
        .await
        .unwrap()
}

async fn on(s: &Stage, what: impl Fn(&Now) -> bool) -> Now {
    for _ in 0..240 {
        let now = s.now();
        if what(&now) {
            return now;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("it stayed at {:?}", s.now());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_buttons_here_work_the_other_screen() {
    let dir = tempfile::tempdir().unwrap();
    let (tv, device) = found().await;
    tv.lock().unwrap().fetches = true;
    let s = on_stage(device, dir.path()).await;
    assert!(s.now().loading && s.now().at == 600.0, "{:?}", s.now());
    let now = on(&s, |n| !n.loading && n.at == 600.0).await;
    assert_eq!(
        (now.length, now.volume, now.made),
        (Some(5400.0), Some(12.0), None)
    );
    // Three presses are one place to go to, and the bar is there at once.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    tv.lock().unwrap().asked.clear();
    for _ in 0..3 {
        s.seek_by(10.0);
    }
    assert_eq!(s.now().at, 630.0);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(tv.lock().unwrap().asked, ["Seek 0:10:30"]);
    assert_eq!(s.now().at, 630.0);
    // Louder by a step from what it is, not from what it might be.
    assert!(s.volume(s.now().volume.unwrap() + 5.0).await);
    on(&s, |n| n.volume == Some(17.0)).await;
    assert!(s.mute(true).await && s.now().muted);
    on(&s, |n| n.volume == Some(0.0)).await;
    assert!(s.mute(false).await && !s.now().muted);
    on(&s, |n| n.volume == Some(17.0)).await;
    assert_eq!(tv.lock().unwrap().volume, "17");
    // Turned up with its own remote control.
    tv.lock().unwrap().volume = "40".into();
    on(&s, |n| n.volume == Some(40.0)).await;
    s.pause(true).await;
    on(&s, |n| n.paused).await;
    s.pause(false).await;
    on(&s, |n| !n.paused).await;
    // Other subtitles, and they stay chosen: the film is sent again with them, from where it is.
    s.follow(chosen(1, true)).await;
    s.follow(chosen(1, false)).await;
    s.follow(chosen(1, true)).await;
    assert!(
        tv.lock().unwrap().uri.ends_with("/film.mp4"),
        "on its way by"
    );
    s.follow(chosen(1, true)).await;
    let now = on(&s, |n| n.made.is_some() && !n.loading).await;
    assert_eq!(
        now.made,
        Some("the subtitles have to be drawn into the picture")
    );
    assert_eq!(now.at, 630.0);
    let sent = tv.lock().unwrap().uri.clone();
    assert!(sent.ends_with("/made0.mp4"), "{sent}");
    s.stop().await;
    assert_eq!(tv.lock().unwrap().asked.last().unwrap(), "Stop");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_television_that_does_not_say_how_loud_it_is_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (tv, device) = found().await;
    tv.lock().unwrap().volume = String::new();
    let s = on_stage(device, dir.path()).await;
    on(&s, |n| !n.loading).await;
    assert!(s.now().volume.is_none() && !s.volume(100.0).await && !s.mute(true).await);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let asked = tv.lock().unwrap().asked.clone();
    assert!(!asked.iter().any(|a| a == "SetVolume"), "{asked:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_film_that_cannot_play_there_comes_back_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (tv, device) = found().await;
    {
        // It says it took the film, and never fetches it: what a closed firewall looks like from here.
        let mut t = tv.lock().unwrap();
        t.refuses = Some("Transition not available");
    }
    let s = on_stage(device.clone(), dir.path()).await;
    let now = on(&s, |n| n.over.is_some()).await;
    let Some(Over::Failed(why)) = now.over else {
        panic!("{now:?}")
    };
    assert!(why.contains("Windows Firewall"), "{why}");
    // One that came for it, and is then switched off.
    {
        let mut t = tv.lock().unwrap();
        (t.refuses, t.fetches) = (None, true);
    }
    let s = on_stage(device, dir.path()).await;
    on(&s, |n| !n.loading).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    tv.lock().unwrap().off = true;
    let now = on(&s, |n| n.over.is_some()).await;
    let gone = "Living & dining is not answering.";
    assert_eq!(now.over, Some(Over::Failed(gone.into())));
}
