//! A profile's lists (Phase 20, 20.1): the Watchlist and named lists, their order, priority, notes and tags. Thin:
//! everything is `ListRepository` (crates/persistence); `list: None` is the Watchlist.

use serde::{Deserialize, Serialize};
use tauri::State;

use sinephile_persistence::repositories::{ListRef, ListRepository};

use crate::commands::home::{home_cards, HomeCard};
use crate::state::AppState;

/// A named list, as the lists column shows it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ListView {
    pub id: i32,
    pub name: String,
    pub description: Option<String>,
    pub count: i32,
}

/// One title on a list, in the list's order.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ListEntryView {
    pub card: HomeCard,
    /// 0 none to 3 most.
    pub priority: i32,
    pub note: Option<String>,
    pub added_at: Option<String>,
    pub tags: Vec<String>,
}

/// A tag and how many titles carry it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct TagCount {
    pub tag: String,
    pub count: i32,
}

fn which(list: Option<i32>) -> ListRef {
    list.map_or(ListRef::Watchlist, |id| ListRef::Named(i64::from(id)))
}

/// This profile's named lists.
#[tauri::command]
#[specta::specta]
pub async fn lists(state: State<'_, AppState>) -> Result<Vec<ListView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    Ok(ListRepository::new(&db)
        .lists(me)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|l| ListView {
            id: l.id as i32,
            name: l.name,
            description: l.description,
            count: l.count as i32,
        })
        .collect())
}

/// Make a named list; its id.
#[tauri::command]
#[specta::specta]
pub async fn create_list(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
) -> Result<i32, String> {
    if name.trim().is_empty() {
        return Err("A list needs a name.".into());
    }
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    ListRepository::new(&db)
        .create_list(me, &name, description.as_deref())
        .await
        .map(|id| id as i32)
        .map_err(|e| e.to_string())
}

/// Rename a named list, or change what it says it is.
#[tauri::command]
#[specta::specta]
pub async fn rename_list(
    state: State<'_, AppState>,
    id: i32,
    name: String,
    description: Option<String>,
) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("A list needs a name.".into());
    }
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    ListRepository::new(&db)
        .rename_list(me, i64::from(id), &name, description.as_deref())
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Delete a named list (its titles stay everywhere else).
#[tauri::command]
#[specta::specta]
pub async fn delete_list(state: State<'_, AppState>, id: i32) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    ListRepository::new(&db)
        .delete_list(me, i64::from(id))
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// A list's titles in its order, with their priority, note and tags.
#[tauri::command]
#[specta::specta]
pub async fn list_entries(
    state: State<'_, AppState>,
    list: Option<i32>,
) -> Result<Vec<ListEntryView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let entries = ListRepository::new(&db)
        .entries(me, which(list))
        .await
        .map_err(|e| e.to_string())?;
    let ids: Vec<i64> = entries.iter().map(|e| e.media_item_id).collect();
    let cards = home_cards(&db, &ids).await?;
    // home_cards leaves out a title it cannot describe; pair by id, never by position.
    Ok(entries
        .into_iter()
        .filter_map(|e| {
            let card = cards
                .iter()
                .find(|c| i64::from(c.id) == e.media_item_id)?
                .clone();
            Some(ListEntryView {
                card,
                priority: e.priority as i32,
                note: e.note,
                added_at: e.added_at,
                tags: e.tags,
            })
        })
        .collect())
}

/// Put a title on a named list (at its end); whether it was added.
#[tauri::command]
#[specta::specta]
pub async fn add_to_list(state: State<'_, AppState>, list: i32, id: i32) -> Result<bool, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    ListRepository::new(&db)
        .add_to_list(me, i64::from(list), i64::from(id))
        .await
        .map_err(|e| e.to_string())
}

/// Take a title off a named list; whether it was on it.
#[tauri::command]
#[specta::specta]
pub async fn remove_from_list(
    state: State<'_, AppState>,
    list: i32,
    id: i32,
) -> Result<bool, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    ListRepository::new(&db)
        .remove_from_list(me, i64::from(list), i64::from(id))
        .await
        .map_err(|e| e.to_string())
}

/// Move a title to place `to` (0 the top) on a list.
#[tauri::command]
#[specta::specta]
pub async fn move_in_list(
    state: State<'_, AppState>,
    list: Option<i32>,
    id: i32,
    to: i32,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    ListRepository::new(&db)
        .move_entry(me, which(list), i64::from(id), to.max(0) as usize)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Set a title's priority (0 to 3) and note on a list.
#[tauri::command]
#[specta::specta]
pub async fn set_list_entry(
    state: State<'_, AppState>,
    list: Option<i32>,
    id: i32,
    priority: i32,
    note: Option<String>,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    ListRepository::new(&db)
        .set_entry(
            me,
            which(list),
            i64::from(id),
            i64::from(priority),
            note.as_deref(),
        )
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Replace a title's tags for this profile.
#[tauri::command]
#[specta::specta]
pub async fn set_title_tags(
    state: State<'_, AppState>,
    id: i32,
    tags: Vec<String>,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    ListRepository::new(&db)
        .set_tags(me, i64::from(id), &tags)
        .await
        .map_err(|e| e.to_string())
}

/// Every tag this profile uses, most used first.
#[tauri::command]
#[specta::specta]
pub async fn all_tags(state: State<'_, AppState>) -> Result<Vec<TagCount>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    Ok(ListRepository::new(&db)
        .all_tags(me)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(tag, count)| TagCount {
            tag,
            count: count as i32,
        })
        .collect())
}

/// The named lists a title is on (the title page's and the card menu's "Add to a list").
#[tauri::command]
#[specta::specta]
pub async fn title_lists(state: State<'_, AppState>, id: i32) -> Result<Vec<i32>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    Ok(ListRepository::new(&db)
        .lists_with(me, i64::from(id))
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|id| id as i32)
        .collect())
}

/// One title in a smart view (Phase 20, 20.2), with why in parts the page puts into words.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ShownView {
    pub id: i32,
    /// "here" | "downloaded" | "free" | "sources" | "none_found" | "fits" | "mood" | "found".
    pub why: String,
    pub streams: Option<i32>,
    /// When the sources answered, or when the title was found, as stored (`2026-12-25T10:00:00Z`).
    pub at: Option<String>,
    pub minutes: Option<i32>,
    /// When a film that fits would end, minutes past midnight.
    pub done_by: Option<i32>,
    pub closeness: Option<f32>,
}

/// A mood the person can choose for "Matches your mood".
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct MoodChoice {
    pub key: String,
    pub title: String,
}

/// Every smart view of one list (docs/specs/smart-views.md).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ListViews {
    pub available: Vec<ShownView>,
    pub hard: Vec<ShownView>,
    pub tonight: Vec<ShownView>,
    /// Titles on the list with no runtime, which Tonight cannot judge.
    pub tonight_unknown: i32,
    /// The longest that fits now, in minutes.
    pub tonight_limit: i32,
    /// When tonight ends for this profile, minutes past midnight.
    pub tonight_ends: i32,
    /// The mood asked for; `None` when none was, or without a meaning index.
    pub mood: Option<Vec<ShownView>>,
    pub newly: Vec<ShownView>,
    pub moods: Vec<MoodChoice>,
}

fn shown(v: Vec<sinephile_taste::views::Shown>) -> Vec<ShownView> {
    use sinephile_persistence::time::iso_of;
    use sinephile_taste::views::Why;
    v.into_iter()
        .map(|s| {
            let mut out = ShownView {
                id: s.id as i32,
                why: String::new(),
                streams: None,
                at: None,
                minutes: None,
                done_by: None,
                closeness: None,
            };
            match s.why {
                Why::OnThisPc => out.why = "here".into(),
                Why::Downloaded => out.why = "downloaded".into(),
                Why::FreeToStream => out.why = "free".into(),
                Why::Sources {
                    streams,
                    checked_at,
                } => {
                    out.why = "sources".into();
                    out.streams = Some(streams as i32);
                    out.at = Some(iso_of(checked_at));
                }
                Why::NoSource { checked_at } => {
                    out.why = "none_found".into();
                    out.at = Some(iso_of(checked_at));
                }
                Why::FitsTonight { minutes, done_by } => {
                    out.why = "fits".into();
                    out.minutes = Some(minutes as i32);
                    out.done_by = Some(done_by as i32);
                }
                Why::CloseToMood { closeness } => {
                    out.why = "mood".into();
                    out.closeness = Some(closeness);
                }
                Why::Found { at } => {
                    out.why = "found".into();
                    out.at = Some(iso_of(at));
                }
            }
            out
        })
        .collect()
}

/// The profile setting for when tonight ends, minutes past midnight.
const TONIGHT_ENDS: &str = "lists.tonight_ends";

/// Every smart view of a list, at `minute_of_day` (the page's own clock, so the viewer's time zone), with
/// "Matches your mood" for `mood` when one is chosen.
#[tauri::command]
#[specta::specta]
pub async fn list_views(
    state: State<'_, AppState>,
    list: Option<i32>,
    mood: Option<String>,
    minute_of_day: i32,
) -> Result<ListViews, String> {
    use sinephile_persistence::repositories::CredentialRepository;
    use sinephile_taste::views;
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let which = which(list);
    let tonight_ends = CredentialRepository::new(&db)
        .get(me, TONIGHT_ENDS)
        .await
        .map_err(|e| e.to_string())?
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|m| (0..24 * 60).contains(m))
        .unwrap_or(views::BEDTIME);
    // Each title's closeness to the chosen mood, and the mood's cut, from the meaning index when there is one.
    let chosen = mood.as_deref().and_then(|k| {
        sinephile_taste::mood::MOODS
            .iter()
            .find(|m| m.key == k)
            .copied()
    });
    let mut closeness = std::collections::HashMap::new();
    let mut cut = None;
    if let (Some(m), Some(engine)) = (chosen, state.engine()) {
        let ids: Vec<i64> = ListRepository::new(&db)
            .entries(me, which)
            .await
            .map_err(|e| e.to_string())?
            .iter()
            .map(|e| e.media_item_id)
            .collect();
        let mut engine = engine.lock().await;
        if let Some(s) = engine.semantic_mut() {
            if let Some(v) = crate::commands::home::MODELS
                .moods
                .get(&m, |t| s.embedder.embed_query(t).ok())
            {
                cut = views::mood_cut(&*s, &v, s.index.len());
                closeness = views::closeness_to(&*s, &v, &ids);
            }
        }
    }
    let facts = views::gather(&db, me, which, &closeness)
        .await
        .map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let minute = i64::from(minute_of_day).rem_euclid(24 * 60);
    let (tonight, unknown) = views::short_enough(&facts, minute, tonight_ends);
    Ok(ListViews {
        available: shown(views::available_now(&facts, now)),
        hard: shown(views::hard_to_find(&facts, now)),
        tonight: shown(tonight),
        tonight_unknown: unknown as i32,
        tonight_limit: views::tonight_limit(minute, tonight_ends) as i32,
        tonight_ends: tonight_ends as i32,
        mood: chosen
            .zip(cut)
            .map(|(m, cut)| shown(views::by_mood(&facts, cut, m.max_minutes))),
        newly: shown(views::newly_available(&facts, now)),
        moods: sinephile_taste::mood::MOODS
            .iter()
            .map(|m| MoodChoice {
                key: m.key.into(),
                title: m.title.into(),
            })
            .collect(),
    })
}

/// When tonight ends for this profile, minutes past midnight (Short enough for tonight).
#[tauri::command]
#[specta::specta]
pub async fn set_tonight_ends(state: State<'_, AppState>, minutes: i32) -> Result<(), String> {
    use sinephile_persistence::repositories::CredentialRepository;
    if !(0..24 * 60).contains(&minutes) {
        return Err("A time of day, please.".into());
    }
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    CredentialRepository::new(&db)
        .set(me, TONIGHT_ENDS, &minutes.to_string())
        .await
        .map_err(|e| e.to_string())
}

/// Whether the sources are asked daily about what is on the lists, and when they last were.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ListCheck {
    pub on: bool,
    pub checked_at: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn list_check(state: State<'_, AppState>) -> Result<ListCheck, String> {
    use sinephile_persistence::repositories::ProfileRepository;
    let db = state.db().ok_or("the library is still opening")?;
    let settings = ProfileRepository::new(&db);
    let off = settings
        .setting(sinephile_playback::CHECK_SETTING)
        .await
        .map_err(|e| e.to_string())?
        .as_deref()
        == Some("off");
    Ok(ListCheck {
        on: !off,
        checked_at: settings
            .setting(sinephile_playback::CHECKED_SETTING)
            .await
            .map_err(|e| e.to_string())?,
    })
}

/// Turn the daily check of the lists' sources on or off.
#[tauri::command]
#[specta::specta]
pub async fn set_list_check(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    use sinephile_persistence::repositories::ProfileRepository;
    let db = state.db().ok_or("the library is still opening")?;
    ProfileRepository::new(&db)
        .set_setting(
            sinephile_playback::CHECK_SETTING,
            if on { "on" } else { "off" },
        )
        .await
        .map_err(|e| e.to_string())
}
