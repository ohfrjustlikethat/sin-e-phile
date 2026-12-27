//! The film on its way to another screen: one server for that one device (`sinephile_torrent::server`), and whichever
//! of the two ways it goes, as the file is or converted as it is watched.

use std::io;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sinephile_player::make::{make, Drawn, Recipe, Wrapping};
use sinephile_torrent::server::{Flow, OpenFuture, Source, StreamServer};
use tokio::io::AsyncWriteExt;

use crate::plan::{Why, MADE_HEIGHT};
use crate::session::Kitchen;
use crate::Load;

/// The film to send, as the player here has it open.
pub struct Film {
    /// What the player opened: a file, or an address.
    pub target: String,
    pub title: String,
    pub length: Option<f64>,
    /// The file itself, if it can be sent as it is.
    pub whole: Option<Arc<dyn Source>>,
    pub hdr: bool,
}

/// What the person chose to hear and read.
#[derive(Debug, Clone, Default)]
pub struct Choice {
    /// The sound, by the player's number.
    pub audio: Option<i64>,
    /// The subtitles, to be drawn into a converted picture.
    pub subtitles: Option<Drawn>,
    /// Seconds they are moved by.
    pub subtitle_delay: f64,
    /// The same as WebVTT, for a Chromecast to draw over a picture that is sent as it is.
    pub words: Option<String>,
}

pub struct Table {
    server: StreamServer,
    film: Film,
    choice: Mutex<Choice>,
    /// What the device calls what a converted film is sent as.
    made_as: &'static str,
    dll: PathBuf,
    /// Each converted copy has an address of its own: a screen must not take the last one for this one.
    count: AtomicU64,
}

impl Table {
    /// Lay the film out for the device at `guest`, which sees this PC at `here`.
    pub async fn lay(
        film: Film,
        choice: Choice,
        made_as: &'static str,
        dll: PathBuf,
        here: Ipv4Addr,
        guest: Ipv4Addr,
    ) -> io::Result<Arc<Self>> {
        Ok(Arc::new(Self {
            server: StreamServer::start_for(here, guest).await?,
            film,
            choice: Mutex::new(choice),
            made_as,
            dll,
            count: AtomicU64::new(0),
        }))
    }

    /// Another sound, or other subtitles, for the next time the film is sent.
    pub fn choose(&self, choice: Choice) {
        *self.choice.lock().expect("choice") = choice;
    }

    /// Whether the device ever asked for anything: one that was told to play and never did was kept from it.
    pub fn was_asked(&self) -> bool {
        self.server.was_asked()
    }

    fn chosen(&self) -> Choice {
        self.choice.lock().expect("choice").clone()
    }
}

impl Kitchen for Table {
    fn as_it_is(&self, content_type: &str, start: f64) -> Load {
        let Some(whole) = self.film.whole.clone() else {
            return self.made(Why::Container, start);
        };
        // Some televisions go by the name and some by what the server says: both are the device's own word for it.
        let name = match content_type {
            "video/mp4" => "film.mp4",
            "video/webm" => "film.webm",
            "video/mp2t" | "video/vnd.dlna.mpeg-tts" => "film.ts",
            "video/mpeg" => "film.mpg",
            "video/x-msvideo" | "video/avi" | "video/divx" => "film.avi",
            _ => "film.mkv",
        };
        let named = Named {
            whole,
            content_type: content_type.into(),
        };
        let words = self.chosen().words.map(|text| {
            let words = Words(text.into_bytes().into());
            self.server.publish("words.vtt", Arc::new(words))
        });
        Load {
            url: self.server.publish(name, Arc::new(named)),
            content_type: content_type.into(),
            title: self.film.title.clone(),
            length: self.film.length,
            start,
            offset: 0.0,
            seekable: true,
            subtitles: words,
        }
    }

    fn made(&self, why: Why, from: f64) -> Load {
        let choice = self.chosen();
        let (wrapping, end) = match self.made_as {
            "video/mp4" => (Wrapping::Mp4, "mp4"),
            _ => (Wrapping::Ts, "ts"),
        };
        let recipe = Recipe {
            source: self.film.target.clone(),
            from,
            wrapping,
            audio: choice.audio,
            subtitles: choice.subtitles,
            subtitle_delay: choice.subtitle_delay,
            height: MADE_HEIGHT,
            hdr: self.film.hdr,
        };
        tracing::info!(?why, from, "converting for another screen");
        let count = self.count.fetch_add(1, Ordering::SeqCst);
        let making = Making {
            recipe,
            content_type: self.made_as,
            dll: self.dll.clone(),
        };
        Load {
            url: self
                .server
                .publish_flow(&format!("made{count}.{end}"), Arc::new(making)),
            content_type: self.made_as.into(),
            title: self.film.title.clone(),
            length: self.film.length,
            start: 0.0,
            offset: from,
            seekable: false,
            subtitles: None,
        }
    }
}

struct Named {
    whole: Arc<dyn Source>,
    content_type: String,
}

impl Source for Named {
    fn len(&self) -> u64 {
        self.whole.len()
    }
    fn content_type(&self) -> &str {
        &self.content_type
    }
    fn open(&self, from: u64) -> OpenFuture<'_> {
        self.whole.open(from)
    }
}

struct Words(Arc<[u8]>);

impl Source for Words {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }
    fn content_type(&self) -> &str {
        "text/vtt"
    }
    fn open(&self, from: u64) -> OpenFuture<'_> {
        let rest = self.0[(from as usize).min(self.0.len())..].to_vec();
        Box::pin(async move { Ok(Box::new(io::Cursor::new(rest)) as _) })
    }
}

struct Making {
    recipe: Recipe,
    content_type: &'static str,
    dll: PathBuf,
}

impl Flow for Making {
    fn content_type(&self) -> &str {
        self.content_type
    }
    fn open(&self) -> OpenFuture<'_> {
        Box::pin(async move { Ok(Box::new(make(&self.dll, &self.recipe).await?) as _) })
    }
}

/// A film at a web address, passed on as it comes. The device is never given the address: it may be as private as a
/// password, and the device is a stranger's.
pub struct Far {
    client: reqwest::Client,
    url: String,
    len: u64,
}

impl Far {
    /// None when the server there does not give parts of a file: such a film can only be converted.
    pub async fn reach(url: &str) -> Option<Self> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .build()
            .ok()?;
        let asked = client.get(url).header("Range", "bytes=0-0").send();
        let answer = tokio::time::timeout(Duration::from_secs(15), asked)
            .await
            .ok()?
            .ok()?;
        if answer.status() != reqwest::StatusCode::PARTIAL_CONTENT {
            return None;
        }
        let said = answer.headers().get("Content-Range")?.to_str().ok()?;
        let len = said.rsplit('/').next()?.parse().ok()?;
        Some(Self {
            client,
            url: url.into(),
            len,
        })
    }
}

impl Source for Far {
    fn len(&self) -> u64 {
        self.len
    }
    fn content_type(&self) -> &str {
        "application/octet-stream"
    }
    fn open(&self, from: u64) -> OpenFuture<'_> {
        Box::pin(async move {
            let range = format!("bytes={from}-");
            let asked = self.client.get(&self.url).header("Range", range).send();
            // Its address is not said, in an error or anywhere.
            let odd = |e: reqwest::Error| io::Error::other(e.without_url().to_string());
            let mut answer = asked.await.map_err(odd)?;
            if answer.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                return Err(io::Error::other(format!("answered {}", answer.status())));
            }
            let (mut to, reader) = tokio::io::duplex(256 * 1024);
            tokio::spawn(async move {
                // Ends when either end does: a device that stops reading closes its side.
                while let Ok(Some(some)) = answer.chunk().await {
                    if to.write_all(&some).await.is_err() {
                        return;
                    }
                }
            });
            Ok(Box::new(reader) as _)
        })
    }
}
