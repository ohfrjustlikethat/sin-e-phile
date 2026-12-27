//! A Chromecast driven over its own protocol (CASTV2): small messages over TLS, each on a named channel. The receiver
//! app is Google's own default one, which plays an address, so nothing of ours is registered with anybody.
//!
//! **Its certificate proves nothing and is not asked to.** Every Chromecast signs its own; only Google's senders can
//! check it. So the connection is private from a passer-by and no more, and nothing secret is sent over it: the film's
//! address works only for that device (`sinephile_torrent::server`).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio::time::{interval, timeout, Instant, MissedTickBehavior};

use crate::plan::Abilities;
use crate::{said, CastError, Device, Do, Load, Phase, Remote, Seen};

const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const MEDIA: &str = "urn:x-cast:com.google.cast.media";
/// Google's default media receiver.
const APP: &str = "CC1AD845";
const US: &str = "sender-0";
const IT: &str = "receiver-0";
/// The protocol's own limit on one message.
const MAX_MESSAGE: usize = 64 * 1024;
const PATIENCE: Duration = Duration::from_secs(6);
/// Silence before it is said to be gone: it is asked every five seconds whether it is there.
const SILENCE: Duration = Duration::from_secs(20);
const TO_START: Duration = Duration::from_secs(25);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Message {
    pub from: String,
    pub to: String,
    pub channel: String,
    pub text: String,
}

/// A protocol-buffers message with six fields, written by hand: the whole library is not worth one message.
pub(crate) fn encode(m: &Message) -> Vec<u8> {
    fn varint(out: &mut Vec<u8>, mut n: usize) {
        while n > 0x7F {
            out.push(n as u8 | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
    }
    let mut body = vec![0x08, 0]; // protocol_version = CASTV2_1_0
    for (field, text) in [(2u8, &m.from), (3, &m.to), (4, &m.channel)] {
        body.push(field << 3 | 2);
        varint(&mut body, text.len());
        body.extend_from_slice(text.as_bytes());
    }
    body.extend_from_slice(&[0x28, 0]); // payload_type = STRING
    body.push(6 << 3 | 2);
    varint(&mut body, m.text.len());
    body.extend_from_slice(m.text.as_bytes());
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend(body);
    out
}

/// The message in a frame's body. None when it is not one, or carries bytes (a device's own certificate talk).
pub(crate) fn decode(mut body: &[u8]) -> Option<Message> {
    fn varint(body: &mut &[u8]) -> Option<usize> {
        let mut n = 0usize;
        for shift in (0..35).step_by(7) {
            let (&b, rest) = body.split_first()?;
            *body = rest;
            n |= usize::from(b & 0x7F) << shift;
            if b < 0x80 {
                return Some(n);
            }
        }
        None
    }
    let mut out = Message {
        from: String::new(),
        to: String::new(),
        channel: String::new(),
        text: String::new(),
    };
    while !body.is_empty() {
        let tag = varint(&mut body)?;
        match tag & 7 {
            0 => {
                varint(&mut body)?;
            }
            2 => {
                let len = varint(&mut body)?;
                let (one, rest) = (body.get(..len)?, body.get(len..)?);
                let text = String::from_utf8_lossy(one).into_owned();
                match tag >> 3 {
                    2 => out.from = text,
                    3 => out.to = text,
                    4 => out.channel = text,
                    6 => out.text = text,
                    _ => {}
                }
                body = rest;
            }
            _ => return None,
        }
    }
    (!out.channel.is_empty()).then_some(out)
}

/// Any certificate will do: see the module's own words.
#[derive(Debug)]
struct Whoever(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for Whoever {
    fn verify_server_cert(
        &self,
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &rustls::pki_types::ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// What one of its model plays, as Google says.
pub fn abilities(device: &Device) -> Abilities {
    Abilities::chromecast(&device.model)
}

pub(crate) async fn connect(device: &Device, port: u16) -> Result<Remote, CastError> {
    let gone = |e: String| {
        tracing::info!(device = %device.name, error = %e, "chromecast not reached");
        CastError::Gone(device.name.clone())
    };
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| gone(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Whoever(provider)))
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::IpAddress(std::net::IpAddr::V4(device.ip).into());
    let open = async {
        let tcp = TcpStream::connect((device.ip, port)).await?;
        tcp.set_nodelay(true)?;
        tokio_rustls::TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
    };
    let socket = timeout(PATIENCE, open)
        .await
        .map_err(|e| gone(e.to_string()))?
        .map_err(|e| gone(e.to_string()))?;
    let (asks, asked) = mpsc::channel(16);
    let (tell, seen) = watch::channel(Seen::default());
    let screen = Screen {
        name: device.name.clone(),
        tell,
        now: Seen::default(),
        next: 1,
        app: None,
        session: None,
        load: None,
        since: Instant::now(),
        started: false,
        heard: Instant::now(),
    };
    tokio::spawn(screen.drive(socket, asked));
    Ok(Remote::new(asks, seen))
}

struct Screen {
    name: String,
    tell: watch::Sender<Seen>,
    now: Seen,
    /// The next request's number.
    next: u64,
    /// The receiver app's own address, once it runs.
    app: Option<String>,
    /// The film it is playing, as it numbers it.
    session: Option<i64>,
    load: Option<Load>,
    since: Instant,
    started: bool,
    heard: Instant,
}

/// Whole frames off the wire, in a task of their own: a read given up half-way would lose its place in the stream.
fn frames<R: AsyncRead + Unpin + Send + 'static>(mut from: R) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(32);
    tokio::spawn(async move {
        loop {
            let Ok(len) = from.read_u32().await else {
                return;
            };
            if len as usize > MAX_MESSAGE {
                return;
            }
            let mut body = vec![0; len as usize];
            if from.read_exact(&mut body).await.is_err() {
                return;
            }
            if let Some(m) = decode(&body) {
                if tx.send(m).await.is_err() {
                    return;
                }
            }
        }
    });
    rx
}

impl Screen {
    async fn drive<S>(mut self, socket: S, mut asked: mpsc::Receiver<Do>)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let (read, mut write) = tokio::io::split(socket);
        let mut frames = frames(read);
        let mut tick = interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut ticks = 0u32;
        let mut out = vec![
            say(IT, CONNECTION, json!({"type": "CONNECT"})),
            self.ask(IT, RECEIVER, json!({"type": "GET_STATUS"})),
        ];
        loop {
            for m in out.drain(..) {
                if write.write_all(&encode(&m)).await.is_err() {
                    self.fail(format!("{} is not answering", self.name));
                    self.tell.send_replace(self.now.clone());
                    return;
                }
            }
            self.tell.send_replace(self.now.clone());
            tokio::select! {
                ask = asked.recv() => match ask {
                    None => return,
                    Some(Do::Stop) => {
                        // The app is closed, so the television goes back to what it shows by itself.
                        for m in [self.ask(IT, RECEIVER, json!({"type": "STOP"})), say(IT, CONNECTION, json!({"type": "CLOSE"}))] {
                            let _ = write.write_all(&encode(&m)).await;
                        }
                        let _ = write.shutdown().await;
                        return;
                    }
                    Some(what) => out = self.obey(what),
                },
                m = frames.recv() => match m {
                    Some(m) => { self.heard = Instant::now(); out = self.hear(&m); }
                    None => {
                        self.fail(format!("{} is not answering", self.name));
                        self.tell.send_replace(self.now.clone());
                        return;
                    }
                },
                _ = tick.tick() => {
                    ticks += 1;
                    out = self.each_second(ticks);
                }
            }
        }
    }

    /// A numbered request.
    fn ask(&mut self, to: &str, channel: &str, mut what: Value) -> Message {
        what["requestId"] = json!(self.next);
        self.next += 1;
        say(to, channel, what)
    }

    fn fail(&mut self, why: String) {
        self.now.phase = Phase::Failed(why);
        self.load = None;
    }

    fn each_second(&mut self, ticks: u32) -> Vec<Message> {
        let mut out = Vec::new();
        if self.heard.elapsed() > SILENCE {
            self.fail(format!("{} is not answering", self.name));
            return out;
        }
        if ticks.is_multiple_of(5) {
            out.push(say(IT, HEARTBEAT, json!({"type": "PING"})));
        }
        if self.load.is_some() && !self.started && self.since.elapsed() > TO_START {
            self.fail("it did not start".into());
            return out;
        }
        // It says where it is only when something changes.
        if let (Some(app), true) = (self.app.clone(), self.session.is_some()) {
            out.push(self.ask(&app, MEDIA, json!({"type": "GET_STATUS"})));
        }
        out
    }

    fn obey(&mut self, what: Do) -> Vec<Message> {
        match what {
            Do::Load(load) => {
                self.now = Seen {
                    phase: Phase::Loading,
                    at: load.offset + load.start,
                    length: load.length,
                    volume: self.now.volume,
                };
                (self.started, self.session, self.since) = (false, None, Instant::now());
                self.load = Some(load);
                match self.app.clone() {
                    Some(app) => vec![self.film(&app)],
                    None => vec![self.ask(IT, RECEIVER, json!({"type": "LAUNCH", "appId": APP}))],
                }
            }
            Do::Play => self.media("PLAY", json!({})),
            Do::Pause => self.media("PAUSE", json!({})),
            Do::Seek(to) => {
                let offset = self.load.as_ref().map_or(0.0, |l| l.offset);
                self.now.at = to;
                self.media("SEEK", json!({"currentTime": (to - offset).max(0.0)}))
            }
            Do::Volume(v) => {
                let level = json!({"level": v.clamp(0.0, 1.0)});
                vec![self.ask(IT, RECEIVER, json!({"type": "SET_VOLUME", "volume": level}))]
            }
            Do::Stop => Vec::new(),
        }
    }

    /// Something asked of the film playing. Nothing before there is one.
    fn media(&mut self, kind: &str, mut with: Value) -> Vec<Message> {
        let (Some(app), Some(session)) = (self.app.clone(), self.session) else {
            return Vec::new();
        };
        with["type"] = json!(kind);
        with["mediaSessionId"] = json!(session);
        vec![self.ask(&app, MEDIA, with)]
    }

    fn film(&mut self, app: &str) -> Message {
        let load = self.load.clone().expect("a film to load");
        let mut media = json!({
            "contentId": load.url,
            "contentType": load.content_type,
            "streamType": "BUFFERED",
            "metadata": {"metadataType": 0, "title": load.title},
        });
        if let Some(length) = load.length {
            media["duration"] = json!(length - load.offset);
        }
        let mut what = json!({"type": "LOAD", "autoplay": true, "currentTime": load.start});
        if let Some(words) = &load.subtitles {
            media["tracks"] = json!([{
                "trackId": 1, "type": "TEXT", "subtype": "SUBTITLES", "trackContentId": words,
                "trackContentType": "text/vtt", "name": "Subtitles", "language": "en",
            }]);
            what["activeTrackIds"] = json!([1]);
        }
        what["media"] = media;
        self.ask(app, MEDIA, what)
    }

    fn hear(&mut self, m: &Message) -> Vec<Message> {
        let Ok(v) = serde_json::from_str::<Value>(&m.text) else {
            return Vec::new();
        };
        match (m.channel.as_str(), v["type"].as_str().unwrap_or_default()) {
            (HEARTBEAT, "PING") => vec![say(&m.from, HEARTBEAT, json!({"type": "PONG"}))],
            (RECEIVER, "RECEIVER_STATUS") => self.receiver(&v["status"]),
            (RECEIVER, "LAUNCH_ERROR") => {
                self.fail("it could not open its player".into());
                Vec::new()
            }
            // The receiver app was closed under us: by its own remote, or by another phone in the house.
            (CONNECTION, "CLOSE") if Some(&m.from) == self.app.as_ref() => {
                self.closed();
                Vec::new()
            }
            (MEDIA, "MEDIA_STATUS") => {
                self.status(&v["status"][0]);
                Vec::new()
            }
            (MEDIA, "LOAD_FAILED" | "LOAD_CANCELLED") if !self.started && self.load.is_some() => {
                self.fail("it cannot play this kind of file".into());
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn closed(&mut self) {
        (self.app, self.session) = (None, None);
        if self.load.take().is_some() {
            self.now.phase = Phase::Taken;
        }
    }

    fn receiver(&mut self, status: &Value) -> Vec<Message> {
        if let Some(level) = status["volume"]["level"].as_f64() {
            self.now.volume = Some(level.clamp(0.0, 1.0));
        }
        let ours = status["applications"]
            .as_array()
            .and_then(|a| a.iter().find(|a| a["appId"] == APP))
            .and_then(|a| a["transportId"].as_str())
            .map(str::to_string);
        match (ours, &self.app) {
            (Some(new), old) if old.as_ref() != Some(&new) => {
                self.app = Some(new.clone());
                let mut out = vec![say(&new, CONNECTION, json!({"type": "CONNECT"}))];
                if self.load.is_some() {
                    out.push(self.film(&new));
                }
                out
            }
            (None, Some(_)) => {
                self.closed();
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn status(&mut self, s: &Value) {
        let Some(load) = self.load.clone() else {
            return;
        };
        let Some(session) = s["mediaSessionId"].as_i64() else {
            return;
        };
        // One that was playing something else says so before it says anything of ours.
        if let Some(url) = s["media"]["contentId"].as_str() {
            if url != load.url {
                if self.started {
                    self.now.phase = Phase::Taken;
                    self.load = None;
                }
                return;
            }
        }
        self.session = Some(session);
        if let Some(at) = s["currentTime"].as_f64() {
            self.now.at = load.offset + at;
        }
        if load.length.is_none() {
            self.now.length = s["media"]["duration"].as_f64().or(self.now.length);
        }
        match s["playerState"].as_str().unwrap_or_default() {
            "PLAYING" => (self.now.phase, self.started) = (Phase::Playing, true),
            "PAUSED" => (self.now.phase, self.started) = (Phase::Paused, true),
            "IDLE" => match s["idleReason"].as_str().unwrap_or_default() {
                "FINISHED" => {
                    self.now.phase = Phase::Ended;
                    (self.load, self.session) = (None, None);
                }
                "ERROR" => self.fail("it cannot play this kind of file".into()),
                "CANCELLED" | "INTERRUPTED" if self.started => {
                    self.now.phase = Phase::Taken;
                    (self.load, self.session) = (None, None);
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn say(to: &str, channel: &str, what: Value) -> Message {
    Message {
        from: US.into(),
        to: said(to, 128),
        channel: channel.into(),
        text: what.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_written_and_read_as_protocol_buffers() {
        let m = say(
            IT,
            RECEIVER,
            json!({"type": "GET_STATUS", "long": "x".repeat(300)}),
        );
        let bytes = encode(&m);
        assert_eq!(
            u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize,
            bytes.len() - 4
        );
        // Version 0, then the sender's name in field 2, as the published schema has them.
        assert_eq!(&bytes[4..16], b"\x08\x00\x12\x08sender-0");
        assert_eq!(decode(&bytes[4..]), Some(m));
        for cut in 4..bytes.len() - 1 {
            let _ = decode(&bytes[4..cut]);
        }
        assert_eq!(decode(b"\x0f\x00"), None);
        assert_eq!(
            decode(b"\x22\xff\xff\xff\xff\x7f"),
            None,
            "a length past the end"
        );
    }
}
