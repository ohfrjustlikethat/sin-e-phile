//! A film playing on another screen, as the app holds it: one thing to press the player's buttons on, and one answer to
//! where the film is, whichever kind of screen it is and whichever way the film goes there.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sinephile_player::make::Drawn;
use sinephile_player::{Facts, Track};
use sinephile_torrent::server::Source;
use subtitle_align::cue;

use crate::plan::{self, Subtitles};
use crate::serve::{self, Choice, Table};
use crate::session::Session;
use crate::{chromecast, connect, dlna, facing, CastError, Device, Do, Kind, Phase};

/// Presses that follow one another go to the place the last one asks for: a converted film is made again for each.
const SETTLE: Duration = Duration::from_millis(350);
/// How long a place asked for is shown as the film's before the screen has said it got there.
const ON_ITS_WAY: Duration = Duration::from_secs(6);
/// Subtitles larger than this are not words.
const MOST_WORDS: u64 = 4 << 20;

/// The film to send, as the player here has it open.
pub struct Film {
    pub target: String,
    pub title: String,
    pub length: Option<f64>,
    /// The file itself, if it can be sent as it is.
    pub whole: Option<Arc<dyn Source>>,
    pub facts: Facts,
}

/// What the person hears and reads, as the player here has it chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    audio: Option<Track>,
    subtitles: Option<Track>,
    /// Sounds the film has, and subtitles of its own.
    first_audio: Option<i64>,
    own_subtitles: i64,
    /// Seconds the subtitles are moved by.
    delay: f64,
}

impl Chosen {
    pub fn of(tracks: &[Track], delay: f64) -> Self {
        let on = |kind: &str| tracks.iter().find(|t| t.kind == kind && t.selected);
        let own = |kind: &'static str| tracks.iter().filter(move |t| t.kind == kind && !t.external);
        Self {
            audio: on("audio").cloned(),
            subtitles: on("sub").cloned(),
            first_audio: own("audio").map(|t| t.id).min(),
            own_subtitles: own("sub").count() as i64,
            delay,
        }
    }

    /// What decides the way the film goes, and what goes with it.
    fn read(&self, facts: &Facts, device: Kind) -> (plan::Film, Choice) {
        let file = self.subtitles.as_ref().and_then(|t| t.file.clone());
        // Only a Chromecast draws words itself; for a television they are always drawn into the picture.
        let words = file
            .as_ref()
            .filter(|_| device == Kind::Chromecast)
            .and_then(|f| words(f, self.delay));
        let film = plan::Film {
            container: facts.container.clone(),
            video: facts.video.clone(),
            bits: facts.bits,
            hdr: facts.hdr,
            height: facts.height,
            audio: self
                .audio
                .as_ref()
                .and_then(|t| t.codec.clone())
                .unwrap_or_default(),
            audio_is_first: self.audio.is_none()
                || self.audio.as_ref().map(|t| t.id) == self.first_audio,
            subtitles: match (&self.subtitles, &words) {
                (None, _) => Subtitles::None,
                (Some(_), Some(_)) => Subtitles::Words,
                (Some(_), None) => Subtitles::Pictures,
            },
        };
        let drawn = self.subtitles.as_ref().map(|t| match file {
            Some(path) => Drawn::File {
                path,
                after: self.own_subtitles,
            },
            None => Drawn::Track(t.id),
        });
        let choice = Choice {
            audio: self.audio.as_ref().map(|t| t.id),
            subtitles: drawn,
            subtitle_delay: self.delay,
            words,
        };
        (film, choice)
    }
}

/// A subtitle file's words as WebVTT, moved as the person moved them.
fn words(file: &Path, delay: f64) -> Option<String> {
    let size = std::fs::metadata(file).ok()?.len();
    let bytes = (size <= MOST_WORDS).then(|| std::fs::read(file).ok())??;
    let text = cue::decode(&bytes);
    let format = cue::detect(&text)?;
    Some(cue::to_vtt(&text, format, (delay * 1000.0).round() as i64))
}

/// Why a film is no longer on a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Over {
    /// It reached the end.
    Ended,
    /// Somebody at the screen stopped it, or put something else on.
    Taken,
    Failed(String),
}

/// The film on the screen, in the player's own words.
#[derive(Debug, Clone, PartialEq)]
pub struct Now {
    pub at: f64,
    pub length: Option<f64>,
    /// 0 to 100, when the screen says.
    pub volume: Option<f64>,
    pub muted: bool,
    pub paused: bool,
    /// Asked for, and not there yet.
    pub loading: bool,
    /// Why it is converted, when it is.
    pub made: Option<&'static str>,
    pub over: Option<Over>,
}

#[derive(Default)]
struct Hands {
    /// Where the film was last asked to go, when, and whether the screen has been told.
    wish: Option<(f64, Instant)>,
    /// The volume to come back to.
    muted: Option<f64>,
    /// What the screen was last sent with, and what the player says now, if that is something else.
    sent: Option<Chosen>,
    next: Option<Chosen>,
}

pub struct Stage {
    pub device: Device,
    facts: Facts,
    table: Arc<Table>,
    session: Arc<Session>,
    hands: Arc<Mutex<Hands>>,
}

impl Stage {
    /// Send the film to `device`, from `start` seconds.
    pub async fn begin(
        device: Device,
        film: Film,
        chosen: Chosen,
        start: f64,
        dll: PathBuf,
    ) -> Result<Self, CastError> {
        let gone = || CastError::Gone(device.name.clone());
        let here = facing(device.ip).map_err(|_| gone())?;
        let (abilities, remote) = match device.kind {
            Kind::Dlna => tokio::join!(dlna::abilities(&device), connect(&device)),
            Kind::Chromecast => (chromecast::abilities(&device), connect(&device).await),
        };
        let remote = remote?;
        let (what, choice) = chosen.read(&film.facts, device.kind);
        let sent = serve::Film {
            target: film.target,
            title: film.title,
            length: film.length,
            whole: film.whole,
            hdr: film.facts.hdr,
        };
        let table = Table::lay(sent, choice, abilities.made_as(), dll, here, device.ip)
            .await
            .map_err(|_| gone())?;
        let session = Session::begin(remote, &what, &abilities, table.clone(), start);
        tracing::info!(kind = ?device.kind, model = %device.model, ?what, "a film to another screen");
        Ok(Self {
            device,
            facts: film.facts,
            table,
            session: Arc::new(session),
            hands: Arc::new(Mutex::new(Hands {
                sent: Some(chosen),
                ..Hands::default()
            })),
        })
    }

    pub fn now(&self) -> Now {
        let showing = self.session.now();
        let mut hands = self.hands.lock().expect("hands");
        let seen = showing.seen;
        // Shown where it was asked to be until it is there, so that the bar does not jump back in between.
        if let Some((to, when)) = hands.wish {
            if when.elapsed() > ON_ITS_WAY
                || (when.elapsed() > SETTLE && (seen.at - to).abs() < 4.0)
            {
                hands.wish = None;
            }
        }
        let over = match &seen.phase {
            Phase::Ended => Some(Over::Ended),
            Phase::Taken => Some(Over::Taken),
            Phase::Failed(why) => Some(Over::Failed(self.why(why))),
            _ => None,
        };
        Now {
            at: hands.wish.map_or(seen.at, |(to, _)| to),
            length: seen.length,
            volume: seen.volume.map(|v| v * 100.0),
            muted: hands.muted.is_some(),
            paused: seen.phase == Phase::Paused,
            loading: seen.phase == Phase::Loading,
            made: showing.made.map(|why| why.words()),
            over,
        }
    }

    /// Why it failed, in a sentence.
    fn why(&self, said: &str) -> String {
        let name = &self.device.name;
        if self.table.was_asked() {
            return match said.starts_with(name.as_str()) {
                true => format!("{said}."),
                false => format!("{name} stopped playing this: {said}."),
            };
        }
        // It was told to play and never came for the film.
        format!(
            "{name} never came for the film. Windows Firewall may be keeping it out: allow sin-e-phile on private \
             networks, then try again."
        )
    }

    pub async fn pause(&self, paused: bool) {
        self.session
            .ask(if paused { Do::Pause } else { Do::Play })
            .await;
    }

    pub fn seek_to(&self, to: f64) {
        let end = self.session.now().seen.length.map_or(f64::MAX, |l| l - 1.0);
        let wish = (to.clamp(0.0, end.max(0.0)), Instant::now());
        self.hands.lock().expect("hands").wish = Some(wish);
        let (session, hands) = (self.session.clone(), self.hands.clone());
        tokio::spawn(async move {
            tokio::time::sleep(SETTLE).await;
            // Another press came after this one: that one is what they want.
            if hands.lock().expect("hands").wish == Some(wish) {
                session.ask(Do::Seek(wish.0)).await;
            }
        });
    }

    pub fn seek_by(&self, by: f64) {
        self.seek_to(self.now().at + by);
    }

    /// 0 to 100: a screen has no more than all of it. False when it does not say how loud it is, and is left alone: a
    /// step from a guess could be a step to all of it.
    pub async fn volume(&self, percent: f64) -> bool {
        if self.session.now().seen.volume.is_none() {
            return false;
        }
        self.hands.lock().expect("hands").muted = None;
        self.session
            .ask(Do::Volume((percent / 100.0).clamp(0.0, 1.0)))
            .await
    }

    pub async fn mute(&self, muted: bool) -> bool {
        let Some(now) = self.session.now().seen.volume else {
            return false;
        };
        let to = {
            let mut hands = self.hands.lock().expect("hands");
            match (muted, hands.muted) {
                (true, None) => {
                    hands.muted = Some(now);
                    0.0
                }
                (false, Some(before)) => {
                    hands.muted = None;
                    before
                }
                _ => return true,
            }
        };
        self.session.ask(Do::Volume(to)).await
    }

    /// The sound and subtitles chosen in the player here, said a few times a second: when they are others than the
    /// screen was sent, and have stayed so for two times running, the film is sent again with them.
    pub async fn follow(&self, chosen: Chosen) {
        {
            let mut hands = self.hands.lock().expect("hands");
            if hands.sent.as_ref() == Some(&chosen) {
                hands.next = None;
                return;
            }
            if hands.next.as_ref() != Some(&chosen) {
                hands.next = Some(chosen);
                return;
            }
            (hands.sent, hands.next) = (Some(chosen.clone()), None);
        }
        let (film, choice) = chosen.read(&self.facts, self.device.kind);
        self.table.choose(choice);
        self.session.again(film).await;
    }

    /// Stop it there, and let go of the screen: done when the screen has heard, or will not.
    pub async fn stop(&self) {
        let mut showing = self.session.showing.clone();
        if self.session.ask(Do::Stop).await {
            let told = async { while showing.changed().await.is_ok() {} };
            let _ = tokio::time::timeout(Duration::from_secs(2), told).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(kind: &str, id: i64, selected: bool) -> Track {
        Track {
            id,
            kind: kind.into(),
            selected,
            codec: Some(if kind == "audio" { "aac" } else { "subrip" }.into()),
            ..Track::default()
        }
    }

    #[test]
    fn what_is_chosen_here_is_what_goes_there() {
        let dir = tempfile::tempdir().unwrap();
        let srt = dir.path().join("a.srt");
        std::fs::write(&srt, "1\n00:00:01,000 --> 00:00:02,000\ncaf\u{e9}\n").unwrap();
        let facts = Facts {
            container: "mkv".into(),
            video: "h264".into(),
            bits: 8,
            ..Facts::default()
        };
        let mut tracks = vec![
            track("audio", 1, true),
            track("audio", 2, false),
            track("sub", 1, false),
            track("sub", 2, false),
        ];
        let (film, choice) = Chosen::of(&tracks, 0.0).read(&facts, Kind::Chromecast);
        assert!(film.audio_is_first && film.subtitles == Subtitles::None);
        assert!(choice.audio == Some(1) && choice.subtitles.is_none());

        // The second sound, and a track of the file's own subtitles.
        (tracks[0].selected, tracks[1].selected, tracks[3].selected) = (false, true, true);
        let (film, choice) = Chosen::of(&tracks, 0.0).read(&facts, Kind::Chromecast);
        assert!(!film.audio_is_first && film.subtitles == Subtitles::Pictures);
        assert!(matches!(choice.subtitles, Some(Drawn::Track(2))));

        // A file of subtitles, moved by half a second: words for a Chromecast, drawn for a television.
        tracks[3].selected = false;
        tracks.push(Track {
            external: true,
            file: Some(srt.clone()),
            ..track("sub", 3, true)
        });
        let chosen = Chosen::of(&tracks, 0.5);
        let (film, choice) = chosen.read(&facts, Kind::Chromecast);
        assert_eq!(film.subtitles, Subtitles::Words);
        assert!(choice
            .words
            .unwrap()
            .contains("00:00:01.500 --> 00:00:02.500\ncaf\u{e9}"));
        let (film, choice) = chosen.read(&facts, Kind::Dlna);
        assert_eq!(film.subtitles, Subtitles::Pictures);
        assert!(choice.words.is_none() && choice.subtitle_delay == 0.5);
        assert!(matches!(choice.subtitles, Some(Drawn::File { path, after: 2 }) if path == srt));
        // A file that is not subtitles is drawn or nothing: it is not sent as words.
        std::fs::write(&srt, "\u{0}\u{1}").unwrap();
        assert_eq!(
            chosen.read(&facts, Kind::Chromecast).0.subtitles,
            Subtitles::Pictures
        );
    }
}
