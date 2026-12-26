//! Subtitles made on this PC (D100, SPEC.md section 14's last step), wiring only: `crates/whisper` hears the film and
//! writes the cues, `crates/subtitles` keeps them and shows them when nothing better is found.
//!
//! One film at a time, on half the PC's cores, from where the viewer is to the end and then the part before. The
//! player is shown the draft as it grows. It goes on if the player is closed, and stops when told.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use sinephile_subtitles::made;
use sinephile_whisper::draft::Draft;
use sinephile_whisper::film::{self, Ended};
use sinephile_whisper::timed::{Task, Timed};
use sinephile_whisper::voices::Syllables;
use specta::Type;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

/// The language they are written in: the model puts any other into English.
const WRITTEN_IN: &str = "en";

/// The film being heard.
struct Making {
    target: String,
    title: String,
    done: f64,
    stop: Arc<AtomicBool>,
}
static MAKING: Mutex<Option<Making>> = Mutex::new(None);

/// Whether this PC can make subtitles, and which film it is making them for.
#[derive(Debug, Clone, Serialize, Type)]
pub struct MadeView {
    /// This PC's tier runs it (Tier 2, `Capability::LocalTranscription`).
    pub allowed: bool,
    /// Its model is here.
    pub ready: bool,
    /// What fetching it takes, for the button.
    pub bytes: f64,
    /// The language the playing film's sound says it is in (`fr`): anything but English is put into English.
    pub spoken: Option<String>,
    pub making: Option<MakingView>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct MakingView {
    pub title: String,
    /// It is the film that is playing.
    pub playing: bool,
    /// 0 to 1.
    pub done: f64,
}

/// Progress of fetching the model, as the `subtitle-model` event.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SubtitleModelProgress {
    pub done: f64,
    pub of: f64,
}

/// How far a film has been heard, as the `subtitles-made` event.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SubtitlesMade {
    pub title: String,
    /// 0 to 1: at the end, 1 if the whole film was heard and 0 if not.
    pub done: f64,
    pub ended: bool,
    /// Why it ended before the whole film was heard, if not because it was told to.
    pub problem: Option<String>,
}

fn model(state: &AppState) -> (bool, Option<PathBuf>) {
    let allowed = state
        .effective_tier()
        .allows(crate::tiers::Capability::LocalTranscription);
    let dir = state
        .data_dir()
        .map(|d| sinephile_whisper::film_model::dir_in(&d))
        .filter(|d| sinephile_whisper::film_model::present(d));
    (allowed, dir)
}

#[tauri::command]
#[specta::specta]
pub fn subtitles_made_status(state: State<'_, AppState>) -> MadeView {
    let (allowed, dir) = model(&state);
    let playing = super::subtitles::playing();
    MadeView {
        allowed,
        ready: dir.is_some(),
        bytes: sinephile_whisper::film_model::bytes() as f64,
        spoken: state.player().and_then(|rt| spoken(&rt.player.tracks())),
        making: MAKING.lock().ok().and_then(|m| {
            m.as_ref().map(|m| MakingView {
                title: m.title.clone(),
                playing: playing.as_deref() == Some(m.target.as_str()),
                done: m.done,
            })
        }),
    }
}

/// Fetch the model (behind a button that says its size): `subtitle-model` events as it comes, each file checked
/// against its pinned hash and deleted if it fails.
#[tauri::command]
#[specta::specta]
pub async fn subtitles_get_model(app: AppHandle) -> Result<(), String> {
    let data = app
        .state::<AppState>()
        .data_dir()
        .ok_or("the data folder is not open yet")?;
    let assets = sinephile_catalogue::assets::film_speech_assets(&data);
    let of = sinephile_catalogue::assets::total_bytes(&assets) as f64;
    let mut before = 0.0;
    for asset in &assets {
        let done_before = before;
        sinephile_catalogue::assets::download(asset, |p| {
            let done = done_before + p.downloaded as f64;
            let _ = app.emit("subtitle-model", SubtitleModelProgress { done, of });
        })
        .await
        .map_err(|e| e.to_string())?;
        before += asset.bytes as f64;
    }
    Ok(())
}

/// Forget the model (Settings). What was made with it stays.
#[tauri::command]
#[specta::specta]
pub async fn subtitles_remove_model(state: State<'_, AppState>) -> Result<(), String> {
    stop();
    if let Some(dir) = model(&state).1 {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Start making subtitles for the film that is playing, titled `title`.
#[tauri::command]
#[specta::specta]
pub async fn subtitles_make(
    app: AppHandle,
    state: State<'_, AppState>,
    title: String,
) -> Result<(), String> {
    let (true, Some(dir)) = model(&state) else {
        return Err("The speech model is not on this PC yet.".into());
    };
    let rt = state.player().ok_or("nothing is playing")?;
    let target = super::subtitles::playing().ok_or("nothing is playing")?;
    let data = state.data_dir().ok_or("the data folder is not open yet")?;
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut making = MAKING.lock().map_err(|e| e.to_string())?;
        if let Some(m) = making.as_ref() {
            return Err(format!("Subtitles are being made for {} first.", m.title));
        }
        *making = Some(Making {
            target: target.clone(),
            title: title.clone(),
            done: 0.0,
            stop: stop.clone(),
        });
    }
    let now = rt.player.state();
    let ms = |s: Option<f64>| (s.unwrap_or(0.0) * 1000.0) as i64;
    let film = Film {
        draft: Draft::new(ms(now.position), ms(now.duration)),
        stream: rt.player.sound_stream(),
        language: spoken(&rt.player.tracks()),
        key: super::subtitles::file_key(&target),
        target,
        title,
        data,
        stop,
    };
    std::thread::spawn(move || {
        let title = film.title.clone();
        let ended = film.make(&app, &dir);
        MAKING.lock().unwrap_or_else(|e| e.into_inner()).take();
        match &ended {
            Ok(ended) => tracing::info!(?ended, "subtitles made on this PC"),
            Err(why) => tracing::warn!(%why, "subtitles could not be made"),
        }
        let _ = app.emit(
            "subtitles-made",
            SubtitlesMade {
                title,
                done: f64::from(u8::from(matches!(ended, Ok(Ended::Complete)))),
                ended: true,
                problem: ended.err(),
            },
        );
    });
    Ok(())
}

/// Stop, keeping nothing.
#[tauri::command]
#[specta::specta]
pub fn subtitles_make_stop() {
    stop();
}

fn stop() {
    if let Ok(making) = MAKING.lock() {
        if let Some(m) = making.as_ref() {
            m.stop.store(true, Ordering::SeqCst);
        }
    }
}

/// The language of the sound that is playing, as the model names it. `None` when the file does not say.
fn spoken(tracks: &[sinephile_player::Track]) -> Option<String> {
    tracks
        .iter()
        .find(|t| t.kind == "audio" && t.selected)
        .and_then(|t| t.lang.as_deref())
        .map(sinephile_subtitles::plan::primary)
        .filter(|l| l != "und")
}

struct Film {
    target: String,
    title: String,
    data: PathBuf,
    /// What its subtitles are kept under.
    key: String,
    /// The stream that is playing, as FFmpeg counts them.
    stream: Option<u32>,
    language: Option<String>,
    draft: Draft,
    stop: Arc<AtomicBool>,
}

impl Film {
    fn make(mut self, app: &AppHandle, model: &Path) -> Result<Ended, String> {
        let result = self.hear(app, model);
        if !matches!(result, Ok(Ended::Complete)) {
            made::forget_draft(&self.data, &self.key, WRITTEN_IN);
            return result;
        }
        self.show(app)?;
        made::finish(&self.data, &self.key, WRITTEN_IN).map_err(|e| e.to_string())?;
        result
    }

    fn hear(&mut self, app: &AppHandle, model: &Path) -> Result<Ended, String> {
        let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 4).clamp(2, 6));
        let mut ears = Timed::load(model, threads).map_err(|e| e.to_string())?;
        let task = |language: &str| {
            if language == WRITTEN_IN {
                Task::Transcribe
            } else {
                Task::Translate
            }
        };
        // What the file says, if the model knows it; else what it hears.
        let told = self.language.as_deref();
        if !told.is_some_and(|l| ears.expect(l, task(l)).is_ok()) {
            ears.expect_any().map_err(|e| e.to_string())?;
        }
        for (pass, (from, to)) in self.draft.passes().into_iter().enumerate() {
            let mut sound =
                sinephile_subtitles::plan::ffmpeg_sound(&self.target, self.stream, from, to)
                    .stdout(Stdio::piped())
                    .spawn()
                    .map_err(|e| format!("The film's sound could not be read: {e}"))?;
            let pipe = sound.stdout.take().ok_or("no sound")?;
            let mut problem = None;
            let ended = film::listen(pipe, from, &mut Syllables, &mut ears, |lines, at| {
                let show = self.draft.take(lines);
                let done = self.draft.done(pass, at);
                if let Ok(mut making) = MAKING.lock() {
                    if let Some(m) = making.as_mut() {
                        m.done = done;
                    }
                }
                let _ = app.emit(
                    "subtitles-made",
                    SubtitlesMade {
                        title: self.title.clone(),
                        done,
                        ended: false,
                        problem: None,
                    },
                );
                if show {
                    problem = self.show(app).err();
                }
                problem.is_none() && !self.stop.load(Ordering::SeqCst)
            });
            // Stopped early it is still writing, to no one; heard to its end it is let finish, and says how it went.
            if !matches!(ended, Ok(Ended::Complete)) {
                let _ = sound.kill();
            }
            let read = sound.wait();
            if let Some(why) = problem {
                return Err(why);
            }
            match ended.map_err(|e| e.to_string())? {
                Ended::Stopped => return Ok(Ended::Stopped),
                // A stream that broke off is not a film heard to its end.
                Ended::Complete if !read.is_ok_and(|s| s.success()) => {
                    return Err("The film's sound could not be read to the end.".into())
                }
                Ended::Complete => {}
            }
        }
        Ok(Ended::Complete)
    }

    /// Write the draft down, and show it if this film is still the one playing: the first time as a new track.
    fn show(&self, app: &AppHandle) -> Result<(), String> {
        let path = made::write_draft(&self.data, &self.key, WRITTEN_IN, &self.draft.srt())
            .map_err(|e| e.to_string())?;
        super::subtitles::show_made(&app.state::<AppState>(), &self.target, &path, WRITTEN_IN);
        Ok(())
    }
}
