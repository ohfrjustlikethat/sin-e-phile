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
