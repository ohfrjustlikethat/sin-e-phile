//! A DLNA television made here: it answers a search, describes itself, takes a film's address, fetches from it, and says
//! where it is. Everything the app does with a real one goes over real sockets, on loopback.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sinephile_cast::plan::Abilities;
use sinephile_cast::{connect, ssdp, Device, Do, Load, Phase, Remote};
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
        "Play" => { t.state = "PLAYING".into(); String::new() }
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
    assert_eq!(s.length, Some(5400.0));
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
