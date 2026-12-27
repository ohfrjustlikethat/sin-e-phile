//! A television to try the app against, when there is none in the house: it is found on the network like any other, and
//! really plays what it is sent, with the player the app ships and no window. What it is asked and where it is are
//! printed.
//!
//! `cargo run -p sinephile-cast --example television [name] [mkv]`. With `mkv` it says it opens Matroska files too, and
//! is then sent them as they are; without, they reach it converted.

use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sinephile_player::{dll_path, Options, Player};
use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

struct Tv {
    name: String,
    sink: String,
    player: Player,
    uri: Mutex<String>,
}

fn field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let after = text.split_once(&format!("<{name}>"))?.1;
    Some(after.split_once('<')?.0)
}

fn clock(s: f64) -> String {
    let s = s as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn seconds(clock: &str) -> f64 {
    let part = |p: &str| p.parse::<f64>().unwrap_or(0.0);
    clock.split(':').fold(0.0, |all, p| all * 60.0 + part(p))
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.first().cloned().unwrap_or("Living room".into());
    let mut sink = "http-get:*:video/mp4:*,http-get:*:video/mp2t:*".to_string();
    if args.iter().any(|a| a == "mkv") {
        sink.push_str(",http-get:*:video/x-matroska:*");
    }
    let here = *sinephile_cast::addresses().first().expect("a home network");
    let options = Options {
        wid: None,
        headless: true,
        hwdec: false,
        cache_dir: None,
        hdr_display: false,
        hdr_peak_detect: false,
    };
    let tv = Arc::new(Tv {
        name,
        sink,
        player: Player::new(&dll_path(), &options).expect("libmpv"),
        uri: Mutex::default(),
    });
    let door = TcpListener::bind((here, 0)).await.expect("a port");
    let at = door.local_addr().expect("its address");
    println!("{} at http://{at}/tv.xml", tv.name);
    tokio::spawn(found(here, format!("http://{at}/tv.xml")));
    let watched = tv.clone();
    tokio::spawn(async move {
        let mut last = String::new();
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let s = watched.player.state();
            let round = |v: Option<f64>| v.map(|v| v.round());
            let now = format!(
                "{:?} of {:?}, paused {}, started {}",
                round(s.position),
                round(s.duration),
                s.paused,
                s.started
            );
            if now != last {
                println!("  {now}");
                last = now;
            }
        }
    });
    while let Ok((socket, _)) = door.accept().await {
        tokio::spawn(answer(socket, tv.clone()));
    }
}

/// Answer whoever asks the network for televisions.
async fn found(here: Ipv4Addr, place: String) {
    let everyone = Ipv4Addr::new(239, 255, 255, 250);
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).expect("a socket");
    // Windows has a listener of its own here.
    s.set_reuse_address(true).expect("shared");
    let port = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 1900);
    s.bind(&SockAddr::from(port)).expect("port 1900");
    s.join_multicast_v4(&everyone, &here).expect("the group");
    s.set_nonblocking(true).expect("async");
    let s = UdpSocket::from_std(s.into()).expect("tokio");
    let mut buf = [0u8; 2048];
    loop {
        let Ok((n, who)) = s.recv_from(&mut buf).await else {
            continue;
        };
        let ask = String::from_utf8_lossy(&buf[..n]);
        if ask.starts_with("M-SEARCH") && ask.contains("MediaRenderer:1") {
            let say = format!("HTTP/1.1 200 OK\r\nLOCATION: {place}\r\nST: x\r\n\r\n");
            let _ = s.send_to(say.as_bytes(), who).await;
        }
    }
}

async fn answer(mut s: TcpStream, tv: Arc<Tv>) {
    let mut buf = vec![0u8; 64 * 1024];
    let mut n = 0;
    let text = loop {
        match s.read(&mut buf[n..]).await {
            Ok(0) | Err(_) => return,
            Ok(m) => n += m,
        }
        let text = String::from_utf8_lossy(&buf[..n]).into_owned();
        if text.starts_with("GET") || text.contains("</s:Envelope>") {
            break text;
        }
    };
    let said = if text.starts_with("GET") {
        description(&tv)
    } else {
        control(&tv, &text)
    };
    let reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
        said.len()
    );
    let _ = s.write_all(reply.as_bytes()).await;
}

fn description(tv: &Tv) -> String {
    let services = ["AVTransport", "RenderingControl", "ConnectionManager"].map(|n| {
        format!(
            "<service><serviceType>urn:schemas-upnp-org:service:{n}:1</serviceType>\
             <controlURL>/control</controlURL></service>"
        )
    });
    format!(
        "<root><device><friendlyName>{0}</friendlyName><modelName>Stand-in</modelName><UDN>uuid:{0}</UDN>\
         <serviceList>{1}</serviceList></device></root>",
        tv.name,
        services.concat()
    )
}

fn control(tv: &Tv, text: &str) -> String {
    let action = text
        .split_once('#')
        .and_then(|(_, rest)| rest.split_once('"'))
        .map_or("", |(action, _)| action);
    let with = ["Target", "CurrentURI", "DesiredVolume"]
        .iter()
        .find_map(|name| field(text, name))
        .unwrap_or_default();
    if !action.starts_with("Get") {
        println!("{action} {with}");
    }
    let p = &tv.player;
    let mut uri = tv.uri.lock().expect("uri");
    let done = match action {
        "SetAVTransportURI" => {
            *uri = with.replace("&amp;", "&");
            Ok(())
        }
        "Play" if p.state().idle => p.load(&uri, None),
        "Play" => p.set_paused(false),
        "Pause" => p.set_paused(true),
        "Stop" => p.stop(),
        "SetVolume" => p.set_volume(with.parse().unwrap_or(50.0)),
        "Seek" => p.seek_to(seconds(with)),
        _ => Ok(()),
    };
    if let Err(e) = done {
        println!("  {e}");
    }
    let now = p.state();
    let state = match (now.idle, now.started, now.paused) {
        (true, ..) => "STOPPED",
        (_, _, true) => "PAUSED_PLAYBACK",
        (_, true, _) => "PLAYING",
        _ => "TRANSITIONING",
    };
    format!(
        "<e><Sink>{}</Sink><CurrentTransportState>{state}</CurrentTransportState>\
         <CurrentTransportStatus>OK</CurrentTransportStatus><RelTime>{}</RelTime><TrackDuration>{}</TrackDuration>\
         <TrackURI>{}</TrackURI><CurrentVolume>{:.0}</CurrentVolume></e>",
        tv.sink,
        clock(now.position.unwrap_or(0.0)),
        clock(now.duration.unwrap_or(0.0)),
        uri.replace('&', "&amp;"),
        now.volume
    )
}
