//! Watch stats (Phase 20, ADR-0043), what is on this PC (Appendix F, I32), and saving a share card (I61). **Thin**:
//! the counting is `sinephile_taste::stats`'; the card is drawn by the page.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _, State};

use crate::commands::home::{home_cards, HomeCard};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ReturnedView {
    pub person_id: i32,
    pub name: String,
    pub films: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct DecadeView {
    pub decade: i32,
    pub titles: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RatedView {
    pub card: HomeCard,
    pub halves: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct YearView {
    pub year: i32,
    pub hours: f64,
    pub films: i32,
    pub episodes: i32,
    pub first_time: i32,
    /// Films watched each month, January first.
    pub by_month: Vec<i32>,
    pub top_genre: Option<String>,
    pub top_country: Option<String>,
    pub best: Vec<RatedView>,
    pub oldest: Option<HomeCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ShelfView {
    pub resolution: String,
    pub codec: String,
    pub files: i32,
    pub bytes: f64,
    pub hours: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct StatsView {
    pub hours: f64,
    pub films: i32,
    pub episodes: i32,
    pub directors: Vec<ReturnedView>,
    pub decades: Vec<DecadeView>,
    pub year: YearView,
    /// What is on this PC, by resolution and codec.
    pub shelves: Vec<ShelfView>,
    /// What was read; `None` for somebody who reads nothing here.
    pub read: Option<ReadView>,
}

/// What was read, and by whom most of it was (Phase 26).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ReadView {
    pub hours: f64,
    pub works: i32,
    pub parts: i32,
    pub year_parts: i32,
    pub makers: Vec<ReadMaker>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ReadMaker {
    pub name: String,
    pub works: i32,
}

/// The profile watching's stats, its `year` in film.
#[tauri::command]
#[specta::specta]
pub async fn watch_stats(state: State<'_, AppState>, year: i32) -> Result<StatsView, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let (s, shelves) = sinephile_taste::stats::gather(&db, me, i64::from(year))
        .await
        .map_err(|e| e.to_string())?;
    let read = sinephile_taste::stats::gather_read(&db, me, i64::from(year))
        .await
        .map_err(|e| e.to_string())?;
    let best_ids: Vec<i64> = s.year.best.iter().map(|b| b.0).collect();
    let best_cards = home_cards(&db, &best_ids).await?;
    let best = s
        .year
        .best
        .iter()
        .filter_map(|(id, h)| {
            Some(RatedView {
                card: best_cards.iter().find(|c| i64::from(c.id) == *id)?.clone(),
                halves: *h as i32,
            })
        })
        .collect();
    let oldest = match s.year.oldest {
        Some((id, _)) => home_cards(&db, &[id]).await?.into_iter().next(),
        None => None,
    };
    Ok(StatsView {
        hours: s.hours,
        films: s.films as i32,
        episodes: s.episodes as i32,
        directors: s
            .directors
            .into_iter()
            .map(|d| ReturnedView {
                person_id: d.person_id as i32,
                name: d.name,
                films: d.films as i32,
            })
            .collect(),
        decades: s
            .decades
            .into_iter()
            .map(|(decade, n)| DecadeView {
                decade: decade as i32,
                titles: n as i32,
            })
            .collect(),
        year: YearView {
            year: s.year.year as i32,
            hours: s.year.hours,
            films: s.year.films as i32,
            episodes: s.year.episodes as i32,
            first_time: s.year.first_time as i32,
            by_month: s.year.by_month.iter().map(|n| *n as i32).collect(),
            top_genre: s.year.top_genre,
            top_country: s.year.top_country,
            best,
            oldest,
        },
        read: (read.hours > 0.0 || read.parts > 0).then(|| ReadView {
            hours: read.hours,
            works: read.works as i32,
            parts: read.parts as i32,
            year_parts: read.year_parts as i32,
            makers: read
                .makers
                .into_iter()
                .map(|(name, works)| ReadMaker {
                    name,
                    works: works as i32,
                })
                .collect(),
        }),
        shelves: shelves
            .into_iter()
            .map(|x| ShelfView {
                resolution: x.resolution,
                codec: x.codec,
                files: x.files as i32,
                bytes: x.bytes as f64,
                hours: x.seconds as f64 / 3_600.0,
            })
            .collect(),
    })
}

/// Save a share card the page drew (a PNG) into a folder Windows' picker asks for (Appendix F, I61). The file written,
/// or `None` when the picker was cancelled. Nothing is sent anywhere: sharing it is the person's to do.
#[tauri::command]
#[specta::specta]
pub async fn save_share_card(
    app: AppHandle,
    png: Vec<u8>,
    name: String,
) -> Result<Option<String>, String> {
    if !png.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Err("that is not a PNG".into());
    }
    let owner = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize);
    let Some(folder) = tauri::async_runtime::spawn_blocking(move || {
        std::thread::spawn(move || crate::commands::library::picker::folder(owner))
            .join()
            .unwrap_or(None)
    })
    .await
    .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let path = std::path::PathBuf::from(folder).join(format!(
        "sin-e-phile-{}.png",
        if stem.is_empty() { "card" } else { &stem }
    ));
    std::fs::write(&path, png).map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}
