//! A television channel in the player (Phase 25, ADR-0066). A channel has no length and no end: it is kept on the disk
//! as it comes, so it can be paused and gone back in, and it is recorded by a player of its own.

use std::path::Path;
use std::time::Duration;

use crate::player::{Options, Player, PlayerError};

/// What of a channel is kept while it is watched, forward and back together: some three hours in HD.
pub const KEPT: u64 = 12 << 30;

/// How a channel is asked for.
#[derive(Debug, Clone, Copy, Default)]
pub struct Channel<'a> {
    pub address: &'a str,
    pub user_agent: Option<&'a str>,
    pub referrer: Option<&'a str>,
}

/// What of a channel can be watched now, in the player's own seconds, and how much of the disk it takes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Window {
    pub from: f64,
    pub to: f64,
    pub bytes: f64,
}

/// Options for one file, as `loadfile` takes them. A value is given with its length, since a browser's name for itself
/// has commas in it.
fn options(of: &[(&str, &str)]) -> String {
    let one = |(key, value): &(&str, &str)| format!("{key}=%{}%{value}", value.len());
    of.iter().map(one).collect::<Vec<_>>().join(",")
}

fn asked<'a>(channel: &Channel<'a>) -> Vec<(&'static str, &'a str)> {
    let mut out = Vec::new();
    if let Some(agent) = channel.user_agent {
        out.push(("user-agent", agent));
    }
    if let Some(referrer) = channel.referrer {
        out.push(("referrer", referrer));
    }
    out
}

impl Player {
    /// Open a channel, keeping what comes in `cache`.
    pub fn load_channel(&self, channel: &Channel<'_>, cache: &Path) -> Result<(), PlayerError> {
        let _ = std::fs::create_dir_all(cache);
        let (dir, kept) = (cache.to_string_lossy(), KEPT.to_string());
        let mut with = asked(channel);
        with.extend([
            ("cache-on-disk", "yes"),
            ("demuxer-cache-dir", &*dir),
            ("demuxer-max-bytes", &*kept),
            ("demuxer-max-back-bytes", &*kept),
        ]);
        // A film watched faster says nothing of a channel, which cannot come faster than it is sent.
        self.set_speed(1.0)?;
        self.load_with(channel.address, &options(&with))
    }

    /// Open something a channel has already shown, which is played as a film is. `start` resumes.
    pub fn load_kept(&self, channel: &Channel<'_>, start: Option<f64>) -> Result<(), PlayerError> {
        let start = start.filter(|s| *s > 0.0).map(|s| format!("{s:.3}"));
        let mut with = asked(channel);
        if let Some(start) = &start {
            with.push(("start", start));
        }
        self.load_with(channel.address, &options(&with))
    }

    /// The part of the channel that is here. None until there is some.
    pub fn window(&self) -> Option<Window> {
        let state = self.cached();
        // Going back past what is here would ask the service for it, which it no longer has: the last range is the one
        // that still grows.
        let last = state["seekable-ranges"].as_array()?.last()?;
        Some(Window {
            from: last["start"].as_f64()?,
            to: last["end"].as_f64()?,
            bytes: state["file-cache-bytes"].as_f64().unwrap_or(0.0),
        })
    }

    /// Bytes a second that are coming, and how many seconds are ready to play.
    pub fn coming(&self) -> (f64, f64) {
        let of = |key: &str| {
            self.property(key)
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0)
        };
        (of("cache-speed"), of("demuxer-cache-duration"))
    }
}

/// A channel being recorded: a player with no picture and no sound that writes what comes to a file. It looks at one
/// picture in a hundred, only so as to know that they still come.
pub struct Recorder {
    player: Player,
}

impl Recorder {
    /// Start recording `channel` into `into`, whose ending says what kind of file it is.
    pub fn start(dll: &Path, channel: &Channel<'_>, into: &Path) -> Result<Self, PlayerError> {
        if let Some(dir) = into.parent() {
            std::fs::create_dir_all(dir).map_err(|e| PlayerError::Playback(e.to_string()))?;
        }
        let player = Player::new(
            dll,
            &Options {
                headless: true,
                ..Options::default()
            },
        )?;
        let into = into.to_string_lossy();
        let mut with = asked(channel);
        with.extend([
            ("stream-record", &*into),
            ("vd-lavc-skipframe", "nonkey"),
            ("vd-lavc-threads", "1"),
            ("demuxer-max-bytes", "8388608"),
            ("demuxer-max-back-bytes", "0"),
        ]);
        player.load_with(channel.address, &options(&with))?;
        Ok(Self { player })
    }

    /// It has begun, or why it will not.
    pub fn begun(&self, patience: Duration) -> Result<(), PlayerError> {
        self.player.wait_first_frame(patience).map(|_| ())
    }

    /// Seconds recorded so far.
    pub fn seconds(&self) -> f64 {
        self.player.state().position.unwrap_or(0.0)
    }

    /// The channel has ended or broken off: nothing more will come of it.
    pub fn over(&self) -> bool {
        let state = self.player.state();
        state.ended || state.idle
    }

    /// Finish the file. When this returns it is whole and nobody has it open.
    pub fn finish(self) {
        let _ = self.player.stop();
        drop(self.player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_is_given_with_its_length() {
        let channel = Channel {
            address: "http://tv.example/1",
            user_agent: Some("Set (top, box) é"),
            referrer: None,
        };
        assert_eq!(options(&asked(&channel)), "user-agent=%17%Set (top, box) é");
        assert_eq!(options(&[("a", "1"), ("b", "")]), "a=%1%1,b=%0%");
    }
}
