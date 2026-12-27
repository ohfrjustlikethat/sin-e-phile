//! One film on another screen, from "play it there" to the end (ADR-0070).
//!
//! What this adds to a [`Remote`]: which way the film goes ([`plan`]), the second try when the device would not have it
//! as it is, and going to another place in a film that is being converted, which has no other place to go to and is
//! begun again from there.

use std::sync::Arc;

use tokio::sync::{mpsc, watch};

use crate::plan::{how, Abilities, Film, How, Why};
use crate::{Do, Load, Phase, Remote, Seen};

/// Who serves the film to the device: the app, in truth (`src-tauri`), or a test.
pub trait Kitchen: Send + Sync + 'static {
    /// The file as it is, from its beginning; `Load::start` is where to go in it.
    fn as_it_is(&self, content_type: &str, start: f64) -> Load;
    /// The film converted from `from` on.
    fn made(&self, why: Why, from: f64) -> Load;
}

/// How the film is reaching the screen now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Showing {
    pub seen: Seen,
    /// Why it is being converted, when it is.
    pub made: Option<Why>,
}

/// What is asked of a film on a screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Do(Do),
    /// Its sound or its subtitles were chosen again: the same film, sent the way it now has to go, from where it is.
    Again(Film),
}

pub struct Session {
    asks: mpsc::Sender<Ask>,
    pub showing: watch::Receiver<Showing>,
}

impl Session {
    pub fn begin(
        remote: Remote,
        film: &Film,
        device: &Abilities,
        kitchen: Arc<dyn Kitchen>,
        start: f64,
    ) -> Self {
        let (asks, asked) = mpsc::channel(16);
        let way = how(film, device);
        // Where it is going to begin, until the screen says something.
        let seen = Seen {
            at: start,
            phase: Phase::Loading,
            ..remote.now()
        };
        let made = match way {
            How::Made(why) => Some(why),
            How::AsItIs { .. } => None,
        };
        let (tell, showing) = watch::channel(Showing { seen, made });
        let device = device.clone();
        tokio::spawn(run(remote, way, device, kitchen, start, asked, tell));
        Self { asks, showing }
    }

    /// False when the film is no longer on that screen.
    pub async fn ask(&self, what: Do) -> bool {
        self.asks.send(Ask::Do(what)).await.is_ok()
    }

    /// The same film with another sound or other subtitles.
    pub async fn again(&self, film: Film) -> bool {
        self.asks.send(Ask::Again(film)).await.is_ok()
    }

    pub fn now(&self) -> Showing {
        self.showing.borrow().clone()
    }
}

async fn run(
    remote: Remote,
    way: How,
    device: Abilities,
    kitchen: Arc<dyn Kitchen>,
    mut start: f64,
    mut asked: mpsc::Receiver<Ask>,
    tell: watch::Sender<Showing>,
) {
    let mut made = match way {
        How::Made(why) => Some(why),
        How::AsItIs { .. } => None,
    };
    let load = |way: &How, from: f64| match way {
        How::AsItIs { content_type } => kitchen.as_it_is(content_type, from),
        How::Made(why) => kitchen.made(*why, from),
    };
    let first = load(&way, start);
    let mut seen = remote.seen.clone();
    let mut began = false;
    if !remote.ask(Do::Load(first)).await {
        return;
    }
    loop {
        tokio::select! {
            ask = asked.recv() => {
                let done = match (ask, made) {
                    (None, _) => return,
                    (Some(Ask::Again(film)), before) => {
                        start = seen.borrow().at;
                        // A screen that would not have the file as it is has not changed its mind.
                        let way = match before {
                            Some(Why::Refused) => How::Made(Why::Refused),
                            _ => how(&film, &device),
                        };
                        made = match way {
                            How::Made(why) => Some(why),
                            How::AsItIs { .. } => None,
                        };
                        began = false;
                        remote.ask(Do::Load(load(&way, start))).await
                    }
                    // A converted film cannot be sought in: it is made again from there.
                    (Some(Ask::Do(Do::Seek(to))), Some(why)) => remote.ask(Do::Load(kitchen.made(why, to.max(0.0)))).await,
                    (Some(Ask::Do(Do::Stop)), _) => {
                        // Over when the screen has been told, so that whoever waits for that can.
                        if remote.ask(Do::Stop).await {
                            while seen.changed().await.is_ok() {}
                        }
                        return;
                    }
                    (Some(Ask::Do(what)), _) => remote.ask(what).await,
                };
                if !done {
                    return;
                }
            }
            changed = seen.changed() => {
                let now = seen.borrow_and_update().clone();
                began |= matches!(now.phase, Phase::Playing | Phase::Paused);
                // Sent as it is and never begun: the one thing left is to make it into what every screen plays.
                if matches!(now.phase, Phase::Failed(_)) && made.is_none() && !began && changed.is_ok() {
                    made = Some(Why::Refused);
                    tracing::info!("the screen would not play the file as it is: converting");
                    if remote.ask(Do::Load(kitchen.made(Why::Refused, start))).await {
                        tell.send_replace(Showing { seen: Seen { phase: Phase::Loading, ..now }, made });
                        continue;
                    }
                }
                tell.send_replace(Showing { seen: now.clone(), made });
                if changed.is_err() || matches!(now.phase, Phase::Ended | Phase::Taken | Phase::Failed(_)) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Fake;
    impl Kitchen for Fake {
        fn as_it_is(&self, content_type: &str, start: f64) -> Load {
            load("as-it-is", content_type, start, 0.0, true)
        }
        fn made(&self, _: Why, from: f64) -> Load {
            load("made", "video/mp4", 0.0, from, false)
        }
    }
    fn load(url: &str, content_type: &str, start: f64, offset: f64, seekable: bool) -> Load {
        Load {
            url: url.into(),
            content_type: content_type.into(),
            title: "A film".into(),
            length: Some(5400.0),
            start,
            offset,
            seekable,
            subtitles: None,
        }
    }
    fn film(container: &str) -> Film {
        Film {
            container: container.into(),
            video: "h264".into(),
            bits: 8,
            height: 1080,
            audio: "aac".into(),
            audio_is_first: true,
            ..Film::default()
        }
    }
    fn screen() -> (Remote, mpsc::Receiver<Do>, watch::Sender<Seen>) {
        let (asks, asked) = mpsc::channel(16);
        let (tell, seen) = watch::channel(Seen::default());
        (Remote::new(asks, seen), asked, tell)
    }
    async fn next(asked: &mut mpsc::Receiver<Do>) -> Do {
        let one = tokio::time::timeout(Duration::from_secs(2), asked.recv());
        one.await.expect("asked in time").expect("still driven")
    }
    fn playing(at: f64) -> Seen {
        Seen {
            phase: Phase::Playing,
            at,
            length: Some(5400.0),
            volume: None,
        }
    }

    #[tokio::test]
    async fn a_screen_that_will_not_have_the_file_is_given_a_converted_one_from_the_same_place() {
        let (remote, mut asked, tell) = screen();
        let tv = Abilities::dlna(&["video/mp4"]);
        let mut s = Session::begin(remote, &film("mp4"), &tv, Arc::new(Fake), 600.0);
        assert_eq!(
            next(&mut asked).await,
            Do::Load(load("as-it-is", "video/mp4", 600.0, 0.0, true))
        );
        tell.send_replace(Seen {
            phase: Phase::Failed("no".into()),
            ..Seen::default()
        });
        assert_eq!(
            next(&mut asked).await,
            Do::Load(load("made", "video/mp4", 0.0, 600.0, false))
        );
        s.showing.changed().await.unwrap();
        assert_eq!(
            (s.now().made, s.now().seen.phase),
            (Some(Why::Refused), Phase::Loading)
        );
        // A second failure is the end of it, and says so.
        tell.send_replace(Seen {
            phase: Phase::Failed("still no".into()),
            ..Seen::default()
        });
        s.showing.changed().await.unwrap();
        assert_eq!(s.now().seen.phase, Phase::Failed("still no".into()));
        assert!(asked.recv().await.is_none(), "let go of");
    }

    #[tokio::test]
    async fn one_that_fails_part_way_is_not_begun_again() {
        let (remote, mut asked, tell) = screen();
        let tv = Abilities::dlna(&["video/mp4"]);
        let mut s = Session::begin(remote, &film("mp4"), &tv, Arc::new(Fake), 0.0);
        next(&mut asked).await;
        tell.send_replace(playing(40.0));
        s.showing.changed().await.unwrap();
        tell.send_replace(Seen {
            phase: Phase::Failed("gone".into()),
            ..playing(41.0)
        });
        assert!(asked.recv().await.is_none());
        assert_eq!((s.now().made, s.now().seen.at), (None, 41.0));
    }

    #[tokio::test]
    async fn a_converted_film_is_begun_again_where_it_is_asked_to_go_and_a_whole_one_is_sought_in()
    {
        let (remote, mut asked, _tell) = screen();
        let cast = Abilities::chromecast("Chromecast");
        let s = Session::begin(remote, &film("matroska,webm"), &cast, Arc::new(Fake), 0.0);
        assert_eq!(
            next(&mut asked).await,
            Do::Load(load("made", "video/mp4", 0.0, 0.0, false))
        );
        assert!(s.ask(Do::Seek(1800.0)).await);
        assert_eq!(
            next(&mut asked).await,
            Do::Load(load("made", "video/mp4", 0.0, 1800.0, false))
        );
        assert!(s.ask(Do::Pause).await);
        assert_eq!(next(&mut asked).await, Do::Pause);

        let (remote, mut asked, _tell) = screen();
        let s = Session::begin(remote, &film("mp4"), &cast, Arc::new(Fake), 0.0);
        next(&mut asked).await;
        assert!(s.ask(Do::Seek(1800.0)).await);
        assert_eq!(next(&mut asked).await, Do::Seek(1800.0));
    }

    #[tokio::test]
    async fn another_sound_sends_the_film_the_way_it_then_has_to_go_from_where_it_is() {
        let (remote, mut asked, tell) = screen();
        let cast = Abilities::chromecast("Chromecast");
        let mut s = Session::begin(remote, &film("mp4"), &cast, Arc::new(Fake), 0.0);
        next(&mut asked).await;
        tell.send_replace(playing(700.0));
        s.showing.changed().await.unwrap();
        let second = Film {
            audio_is_first: false,
            ..film("mp4")
        };
        assert!(s.again(second).await);
        assert_eq!(
            next(&mut asked).await,
            Do::Load(load("made", "video/mp4", 0.0, 700.0, false))
        );
        // And back to the first, it goes as it is again.
        assert!(s.again(film("mp4")).await);
        assert_eq!(
            next(&mut asked).await,
            Do::Load(load("as-it-is", "video/mp4", 700.0, 0.0, true))
        );
    }

    #[tokio::test]
    async fn a_file_a_screen_refused_is_not_tried_on_it_again() {
        let (remote, mut asked, tell) = screen();
        let cast = Abilities::chromecast("Chromecast");
        let mut s = Session::begin(remote, &film("mp4"), &cast, Arc::new(Fake), 0.0);
        next(&mut asked).await;
        tell.send_replace(Seen {
            phase: Phase::Failed("it cannot play this".into()),
            ..Seen::default()
        });
        assert_eq!(
            next(&mut asked).await,
            Do::Load(load("made", "video/mp4", 0.0, 0.0, false))
        );
        tell.send_replace(playing(700.0));
        s.showing.changed().await.unwrap();
        // Subtitles chosen: sent again, and converted still.
        assert!(s.again(film("mp4")).await);
        assert_eq!(
            next(&mut asked).await,
            Do::Load(load("made", "video/mp4", 0.0, 700.0, false))
        );
    }
}
