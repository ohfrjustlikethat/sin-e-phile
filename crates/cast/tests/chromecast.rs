//! A Chromecast made here: found by multicast DNS's own packets, spoken to over TLS with a certificate it signed
//! itself, as every real one does.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use sinephile_cast::{connect, At, Device, Do, Kind, Load, Phase, Remote, Seen};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const MEDIA: &str = "urn:x-cast:com.google.cast.media";

/// What it was asked, by type; and a way to have it say something by itself.
struct Cast {
    device: Device,
    asked: Arc<Mutex<Vec<Value>>>,
    says: mpsc::Sender<(String, &'static str, Value)>,
}
/// Said on this channel, it is a message that claims to be two thousand million letters long.
const ENDLESS: &str = "endless";

fn frame(from: &str, channel: &str, what: &Value) -> Vec<u8> {
    let text = what.to_string();
    let mut b = vec![8, 0];
    for (field, s) in [(2u8, from), (3, "sender-0"), (4, channel)] {
        b.extend([field << 3 | 2, s.len() as u8]);
        b.extend(s.as_bytes());
    }
    b.extend([
        0x28,
        0,
        6 << 3 | 2,
        (text.len() & 0x7F) as u8 | 0x80,
        (text.len() >> 7) as u8,
    ]);
    b.extend(text.as_bytes());
    let mut out = (b.len() as u32).to_be_bytes().to_vec();
    out.extend(b);
    out
}

/// The JSON and where it was sent: read simply, since this end trusts what it is sent.
fn read(body: &[u8]) -> (String, Value) {
    let text = String::from_utf8_lossy(body);
    let json = &text[text.find('{').unwrap()..];
    let to = if text.contains("web-1") {
        "web-1"
    } else {
        "receiver-0"
    };
    (to.into(), serde_json::from_str(json).unwrap())
}

async fn chromecast(refuses: bool) -> Cast {
    let made = rcgen::generate_simple_self_signed(vec!["cast.example".into()]).unwrap();
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(made.signing_key.serialize_der().into());
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![made.cert.der().clone()], key)
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (says, mut say) = mpsc::channel::<(String, &'static str, Value)>(16);
    let log = asked.clone();
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let tls = tokio_rustls::TlsAcceptor::from(Arc::new(config))
            .accept(tcp)
            .await
            .unwrap();
        let (mut from, mut to) = tokio::io::split(tls);
        let (tx, mut frames) = mpsc::channel(16);
        tokio::spawn(async move {
            while let Ok(n) = from.read_u32().await {
                let mut b = vec![0; n as usize];
                if from.read_exact(&mut b).await.is_err() || tx.send(b).await.is_err() {
                    return;
                }
            }
        });
        let (mut running, mut film, mut at, mut state) = (false, Value::Null, 0.0, "PLAYING");
        loop {
            let (whom, what) = tokio::select! {
                Some((from, channel, what)) = say.recv() => {
                    if channel == ENDLESS {
                        let _ = to.write_all(&0x7FFF_FFFF_u32.to_be_bytes()).await;
                        continue;
                    }
                    let _ = to.write_all(&frame(&from, channel, &what)).await;
                    continue;
                }
                b = frames.recv() => match b { Some(b) => read(&b), None => return },
            };
            let kind = what["type"].as_str().unwrap().to_string();
            if kind != "GET_STATUS" {
                log.lock().unwrap().push(what.clone());
            }
            let reply = match (whom.as_str(), kind.as_str()) {
                ("receiver-0", "GET_STATUS" | "LAUNCH" | "SET_VOLUME") => {
                    running |= kind == "LAUNCH";
                    let level = what["volume"]["level"].as_f64().unwrap_or(0.5);
                    let apps = if running {
                        json!([{"appId": "CC1AD845", "transportId": "web-1", "sessionId": "s"}])
                    } else {
                        json!([])
                    };
                    Some((
                        RECEIVER,
                        json!({"type": "RECEIVER_STATUS", "requestId": what["requestId"], "status": {"applications": apps, "volume": {"level": level}}}),
                    ))
                }
                ("web-1", "LOAD") if refuses => Some((
                    MEDIA,
                    json!({"type": "LOAD_FAILED", "requestId": what["requestId"]}),
                )),
                ("web-1", "LOAD" | "PLAY" | "PAUSE" | "SEEK" | "GET_STATUS") => {
                    match kind.as_str() {
                        "LOAD" => {
                            film = what["media"].clone();
                            at = what["currentTime"].as_f64().unwrap();
                            state = "PLAYING";
                        }
                        "PAUSE" => state = "PAUSED",
                        "PLAY" => state = "PLAYING",
                        "SEEK" => at = what["currentTime"].as_f64().unwrap(),
                        _ => {}
                    }
                    Some((
                        MEDIA,
                        json!({"type": "MEDIA_STATUS", "status": [{"mediaSessionId": 7, "playerState": state, "currentTime": at, "media": film}]}),
                    ))
                }
                _ => None,
            };
            if let Some((channel, what)) = reply {
                let _ = to.write_all(&frame(&whom, channel, &what)).await;
            }
        }
    });
    let device = Device {
        id: "cast:x".into(),
        name: "Bedroom".into(),
        model: "Chromecast".into(),
        kind: Kind::Chromecast,
        ip: Ipv4Addr::LOCALHOST,
        at: At::Port(port),
    };
    Cast {
        device,
        asked,
        says,
    }
}

fn film() -> Load {
    Load {
        url: "http://127.0.0.1:9/t/film".into(),
        content_type: "video/mp4".into(),
        title: "Sunrise".into(),
        length: Some(5400.0),
        start: 30.0,
        offset: 0.0,
        seekable: true,
        subtitles: Some("http://127.0.0.1:9/t/words.vtt".into()),
    }
}

async fn until(r: &Remote, what: impl Fn(&Seen) -> bool) -> Seen {
    let mut seen = r.seen.clone();
    let waited = tokio::time::timeout(Duration::from_secs(8), seen.wait_for(|s| what(s))).await;
    let waited = waited.map(|s| s.expect("still driven").clone());
    waited.unwrap_or_else(|_| panic!("it stayed at {:?}", r.now()))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chromecast_is_launched_given_a_film_with_subtitles_and_driven() {
    let cast = chromecast(false).await;
    let r = connect(&cast.device).await.unwrap();
    assert!(r.ask(Do::Load(film())).await);
    let s = until(&r, |s| s.phase == Phase::Playing && s.at == 30.0).await;
    assert_eq!((s.length, s.volume), (Some(5400.0), Some(0.5)));
    {
        let asked = cast.asked.lock().unwrap();
        let load = asked.iter().find(|a| a["type"] == "LOAD").unwrap();
        assert_eq!(load["media"]["contentId"], film().url);
        assert_eq!(
            load["media"]["tracks"][0]["trackContentId"],
            film().subtitles.unwrap()
        );
        assert_eq!(
            (&load["activeTrackIds"], &load["media"]["duration"]),
            (&json!([1]), &json!(5400.0))
        );
        assert_eq!(asked.iter().filter(|a| a["type"] == "LAUNCH").count(), 1);
    }
    r.ask(Do::Pause).await;
    until(&r, |s| s.phase == Phase::Paused).await;
    r.ask(Do::Seek(1000.0)).await;
    until(&r, |s| s.at == 1000.0).await;
    r.ask(Do::Volume(0.2)).await;
    until(&r, |s| s.volume == Some(0.2)).await;
    // A film being converted: its own clock begins at nothing, and the film's does not.
    r.ask(Do::Load(Load {
        url: "http://127.0.0.1:9/t/made".into(),
        start: 0.0,
        offset: 1800.0,
        seekable: false,
        ..film()
    }))
    .await;
    until(&r, |s| s.phase == Phase::Playing && s.at == 1800.0).await;
    let left = cast
        .asked
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|a| a["type"] == "LOAD")
        .unwrap()["media"]["duration"]
        .clone();
    assert_eq!(left, json!(3600.0));

    // It asks whether we are there, and we are.
    cast.says
        .send((
            "receiver-0".into(),
            "urn:x-cast:com.google.cast.tp.heartbeat",
            json!({"type": "PING"}),
        ))
        .await
        .unwrap();
    let done = json!({"type": "MEDIA_STATUS", "status": [{"mediaSessionId": 7, "playerState": "IDLE", "idleReason": "FINISHED"}]});
    cast.says.send(("web-1".into(), MEDIA, done)).await.unwrap();
    until(&r, |s| s.phase == Phase::Ended).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(cast
        .asked
        .lock()
        .unwrap()
        .iter()
        .any(|a| a["type"] == "PONG"));
}

#[tokio::test(flavor = "multi_thread")]
async fn another_phone_closing_it_is_seen_and_so_is_one_that_will_not_play() {
    let cast = chromecast(false).await;
    let r = connect(&cast.device).await.unwrap();
    r.ask(Do::Load(film())).await;
    until(&r, |s| s.phase == Phase::Playing).await;
    cast.says
        .send((
            "receiver-0".into(),
            RECEIVER,
            json!({"type": "RECEIVER_STATUS", "status": {"applications": []}}),
        ))
        .await
        .unwrap();
    until(&r, |s| s.phase == Phase::Taken).await;

    // Or it is given something else to play, by whoever else is in the room.
    let cast = chromecast(false).await;
    let r = connect(&cast.device).await.unwrap();
    r.ask(Do::Load(film())).await;
    until(&r, |s| s.phase == Phase::Playing).await;
    let other = json!({"type": "MEDIA_STATUS", "status": [{"mediaSessionId": 8, "playerState": "PLAYING", "currentTime": 3.0, "media": {"contentId": "http://other.example/a.mp4"}}]});
    cast.says
        .send(("web-1".into(), MEDIA, other))
        .await
        .unwrap();
    until(&r, |s| s.phase == Phase::Taken).await;

    let cast = chromecast(true).await;
    let r = connect(&cast.device).await.unwrap();
    r.ask(Do::Load(film())).await;
    until(
        &r,
        |s| matches!(&s.phase, Phase::Failed(w) if w.contains("cannot play")),
    )
    .await;
    // Told to stop, it closes its player and lets the television go.
    r.ask(Do::Stop).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let last = cast
        .asked
        .lock()
        .unwrap()
        .iter()
        .rev()
        .take(2)
        .map(|a| a["type"].clone())
        .collect::<Vec<_>>();
    assert_eq!(last, [json!("CLOSE"), json!("STOP")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_claims_a_message_without_end_is_hung_up_on() {
    let cast = chromecast(false).await;
    let r = connect(&cast.device).await.unwrap();
    r.ask(Do::Load(film())).await;
    until(&r, |s| s.phase == Phase::Playing).await;
    cast.says
        .send((String::new(), ENDLESS, Value::Null))
        .await
        .unwrap();
    // At once, rather than after it has said nothing for twenty seconds.
    let mut seen = r.seen.clone();
    let over = async { while seen.changed().await.is_ok() {} };
    tokio::time::timeout(Duration::from_secs(3), over)
        .await
        .expect("still listening to it");
}

#[tokio::test]
async fn one_that_is_off_is_said_to_be() {
    let mut device = chromecast(false).await.device;
    device.at = At::Port(9);
    let e = connect(&device).await.err().unwrap();
    assert_eq!(e.to_string(), "Bedroom is not answering");
}
