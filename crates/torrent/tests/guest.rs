//! The server for a film sent to another screen (Phase 27): one device is answered, and nobody else.

use std::io;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use sinephile_torrent::server::{DiskFile, Flow, OpenFuture, StreamServer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpSocket;

const TV: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 1);
/// Another device of the house. Windows gives this PC the whole of 127/8.
const PHONE: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);

/// Everything that comes back to one request, sent from one address.
async fn ask(from: Ipv4Addr, url: &str, request: &str) -> io::Result<String> {
    let (host, path) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    let socket = TcpSocket::new_v4()?;
    socket.bind((from, 0).into())?;
    let mut s = socket.connect(host.parse().unwrap()).await?;
    let request = request.replace("PATH", &format!("/{path}"));
    s.write_all(request.as_bytes()).await?;
    let mut out = Vec::new();
    s.read_to_end(&mut out).await?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

struct Made(AtomicUsize);

impl Flow for Made {
    fn content_type(&self) -> &str {
        "video/mp4"
    }
    fn open(&self) -> OpenFuture<'_> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(Box::new(&b"a film, made"[..]) as _) })
    }
}

const GET: &str = "GET PATH HTTP/1.1\r\nHost: a\r\nRange: bytes=2-5\r\n\r\n";

#[tokio::test]
async fn one_device_is_answered_and_no_other() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("film.mp4");
    std::fs::write(&file, b"0123456789").unwrap();
    // As the player here has it, on the server only this PC reaches, and handed to the other by its address.
    let here = StreamServer::start().await.unwrap();
    let own = here.publish(
        "film",
        Arc::new(DiskFile {
            path: file,
            len: 10,
        }),
    );
    assert!(here.source_at("http://127.0.0.1:9/wrong/film").is_none());

    let server = StreamServer::start_for(TV, TV).await.unwrap();
    let url = server.publish("film", here.source_at(&own).unwrap());
    assert!(!server.was_asked());
    let refused = ask(PHONE, &url, GET).await;
    assert!(
        refused.is_err() || refused.as_deref().is_ok_and(str::is_empty),
        "{refused:?}"
    );
    assert!(!server.was_asked());
    let got = ask(TV, &url, GET).await.unwrap();
    assert!(
        got.starts_with("HTTP/1.1 206") && got.ends_with("\r\n\r\n2345"),
        "{got}"
    );
    assert!(
        got.contains("Access-Control-Allow-Origin: *")
            && got.contains("transferMode.dlna.org: Streaming")
            && got.contains("contentFeatures.dlna.org: DLNA.ORG_OP=01;")
    );
    assert!(server.was_asked());
    // The player's own server says none of that to anybody.
    let got = ask(TV, &own, GET).await.unwrap();
    assert!(
        got.contains("206") && !got.contains("Access-Control") && !got.contains("dlna"),
        "{got}"
    );
    // A wrong token is nothing, for the television too.
    let guess = url.replace(url.split('/').nth(3).unwrap(), &"a".repeat(32));
    assert!(ask(TV, &guess, GET)
        .await
        .unwrap()
        .starts_with("HTTP/1.1 404"));
    assert!(StreamServer::start_for(Ipv4Addr::UNSPECIFIED, TV)
        .await
        .is_err());
}

#[tokio::test]
async fn a_film_being_made_is_sent_as_it_comes() {
    let server = StreamServer::start_for(TV, TV).await.unwrap();
    let made = Arc::new(Made(AtomicUsize::new(0)));
    let url = server.publish_flow("made", made.clone());
    let head = ask(TV, &url, &GET.replace("GET", "HEAD")).await.unwrap();
    assert!(
        head.starts_with("HTTP/1.1 200")
            && head.contains("Accept-Ranges: none")
            && head.contains("contentFeatures.dlna.org: DLNA.ORG_OP=00;"),
        "{head}"
    );
    assert_eq!(
        made.0.load(Ordering::SeqCst),
        0,
        "asked about, and not made"
    );
    let got = ask(TV, &url, GET).await.unwrap();
    assert!(
        got.contains("Transfer-Encoding: chunked")
            && got.ends_with("\r\n\r\nc\r\na film, made\r\n0\r\n\r\n"),
        "{got}"
    );
    let old = ask(TV, &url, &GET.replace("1.1", "1.0")).await.unwrap();
    assert!(
        !old.contains("chunked") && old.ends_with("\r\n\r\na film, made"),
        "{old}"
    );
    assert!(server.source_at(&url).is_none(), "nothing whole to hand on");
}
