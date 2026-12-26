//! Asking a service for its list, its guide and its channels. What goes wrong is said in a person's words, and never
//! with the address in them: it has their password in it.

use std::path::Path;
use std::time::{Duration, Instant};

use reqwest::{Client, Response};
use url::Url;

use crate::answer::{Answer, FIRST, PATIENCE};
use crate::plays::Play;
use crate::quality::{self, Size};

/// No list is longer than this: 100,000 channels are 30 MB.
const LIST_MOST: usize = 96 << 20;
/// A guide, packed or not. It is written to the disk as it comes and read from there.
const GUIDE_MOST: u64 = 1 << 30;
/// A list of sizes is a few lines. It is waited for less long than a channel is: without it the channel still plays.
const SIZES_MOST: usize = 256 << 10;
const SIZES_PATIENCE: Duration = Duration::from_secs(3);
/// How long a line is measured for, and how much of a piece is enough to tell.
const LINE_PATIENCE: Duration = Duration::from_secs(4);
const LINE_ENOUGH: usize = 4 << 20;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Trouble {
    #[error("that address could not be found")]
    NoHost,
    #[error("it did not answer")]
    Silent,
    #[error("the service refused it: check the address, the name and the password")]
    Refused,
    #[error("there is nothing at that address")]
    Missing,
    #[error("the service has a fault of its own (it said {0})")]
    Fault(u16),
    #[error("it is far larger than a list of channels")]
    TooLarge,
    #[error("the connection was lost")]
    Lost,
    #[error("it could not be written to this PC: {0}")]
    Disk(String),
}

/// One for the app's life. Services move their lists about, so a few redirects are followed.
pub fn client() -> Client {
    Client::builder()
        .user_agent(concat!("sin-e-phile/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .build()
        .expect("a client with no TLS backend cannot be built")
}

fn trouble(e: &reqwest::Error) -> Trouble {
    if e.is_timeout() {
        Trouble::Silent
    } else if e.is_connect() {
        // A name that is not there and a PC that does not answer are one kind of error; only the text tells them apart.
        let said = format!("{e:?}").to_lowercase();
        if said.contains("dns") || said.contains("no such host") {
            Trouble::NoHost
        } else {
            Trouble::Silent
        }
    } else {
        Trouble::Lost
    }
}

fn accepted(answer: Response) -> Result<Response, Trouble> {
    match answer.status().as_u16() {
        200..=299 => Ok(answer),
        401 | 403 => Err(Trouble::Refused),
        404 | 410 => Err(Trouble::Missing),
        status => Err(Trouble::Fault(status)),
    }
}

/// The whole of a small thing.
async fn whole(mut answer: Response, most: usize) -> Result<Vec<u8>, Trouble> {
    let mut out = Vec::new();
    while let Some(part) = answer.chunk().await.map_err(|e| trouble(&e))? {
        if out.len() + part.len() > most {
            return Err(Trouble::TooLarge);
        }
        out.extend_from_slice(&part);
    }
    Ok(out)
}

/// A list of channels, or a service's answer.
pub async fn list(client: &Client, address: &str) -> Result<Vec<u8>, Trouble> {
    let answer = client.get(address).send().await.map_err(|e| trouble(&e))?;
    whole(accepted(answer)?, LIST_MOST).await
}

/// A guide, to a file.
pub async fn guide(client: &Client, address: &str, into: &Path) -> Result<(), Trouble> {
    use tokio::io::AsyncWriteExt;
    let answer = client.get(address).send().await.map_err(|e| trouble(&e))?;
    let mut answer = accepted(answer)?;
    let disk = |e: std::io::Error| Trouble::Disk(e.to_string());
    let mut file = tokio::fs::File::create(into).await.map_err(disk)?;
    let mut size = 0;
    while let Some(part) = answer.chunk().await.map_err(|e| trouble(&e))? {
        size += part.len() as u64;
        if size > GUIDE_MOST {
            return Err(Trouble::TooLarge);
        }
        file.write_all(&part).await.map_err(disk)?;
    }
    file.flush().await.map_err(disk)
}

fn asked(client: &Client, address: &str, play: &Play) -> reqwest::RequestBuilder {
    let mut ask = client.get(address);
    if let Some(agent) = &play.user_agent {
        ask = ask.header(reqwest::header::USER_AGENT, agent);
    }
    if let Some(referrer) = &play.referrer {
        ask = ask.header(reqwest::header::REFERER, referrer);
    }
    ask
}

/// Whether an address says of itself that it is HLS. One that does not is left for the player to find out: a service
/// that allows one stream at a time counts asking as one.
fn is_hls(address: &str) -> bool {
    Url::parse(address).is_ok_and(|u| {
        let path = u.path().to_ascii_lowercase();
        path.ends_with(".m3u8") || u.query().is_some_and(|q| q.contains("m3u8"))
    })
}

/// The sizes a channel is sent in, the best first; none when there is one, or it cannot be told.
pub async fn sizes(client: &Client, play: &Play) -> Vec<Size> {
    if !is_hls(&play.address) {
        return Vec::new();
    }
    let ask = async {
        let answer = asked(client, &play.address, play).send().await.ok()?;
        let answer = accepted(answer).ok()?;
        // Relative to where it was in the end, not where it was asked for.
        let own = answer.url().clone();
        let text = whole(answer, SIZES_MOST).await.ok()?;
        Some(quality::sizes(&String::from_utf8_lossy(&text), &own))
    };
    let found = tokio::time::timeout(SIZES_PATIENCE, ask).await;
    found.ok().flatten().unwrap_or_default()
}

/// The newest piece a playlist names, or the first size's playlist if it is a list of sizes.
fn newest(text: &str, own: &Url) -> Option<Url> {
    if let Some(size) = quality::sizes(text, own).into_iter().next() {
        return Url::parse(&size.address).ok();
    }
    let last = text
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty() && !l.starts_with('#'))?;
    own.join(last).ok()
}

/// Whether a channel is there, from as little of it as says so. A playlist is easily left behind by a channel that has
/// stopped, so what it lists is asked for too. `None` for an address that only the player can ask.
pub async fn answer(client: &Client, play: &Play) -> Option<Answer> {
    let mut at = Url::parse(&play.address).ok()?;
    if !matches!(at.scheme(), "http" | "https") {
        return None;
    }
    let ask = async {
        // A list of sizes, one size's list of pieces, a piece.
        for _ in 0..3 {
            let answer = match asked(client, at.as_str(), play).send().await {
                Ok(answer) => answer,
                Err(_) => return Answer::Silent,
            };
            let status = answer.status().as_u16();
            let kind = answer.headers().get(reqwest::header::CONTENT_TYPE);
            let kind = kind.and_then(|k| k.to_str().ok()).map(str::to_owned);
            let own = answer.url().clone();
            let first = beginning(answer).await;
            let said = Answer::of(status, kind.as_deref(), &first);
            let text = String::from_utf8_lossy(&first);
            if !said.plays() || !text.trim_start().starts_with("#EXTM3U") {
                return said;
            }
            match newest(&text, &own) {
                Some(next) => at = next,
                None => return Answer::NotVideo,
            }
        }
        Answer::Plays
    };
    Some(
        tokio::time::timeout(PATIENCE, ask)
            .await
            .unwrap_or(Answer::Silent),
    )
}

/// The start of a reply: a whole playlist, or enough of a stream to know it.
async fn beginning(mut answer: Response) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    while let Ok(Some(part)) = answer.chunk().await {
        out.extend_from_slice(&part);
        let playlist = out.starts_with(b"#EXTM3U");
        if out.len() >= if playlist { SIZES_MOST } else { FIRST } {
            break;
        }
    }
    out
}

/// What the line carries, in bits a second, found by fetching a piece of `size`: before going up to it, since what a
/// channel sends at its present size says nothing of what the line could.
pub async fn line(client: &Client, play: &Play, size: &Size) -> Option<f64> {
    let own = Url::parse(&size.address).ok()?;
    let answer = asked(client, own.as_str(), play).send().await.ok()?;
    let text = whole(accepted(answer).ok()?, SIZES_MOST).await.ok()?;
    let piece = newest(&String::from_utf8_lossy(&text), &own)?;
    let mut answer = accepted(asked(client, piece.as_str(), play).send().await.ok()?).ok()?;
    let began = Instant::now();
    let mut got = 0;
    // The first of it is the server's haste, not the line.
    let mut from: Option<(Instant, usize)> = None;
    while let Ok(Some(part)) = answer.chunk().await {
        got += part.len();
        if from.is_none() && got > 64 << 10 {
            from = Some((Instant::now(), got));
        }
        if got >= LINE_ENOUGH || began.elapsed() > LINE_PATIENCE {
            break;
        }
    }
    let (since, had) = from.unwrap_or((began, 0));
    let seconds = since.elapsed().as_secs_f64().max(0.001);
    (got > had).then(|| (got - had) as f64 * 8.0 / seconds)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    /// What a small service on this PC answers at each path, and what it was asked.
    pub struct Service {
        pub at: String,
        pub heard: Arc<Mutex<Vec<String>>>,
    }

    pub enum Says {
        Text(&'static str),
        Bytes(Vec<u8>),
        Status(u16),
        /// Takes the question and never answers.
        Nothing,
        /// Goes on without end, as a channel does.
        Endless(Vec<u8>),
    }

    pub fn service(says: Vec<(&'static str, Says)>) -> Service {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let at = format!("http://{}", listener.local_addr().expect("its address"));
        let says: Arc<HashMap<&str, Says>> = Arc::new(says.into_iter().collect());
        let heard: Arc<Mutex<Vec<String>>> = Arc::default();
        let listen = heard.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (says, heard) = (says.clone(), listen.clone());
                std::thread::spawn(move || answer_one(stream, &says, &heard));
            }
        });
        Service { at, heard }
    }

    fn answer_one(mut stream: TcpStream, says: &HashMap<&str, Says>, heard: &Mutex<Vec<String>>) {
        let mut asked = Vec::new();
        let mut byte = [0u8; 1];
        while !asked.ends_with(b"\r\n\r\n") {
            match stream.read(&mut byte) {
                Ok(1) => asked.push(byte[0]),
                _ => return,
            }
        }
        let asked = String::from_utf8_lossy(&asked).into_owned();
        let path = asked.split_whitespace().nth(1).unwrap_or("/").to_owned();
        heard.lock().expect("heard").push(asked);
        let whole = |body: &[u8]| {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            [head.as_bytes(), body].concat()
        };
        let reply = match says.get(path.as_str()) {
            Some(Says::Text(text)) => whole(text.as_bytes()),
            Some(Says::Bytes(bytes)) => whole(bytes),
            Some(Says::Status(status)) => {
                format!("HTTP/1.1 {status} No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .into_bytes()
            }
            Some(Says::Nothing) => {
                std::thread::sleep(Duration::from_secs(30));
                return;
            }
            Some(Says::Endless(bytes)) => {
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
                while stream.write_all(bytes).is_ok() {
                    std::thread::sleep(Duration::from_millis(20));
                }
                return;
            }
            None => {
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
            }
        };
        let _ = stream.write_all(&reply);
    }

    /// Two transport packets, which is what television looks like.
    pub fn television() -> Vec<u8> {
        let mut out = vec![0u8; 188 * 4];
        for packet in out.chunks_mut(188) {
            packet[0] = 0x47;
        }
        out
    }

    fn play(address: String) -> Play {
        Play {
            address,
            ..Play::default()
        }
    }

    const PIECES: &str =
        "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\none.ts\n#EXTINF:4,\ntwo.ts\n";

    #[test]
    fn the_newest_piece_is_the_last_line_that_is_an_address() {
        let own = Url::parse("https://tv.example/news/live.m3u8?t=1").expect("an address");
        let of = |text| newest(text, &own).map(|u| u.to_string());
        let text = "#EXTM3U\n#EXTINF:6,\n1.ts\n#EXTINF:6,\n2.ts\n#EXT-X-ENDLIST\n\n";
        assert_eq!(of(text).as_deref(), Some("https://tv.example/news/2.ts"));
        assert_eq!(of("#EXTM3U\n#EXT-X-TARGETDURATION:6\n"), None);
    }

    #[tokio::test]
    async fn what_goes_wrong_is_said_without_the_address() {
        let s = service(vec![
            ("/list?password=secret", Says::Text("#EXTM3U")),
            ("/no", Says::Status(403)),
            ("/gone", Says::Status(404)),
            ("/broken", Says::Status(502)),
        ]);
        let c = client();
        let at = |path: &str| format!("{}{path}", s.at);
        assert_eq!(
            list(&c, &at("/list?password=secret")).await.as_deref(),
            Ok(&b"#EXTM3U"[..])
        );
        assert_eq!(list(&c, &at("/no")).await, Err(Trouble::Refused));
        assert_eq!(list(&c, &at("/gone")).await, Err(Trouble::Missing));
        assert_eq!(list(&c, &at("/broken")).await, Err(Trouble::Fault(502)));
        let lost = list(&c, "http://nothing.invalid/list?password=secret").await;
        assert_eq!(lost, Err(Trouble::NoHost));
        for trouble in [
            Trouble::NoHost,
            Trouble::Silent,
            Trouble::Refused,
            Trouble::Fault(502),
        ] {
            assert!(!trouble.to_string().contains("secret"));
        }
    }

    #[tokio::test]
    async fn a_guide_is_written_as_it_comes() {
        let s = service(vec![("/guide.xml", Says::Text("<tv></tv>"))]);
        let dir = tempfile::tempdir().expect("a folder");
        let file = dir.path().join("guide");
        guide(&client(), &format!("{}/guide.xml", s.at), &file)
            .await
            .expect("written");
        assert_eq!(std::fs::read(&file).expect("read"), b"<tv></tv>");
    }

    #[tokio::test]
    async fn a_channel_is_asked_for_down_to_its_newest_piece() {
        const MASTER: &str =
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360\nlow/index.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=3000000,RESOLUTION=1280x720\nhigh/index.m3u8\n";
        let s = service(vec![
            ("/on/master.m3u8", Says::Text(MASTER)),
            ("/on/high/index.m3u8", Says::Text(PIECES)),
            ("/on/high/two.ts", Says::Bytes(television())),
            // Its playlist is still there and its pieces are not.
            ("/off/index.m3u8", Says::Text(PIECES)),
            ("/raw", Says::Endless(television())),
            (
                "/ended",
                Says::Text("<html>Your subscription has ended</html>"),
            ),
        ]);
        let c = client();
        let of = |path: &str| play(format!("{}{path}", s.at));
        assert_eq!(
            answer(&c, &of("/on/master.m3u8")).await,
            Some(Answer::Plays)
        );
        assert_eq!(
            answer(&c, &of("/off/index.m3u8")).await,
            Some(Answer::Refused(404))
        );
        assert_eq!(answer(&c, &of("/raw")).await, Some(Answer::Plays));
        assert_eq!(answer(&c, &of("/ended")).await, Some(Answer::NotVideo));
        assert_eq!(answer(&c, &play("udp://239.0.0.1:1234".into())).await, None);
        let heard = s.heard.lock().expect("heard");
        assert!(heard.iter().any(|h| h.starts_with("GET /on/high/two.ts ")));
        assert!(!heard.iter().any(|h| h.contains("one.ts")));
    }

    #[tokio::test]
    async fn a_channel_that_says_nothing_is_given_up() {
        let s = service(vec![("/quiet", Says::Nothing)]);
        let began = Instant::now();
        let said = answer(&client(), &play(format!("{}/quiet", s.at))).await;
        assert_eq!(said, Some(Answer::Silent));
        assert!(began.elapsed() < PATIENCE + Duration::from_secs(2));
    }

    #[tokio::test]
    async fn sizes_are_read_only_where_the_address_says_hls_and_with_its_own_headers() {
        const MASTER: &str =
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=3000000,RESOLUTION=1280x720\nhigh.m3u8\n";
        let s = service(vec![
            ("/a/master.m3u8", Says::Text(MASTER)),
            ("/raw", Says::Endless(television())),
        ]);
        let c = client();
        let mut channel = play(format!("{}/a/master.m3u8", s.at));
        channel.user_agent = Some("Somebody's own".into());
        channel.referrer = Some("https://tv.example/".into());
        let found = sizes(&c, &channel).await;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].address, format!("{}/a/high.m3u8", s.at));
        assert!(sizes(&c, &play(format!("{}/raw", s.at))).await.is_empty());
        let heard = s.heard.lock().expect("heard");
        assert_eq!(heard.len(), 1, "the raw stream was not touched");
        let said = heard[0].to_lowercase();
        assert!(
            said.contains("user-agent: somebody's own")
                && said.contains("referer: https://tv.example/")
        );
    }

    #[tokio::test]
    async fn a_line_is_measured_by_the_size_it_is_to_carry() {
        let s = service(vec![
            ("/high/index.m3u8", Says::Text(PIECES)),
            ("/high/two.ts", Says::Bytes(vec![0x47; 2 << 20])),
        ]);
        let size = Size {
            address: format!("{}/high/index.m3u8", s.at),
            ..Size::default()
        };
        let bits = line(&client(), &play(String::new()), &size)
            .await
            .expect("measured");
        assert!(bits > 10e6, "{bits}");
        let nowhere = Size {
            address: format!("{}/none.m3u8", s.at),
            ..Size::default()
        };
        assert_eq!(line(&client(), &play(String::new()), &nowhere).await, None);
    }
}
