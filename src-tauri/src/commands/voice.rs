//! Voice search (Phase 21, docs/specs/voice-search.md), wiring only: `crates/voice` listens and cleans.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use sinephile_persistence::repositories::media::MediaRepository;
use sinephile_voice::{clean, sapi};
use specta::Type;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

/// How many of the most-voted titles are offered to the recogniser beside dictation (`eval voice --phrases`).
const PHRASES: i64 = 5_000;
/// The longest a listen lasts.
const MAX: Duration = Duration::from_secs(8);

static CANCEL: AtomicBool = AtomicBool::new(false);
static RECOGNIZER: OnceLock<Option<String>> = OnceLock::new();
static TITLES: tokio::sync::OnceCell<Arc<Vec<String>>> = tokio::sync::OnceCell::const_new();
/// Whisper, loaded at the first listen that uses it (D100).
static WHISPER: Mutex<Option<sinephile_whisper::Whisper>> = Mutex::new(None);

/// Whether the voice key is shown, and which engine hears.
#[derive(Debug, Clone, Serialize, Type)]
pub struct VoiceStatusView {
    pub available: bool,
    pub engine: Option<String>,
    /// D100: Whisper hears instead on Tier 2, once its files are here.
    pub whisper: WhisperView,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct WhisperView {
    /// This PC's tier runs it (Tier 2, `Capability::LocalTranscription`).
    pub allowed: bool,
    /// Its files are here.
    pub ready: bool,
    /// What fetching them takes, for the button.
    pub bytes: f64,
}

/// Progress of fetching Whisper's files, as the `voice-model` event.
#[derive(Debug, Clone, Serialize, serde::Deserialize, Type)]
pub struct VoiceModelProgress {
    pub done: f64,
    pub of: f64,
}

fn whisper_view(state: &AppState) -> (WhisperView, Option<std::path::PathBuf>) {
    let allowed = state
        .effective_tier()
        .allows(crate::tiers::Capability::LocalTranscription);
    let dir = state.data_dir().map(|d| sinephile_whisper::dir_in(&d));
    let ready = dir.as_deref().is_some_and(sinephile_whisper::present);
    let bytes = sinephile_whisper::FILES.iter().map(|f| f.1).sum::<u64>() as f64;
    (
        WhisperView {
            allowed,
            ready,
            bytes,
        },
        dir.filter(|_| allowed && ready),
    )
}

#[tauri::command]
#[specta::specta]
pub async fn voice_status(state: State<'_, AppState>) -> Result<VoiceStatusView, String> {
    let (whisper, hears) = whisper_view(&state);
    let engine = match RECOGNIZER.get() {
        Some(e) => e.clone(),
        None => {
            let found = tauri::async_runtime::spawn_blocking(sapi::recognizer)
                .await
                .map_err(|e| e.to_string())?;
            RECOGNIZER.get_or_init(|| found).clone()
        }
    };
    Ok(VoiceStatusView {
        available: engine.is_some() || hears.is_some(),
        engine: if hears.is_some() {
            Some("Whisper, on this PC".into())
        } else {
            engine
        },
        whisper,
    })
}

/// Fetch Whisper's files (Settings, Controller's button, which says their size first): `voice-model` events as they
/// come, each file checked against its pinned hash and deleted if it fails.
#[tauri::command]
#[specta::specta]
pub async fn voice_get_whisper(app: AppHandle) -> Result<(), String> {
    let data = app
        .state::<AppState>()
        .data_dir()
        .ok_or("the data folder is not open yet")?;
    let assets = sinephile_catalogue::assets::speech_assets(&data);
    let of = sinephile_catalogue::assets::total_bytes(&assets) as f64;
    let mut before = 0.0;
    for asset in &assets {
        let done_before = before;
        sinephile_catalogue::assets::download(asset, |p| {
            let _ = app.emit(
                "voice-model",
                VoiceModelProgress {
                    done: done_before + p.downloaded as f64,
                    of,
                },
            );
        })
        .await
        .map_err(|e| e.to_string())?;
        before += asset.bytes as f64;
    }
    Ok(())
}

async fn titles(state: &State<'_, AppState>) -> Arc<Vec<String>> {
    let Some(db) = state.db() else {
        return Arc::new(Vec::new());
    };
    TITLES
        .get_or_init(|| async move {
            let raw = MediaRepository::new(&db)
                .most_voted_titles(PHRASES)
                .await
                .unwrap_or_default();
            let mut out: Vec<String> = Vec::new();
            for t in raw.iter().filter_map(|t| clean::speakable(t)) {
                if !out.contains(&t) {
                    out.push(t);
                }
            }
            Arc::new(out)
        })
        .await
        .clone()
}

/// Listens on the default microphone once: what is heard so far comes as `voice-heard` events, and the cleaned
/// phrase is returned (None if nothing was heard, or it was cancelled).
#[tauri::command]
#[specta::specta]
pub async fn voice_listen(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    CANCEL.store(false, Ordering::SeqCst);
    // D100: on Tier 2, with its files here, Whisper hears; Windows' own speech otherwise.
    if let (_, Some(dir)) = whisper_view(&state) {
        let heard = tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
            let Some(samples) = sinephile_voice::mic::record(MAX, &CANCEL, |_| {}).map_err(|e| {
                format!("the microphone could not be used ({e}); Windows' Settings, Privacy, Microphone")
            })?
            else {
                return Ok(None);
            };
            if CANCEL.load(Ordering::SeqCst) {
                return Ok(None);
            }
            let mut loaded = WHISPER.lock().map_err(|e| e.to_string())?;
            if loaded.is_none() {
                *loaded = Some(sinephile_whisper::Whisper::load(&dir).map_err(|e| e.to_string())?);
            }
            let Some(whisper) = loaded.as_mut() else {
                return Ok(None);
            };
            let text = whisper.transcribe(&samples, 32).map_err(|e| e.to_string())?;
            let _ = app.emit("voice-heard", clean::query_from(&text));
            Ok(Some(text))
        })
        .await
        .map_err(|e| e.to_string())??;
        return Ok(heard
            .map(|h| clean::query_from(&h))
            .filter(|q| !q.is_empty()));
    }
    let phrases = titles(&state).await;
    let heard = tauri::async_runtime::spawn_blocking(move || {
        sapi::listen(sapi::Source::Microphone, MAX, &CANCEL, &phrases, |so_far| {
            let _ = app.emit("voice-heard", clean::query_from(so_far));
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| {
        format!("the microphone could not be used ({e}); Windows' Settings, Privacy, Microphone")
    })?;
    Ok(heard
        .map(|h| clean::query_from(&h))
        .filter(|q| !q.is_empty()))
}

/// Stops a listen (B on the keyboard).
#[tauri::command]
#[specta::specta]
pub fn voice_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}
