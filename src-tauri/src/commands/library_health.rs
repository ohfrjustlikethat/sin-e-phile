//! Appendix F, I27: library health in Settings, Library. The report and the probing are
//! `sinephile_library::health`; this is the IPC surface and the titles the page shows.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use sinephile_library::health::{check, describe, probe_all, second_copy};
use sinephile_library::probe::{ffprobe, ffprobe_version};
use sinephile_persistence::repositories::{LibraryRepository, LocalFile, MediaRepository};
use sinephile_persistence::Db;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct HealthFileView {
    pub id: i32,
    pub path: String,
    /// "4K · HEVC · 4.2 GB".
    pub about: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct DuplicateView {
    pub title: String,
    pub keep: HealthFileView,
    pub others: Vec<HealthFileView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct GapView {
    pub title: String,
    pub season: i32,
    pub missing: Vec<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct HealthView {
    pub duplicates: Vec<DuplicateView>,
    pub gaps: Vec<GapView>,
    pub unplayable: Vec<HealthFileView>,
    /// Files not checked yet: whether they play is known once they are.
    pub unprobed: i32,
}

/// Progress of "Check every file", as the `library-health` event.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct HealthProgress {
    pub done: i32,
    pub of: i32,
}

fn file_view(f: &LocalFile) -> HealthFileView {
    HealthFileView {
        id: f.id as i32,
        path: f.path.clone(),
        about: describe(f),
    }
}

async fn title(db: &Db, id: i64) -> String {
    match MediaRepository::new(db).by_id(id).await {
        Ok(Some(m)) => match m.release_year {
            Some(y) => format!("{} ({y})", m.primary_title),
            None => m.primary_title,
        },
        _ => "A title no longer in the catalogue".into(),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn library_health(state: State<'_, AppState>) -> Result<HealthView, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let h = check(&db).await.map_err(|e| e.to_string())?;
    let mut duplicates = Vec::new();
    for d in &h.duplicates {
        let title = match d.place {
            Some((series, season, episode)) => {
                format!(
                    "{}, season {season}, episode {episode}",
                    title(&db, series).await
                )
            }
            None => title(&db, d.media_item_id).await,
        };
        duplicates.push(DuplicateView {
            title,
            keep: file_view(&d.keep),
            others: d.others.iter().map(file_view).collect(),
        });
    }
    let mut gaps = Vec::new();
    for g in &h.gaps {
        gaps.push(GapView {
            title: title(&db, g.series_id).await,
            season: g.season as i32,
            missing: g.missing.iter().map(|n| *n as i32).collect(),
        });
    }
    Ok(HealthView {
        duplicates,
        gaps,
        unplayable: h.unplayable.iter().map(|a| file_view(&a.file)).collect(),
        unprobed: h.unprobed as i32,
    })
}

/// Probe every file not checked yet, so the report can say which will not play. Refused without FFprobe: every
/// file would read as broken. Returns how many were checked.
#[tauri::command]
#[specta::specta]
pub async fn library_check_files(app: AppHandle) -> Result<i32, String> {
    let db = app
        .state::<AppState>()
        .db()
        .ok_or("the library is still opening")?;
    if ffprobe_version().is_none() {
        return Err(
            "FFmpeg is not set up, so files cannot be checked. Settings, About says how to add it."
                .into(),
        );
    }
    let progress = |done: usize, of: usize| {
        let _ = app.emit(
            "library-health",
            HealthProgress {
                done: done as i32,
                of: of as i32,
            },
        );
    };
    let n = probe_all(&db, ffprobe, &progress)
        .await
        .map_err(|e| e.to_string())?;
    Ok(n as i32)
}

/// Keep the better copy: this one, another copy of a title that has a better one here, goes to the Recycle Bin and
/// leaves the library. Refused for any file that is not such a copy, so the only copy of anything is never removed.
#[tauri::command]
#[specta::specta]
pub async fn library_remove_copy(app: AppHandle, id: i32) -> Result<(), String> {
    let db = app
        .state::<AppState>()
        .db()
        .ok_or("the library is still opening")?;
    let h = check(&db).await.map_err(|e| e.to_string())?;
    let copy = second_copy(&h, i64::from(id))
        .cloned()
        .ok_or("that file is not a second copy of anything, so it stays")?;
    sinephile_desktop::win::recycle(std::path::Path::new(&copy.path)).map_err(|e| e.message())?;
    LibraryRepository::new(&db)
        .delete_file(copy.id)
        .await
        .map_err(|e| e.to_string())?;
    let _ = app.emit("library-changed", 0);
    Ok(())
}
