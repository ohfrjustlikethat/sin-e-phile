//! Reset a Settings section to how it started (Appendix F, I55). **Thin**: each section's own setter, given its
//! defaults; what is not a preference (keys, folders, add-ons, profiles) is never reset.

use tauri::State;

use crate::state::AppState;

/// `section`: "subtitles" (languages and look; the OpenSubtitles key stays), "network" (limits and the adapter;
/// the streamed-films cache size stays, it is set under Downloads) or "downloads" (how many at once, the space).
#[tauri::command]
#[specta::specta]
pub async fn reset_settings(state: State<'_, AppState>, section: String) -> Result<(), String> {
    match section.as_str() {
        "subtitles" => {
            crate::commands::subtitles::set_subtitle_settings(
                state,
                crate::commands::subtitles::SubtitleSettings::default(),
            )
            .await
        }
        "network" => {
            let d = sinephile_torrent::settings::TorrentSettings::default();
            crate::commands::torrent::set_torrent_settings(
                state,
                d.download_limit_kib,
                d.upload_limit_kib,
                d.peer_limit,
                d.keep_seeding,
                d.seed_ratio_tenths,
                d.seed_hours,
                d.bind_interface,
            )
            .await
        }
        "downloads" => {
            crate::commands::downloads::set_downloads_settings(
                state,
                sinephile_downloads::manager::DEFAULT_MAX_ACTIVE as u32,
                None,
                false,
            )
            .await
        }
        other => Err(format!("there is no {other} section to reset")),
    }
}
