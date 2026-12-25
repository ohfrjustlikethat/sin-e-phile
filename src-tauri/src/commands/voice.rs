//! Voice search (Phase 21, docs/specs/voice-search.md), wiring only: `crates/voice` listens and cleans.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::Serialize;
use sinephile_persistence::repositories::media::MediaRepository;
use sinephile_voice::{clean, sapi};
use specta::Type;
use tauri::{AppHandle, Emitter, State};

use crate::state::AppState;

/// How many of the most-voted titles are offered to the recogniser beside dictation (`eval voice --phrases`).
const PHRASES: i64 = 5_000;
/// The longest a listen lasts.
const MAX: Duration = Duration::from_secs(8);

static CANCEL: AtomicBool = AtomicBool::new(false);
static RECOGNIZER: OnceLock<Option<String>> = OnceLock::new();
static TITLES: tokio::sync::OnceCell<Arc<Vec<String>>> = tokio::sync::OnceCell::const_new();

/// Whether the voice key is shown, and which engine hears.
#[derive(Debug, Clone, Serialize, Type)]
pub struct VoiceStatusView {
    pub available: bool,
    pub engine: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn voice_status() -> Result<VoiceStatusView, String> {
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
        available: engine.is_some(),
        engine,
    })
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
    let phrases = titles(&state).await;
    CANCEL.store(false, Ordering::SeqCst);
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
