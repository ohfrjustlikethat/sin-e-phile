//! Home, first version, and first-run onboarding (SPEC.md Phase 14). **Thin**: the rails
//! are `sinephile_taste::home`'s; this fills in what a card shows.

use serde::{Deserialize, Serialize};
use tauri::State;

use sinephile_persistence::repositories::{
    CredentialRepository, LibraryRepository, MediaRepository, ProfileRepository,
};

use crate::state::AppState;

/// Set once the first-run wizard is finished or skipped; app-wide, not per profile.
const ONBOARDED: &str = "onboarding.done";

/// Each profile's taste model, kept until its signals change (Phase 15).
pub(crate) static MODELS: std::sync::LazyLock<sinephile_taste::model::ModelCache> =
    std::sync::LazyLock::new(Default::default);

/// What kind of title a card is, for its tone and its mark (Appendix F, I76).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    Film,
    Series,
    Anime,
}

impl From<sinephile_persistence::MediaKind> for CardKind {
    fn from(kind: sinephile_persistence::MediaKind) -> Self {
        use sinephile_persistence::MediaKind as K;
        match kind {
            K::Series | K::Episode => CardKind::Series,
            K::AnimeFilm | K::AnimeSeries => CardKind::Anime,
            _ => CardKind::Film,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct HomeCard {
    pub id: i32,
    pub title: String,
    pub year: Option<i32>,
    pub made_by: Option<String>,
    pub runtime_minutes: Option<i32>,
    /// A line beyond the card's own facts: "New: S2 E5" for a series with a new episode.
    pub note: Option<String>,
    /// How far into it, 0 to 1: Continue watching's bar (Phase 16).
    pub progress: Option<f64>,
    /// A show, rated season by season (ADR-0056); anything else is rated as a whole.
    pub is_show: bool,
    pub kind: CardKind,
}

/// A rail the profile hid from Home, by its key and the name it had (Appendix F, I44).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct HiddenRailView {
    pub key: String,
    pub title: String,
}

/// How this profile arranged Home: rails hidden, and rails pinned to the top in order (I44).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct HomeArrangement {
    pub hidden: Vec<HiddenRailView>,
    pub pinned: Vec<String>,
}

/// The films the built-in source serves whole (Appendix F, I41): the tiles' "Free to stream" mark (I43) and search's
/// Playable now chip.
#[tauri::command]
#[specta::specta]
pub async fn playable_ids(state: State<'_, AppState>) -> Result<Vec<u32>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    Ok(
        sinephile_persistence::repositories::PlayableRepository::new(&db)
            .list(10_000)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|id| u32::try_from(id).ok())
            .collect(),
    )
}

/// How this profile arranged Home (I44).
#[tauri::command]
#[specta::specta]
pub async fn home_arrangement(state: State<'_, AppState>) -> Result<HomeArrangement, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let stored = CredentialRepository::new(&db)
        .get(me, sinephile_taste::home::ARRANGEMENT)
        .await
        .map_err(|e| e.to_string())?;
    let a = sinephile_taste::home::Arrangement::parse(stored.as_deref());
    Ok(HomeArrangement {
        hidden: a
            .hidden
            .into_iter()
            .map(|h| HiddenRailView {
                key: h.key,
                title: h.title,
            })
            .collect(),
        pinned: a.pinned,
    })
}

/// Keep this profile's arrangement of Home (I44).
#[tauri::command]
#[specta::specta]
pub async fn set_home_arrangement(
    state: State<'_, AppState>,
    arrangement: HomeArrangement,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let a = sinephile_taste::home::Arrangement {
        hidden: arrangement
            .hidden
            .into_iter()
            .map(|h| sinephile_taste::home::HiddenRail {
                key: h.key,
                title: h.title,
            })
            .collect(),
        pinned: arrangement.pinned,
    };
    let json = serde_json::to_string(&a).map_err(|e| e.to_string())?;
    CredentialRepository::new(&db)
        .set(me, sinephile_taste::home::ARRANGEMENT, &json)
        .await
        .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RailView {
    pub key: String,
    pub title: String,
    pub items: Vec<HomeCard>,
}

/// Home's rails. `hour` is the viewer's local hour (0 to 23): the part of the day the
/// discovery engine learns and chooses in (Phase 18).
#[tauri::command]
#[specta::specta]
pub async fn home(state: State<'_, AppState>, hour: Option<u32>) -> Result<Vec<RailView>, String> {
    let ask = sinephile_taste::home::Ask { hour, ahead: false };
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let kids = crate::commands::profiles::kids(&state).await;
    let love = CredentialRepository::new(&db)
        .get(me, "taste.love")
        .await
        .map_err(|e| e.to_string())?;
    let rails = match state.engine() {
        Some(engine) => {
            let mut engine = engine.lock().await;
            sinephile_taste::home::rails_at(
                &db,
                engine.semantic_mut(),
                me,
                kids,
                love.as_deref(),
                &MODELS,
                ask,
            )
            .await
        }
        None => {
            sinephile_taste::home::rails_at(&db, None, me, kids, love.as_deref(), &MODELS, ask)
                .await
        }
    }
    .map_err(|e| e.to_string())?;
    // As this profile arranged it (Appendix F, I44).
    let arranged = CredentialRepository::new(&db)
        .get(me, sinephile_taste::home::ARRANGEMENT)
        .await
        .map_err(|e| e.to_string())?;
    let rails = sinephile_taste::home::arrange(
        rails,
        &sinephile_taste::home::Arrangement::parse(arranged.as_deref()),
    );

    let mut out = Vec::new();
    for r in rails {
        let mut items = home_cards(&db, &r.items).await?;
        for card in &mut items {
            card.note = r.notes.get(&i64::from(card.id)).cloned();
            card.progress = r.progress.get(&i64::from(card.id)).copied();
        }
        out.push(RailView {
            key: r.key.into(),
            title: r.title,
            items,
        });
    }
    Ok(out)
}

/// Surprise me's film (Phase 18, ADR-0043).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SurpriseView {
    pub id: i32,
    /// Why it was chosen, as its card on Home says it.
    pub note: Option<String>,
    /// In the library: it plays at once.
    pub on_this_pc: bool,
}

/// Surprise me: one film this profile will probably like, from what Home recommends now.
/// `None` when there is nothing to choose from.
#[tauri::command]
#[specta::specta]
pub async fn surprise_me(
    state: State<'_, AppState>,
    hour: Option<u32>,
) -> Result<Option<SurpriseView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let kids = crate::commands::profiles::kids(&state).await;
    let love = CredentialRepository::new(&db)
        .get(me, "taste.love")
        .await
        .map_err(|e| e.to_string())?;
    let ask = sinephile_taste::home::Ask { hour, ahead: false };
    // A new draw at each press.
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let view = |s: sinephile_taste::surprise::Surprise| SurpriseView {
        id: s.id as i32,
        note: s.note,
        on_this_pc: s.on_this_pc,
    };
    // From the rails Home built last, while they are current: no rebuild, and no wait for
    // the search engine (the author, 2026-11-21: "very slow").
    if let Some(chosen) =
        sinephile_taste::surprise::from_recent(&db, me, kids, love.as_deref(), &MODELS, ask, seed)
            .await
            .map_err(|e| e.to_string())?
    {
        return Ok(chosen.map(view));
    }
    let chosen = match state.engine() {
        Some(engine) => {
            let mut engine = engine.lock().await;
            sinephile_taste::surprise::surprise(
                &db,
                engine.semantic_mut(),
                me,
                kids,
                love.as_deref(),
                &MODELS,
                ask,
                seed,
            )
            .await
        }
        None => {
            sinephile_taste::surprise::surprise(
                &db,
                None,
                me,
                kids,
                love.as_deref(),
                &MODELS,
                ask,
                seed,
            )
            .await
        }
    }
    .map_err(|e| e.to_string())?;
    Ok(chosen.map(view))
}

/// What a viewer says of a recommended card (Phase 18).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Dismissal {
    NotForMe,
    NotRightNow,
    AlreadySeen,
}

impl Dismissal {
    fn key(self) -> &'static str {
        match self {
            Dismissal::NotForMe => "not_for_me",
            Dismissal::NotRightNow => "not_right_now",
            Dismissal::AlreadySeen => "already_seen",
        }
    }
}

/// "Not for me", "not right now" or "already seen" on a recommended card, said at `hour`
/// (local, 0 to 23). Home leaves the title out from now on (`sinephile_taste::discover`).
#[tauri::command]
#[specta::specta]
pub async fn dismiss(
    state: State<'_, AppState>,
    id: i32,
    kind: Dismissal,
    hour: Option<u32>,
) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    sinephile_taste::discover::dismiss(&db, me, i64::from(id), kind.key(), hour)
        .await
        .map_err(|e| e.to_string())
}

/// Take a dismissal back: the card's undo.
#[tauri::command]
#[specta::specta]
pub async fn undismiss(state: State<'_, AppState>, id: i32) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    sinephile_persistence::repositories::DiscoveryRepository::new(&db)
        .undismiss(me, i64::from(id))
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// This profile's Comfort to Adventure setting, 0 to 1.
#[tauri::command]
#[specta::specta]
pub async fn discovery_budget(state: State<'_, AppState>) -> Result<f64, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    sinephile_taste::discover::budget(&db, me)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn set_discovery_budget(state: State<'_, AppState>, value: f64) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    sinephile_taste::discover::set_budget(&db, me, value)
        .await
        .map_err(|e| e.to_string())
}

/// What a card shows for each title, in the order given; a title the catalogue no longer
/// holds is left out. One read for all of them (`MediaRepository::cards`).
pub(crate) async fn home_cards(
    db: &sinephile_persistence::Db,
    ids: &[i64],
) -> Result<Vec<HomeCard>, String> {
    let by_id: std::collections::HashMap<i64, sinephile_persistence::repositories::CardFacts> =
        MediaRepository::new(db)
            .cards(ids)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|c| (c.id, c))
            .collect();
    Ok(ids
        .iter()
        .filter_map(|id| by_id.get(id).cloned())
        .map(|c| HomeCard {
            id: c.id as i32,
            title: c.title,
            year: c.year.map(|y| y as i32),
            made_by: c.made_by,
            runtime_minutes: c.runtime_minutes.map(|r| r as i32),
            note: None,
            progress: None,
            is_show: matches!(
                c.kind,
                sinephile_persistence::MediaKind::Series
                    | sinephile_persistence::MediaKind::AnimeSeries
            ),
            kind: c.kind.into(),
        })
        .collect())
}

/// Of these titles, the ones this profile would like most, the best first (Phase 25: what is on television tonight).
pub(crate) async fn liked_of(
    state: &AppState,
    ids: &[i64],
    k: usize,
) -> Result<Vec<HomeCard>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let kids = crate::commands::profiles::kids(state).await;
    let today = sinephile_taste::model::day_of(&sinephile_downloads::now_iso()).unwrap_or(0.0);
    let best = match state.engine() {
        Some(engine) => {
            let mut engine = engine.lock().await;
            let semantic = engine.semantic_mut();
            sinephile_taste::on_air::best(&db, semantic, me, kids, &MODELS, today, ids, k).await
        }
        None => sinephile_taste::on_air::best(&db, None, me, kids, &MODELS, today, ids, k).await,
    };
    home_cards(&db, &best.map_err(|e| e.to_string())?).await
}

/// The watchlist page (Appendix F, I39): what this profile saved, newest first.
#[tauri::command]
#[specta::specta]
pub async fn watchlist(state: State<'_, AppState>) -> Result<Vec<HomeCard>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let ids = ProfileRepository::new(&db)
        .watchlist(me)
        .await
        .map_err(|e| e.to_string())?;
    home_cards(&db, &ids).await
}

/// What is on this PC: its shows (`shows`), or its films, by title (Phase 16: the Films
/// and TV Shows pages, before Phase 19 adds the catalogue around them).
#[tauri::command]
#[specta::specta]
pub async fn library_titles(
    state: State<'_, AppState>,
    shows: bool,
) -> Result<Vec<HomeCard>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let ids = LibraryRepository::new(&db)
        .library_titles(shows)
        .await
        .map_err(|e| e.to_string())?;
    home_cards(&db, &ids).await
}

/// The catalogue under Films (or, with `shows`, TV Shows), below what is on this PC
/// (Phase 16, brief item 9): most watched, new this year, and the main genres.
#[tauri::command]
#[specta::specta]
pub async fn catalogue_rails(
    state: State<'_, AppState>,
    shows: bool,
) -> Result<Vec<RailView>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let kids = crate::commands::profiles::kids(&state).await;
    let year = sinephile_taste::shelf::this_year();
    let rails = sinephile_taste::shelf::catalogue_rails(&db, shows, kids, year)
        .await
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rails {
        out.push(RailView {
            key: r.key.into(),
            title: r.title,
            items: home_cards(&db, &r.items).await?,
        });
    }
    Ok(out)
}

/// Continue watching at the top of Films (or, with `shows`, TV Shows): only its own kind
/// (Phase 16, the author's round 8). A show's card is the show, with the episode under it.
#[tauri::command]
#[specta::specta]
pub async fn continue_watching(
    state: State<'_, AppState>,
    shows: bool,
) -> Result<Vec<HomeCard>, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let kids = crate::commands::profiles::kids(&state).await;
    let picked = sinephile_taste::continuing::of_kind(&db, me, shows, kids, 20)
        .await
        .map_err(|e| e.to_string())?;
    let ids: Vec<i64> = picked.iter().map(|c| c.card).collect();
    let mut cards = home_cards(&db, &ids).await?;
    for (card, c) in cards.iter_mut().zip(&picked) {
        card.note = c.note.clone();
        card.progress = c.progress;
    }
    Ok(cards)
}

/// Whether a title is on this profile's watchlist.
#[tauri::command]
#[specta::specta]
pub async fn title_watchlisted(state: State<'_, AppState>, id: i32) -> Result<bool, String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    ProfileRepository::new(&db)
        .on_watchlist(me, i64::from(id))
        .await
        .map_err(|e| e.to_string())
}

/// Save a title to the watchlist, or take it off.
#[tauri::command]
#[specta::specta]
pub async fn set_watchlisted(state: State<'_, AppState>, id: i32, on: bool) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    let me = state.profile().await?;
    let profiles = ProfileRepository::new(&db);
    if on {
        profiles
            .add_to_watchlist(me, i64::from(id), None)
            .await
            .map_err(|e| e.to_string())?;
    } else {
        profiles
            .remove_from_watchlist(me, i64::from(id))
            .await
            .map_err(|e| e.to_string())?;
    }
    // What is saved is one of the taste model's signals.
    refresh_model(&state, me);
    Ok(())
}

/// Whether the first-run wizard has been finished or skipped.
#[tauri::command]
#[specta::specta]
pub async fn onboarding_done(state: State<'_, AppState>) -> Result<bool, String> {
    let db = state.db().ok_or("the library is still opening")?;
    Ok(ProfileRepository::new(&db)
        .setting(ONBOARDED)
        .await
        .map_err(|e| e.to_string())?
        .is_some())
}

#[tauri::command]
#[specta::specta]
pub async fn finish_onboarding(state: State<'_, AppState>) -> Result<(), String> {
    let db = state.db().ok_or("the library is still opening")?;
    ProfileRepository::new(&db)
        .set_setting(ONBOARDED, &sinephile_downloads::now_iso())
        .await
        .map_err(|e| e.to_string())
}

/// Build every profile's taste model in the background once the vector index is loaded,
/// so the first switch to a profile, and its first Home, do not pay for it (Phase 15, D82).
pub async fn warm_models(app: tauri::AppHandle) {
    use tauri::Manager as _;
    let state = app.state::<AppState>();
    let (db, engine) = loop {
        if let (Some(db), Some(engine)) = (state.db(), state.engine()) {
            break (db, engine);
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    };
    let Ok(profiles) = ProfileRepository::new(&db).all().await else {
        return;
    };
    let today = sinephile_taste::model::day_of(&sinephile_downloads::now_iso()).unwrap_or(0.0);
    // Each profile's Home too, for this part of the day, so even the first switch to a
    // profile shows its Home at once (B20): a Home is kept while nothing it is built from moves.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let offset = sinephile_downloads::measure::utc_offset_seconds();
    let ask = sinephile_taste::home::Ask {
        hour: Some(sinephile_downloads::measure::local_hour(now, offset) as u32),
        ahead: true,
    };
    for p in profiles {
        let mut engine = engine.lock().await;
        if let Some(s) = engine.semantic_mut() {
            if let Err(error) = MODELS.get(&db, s, p.id, today).await {
                tracing::warn!(%error, profile = p.id, "taste model not built");
            }
        }
        let love = CredentialRepository::new(&db)
            .get(p.id, "taste.love")
            .await
            .ok()
            .flatten();
        let built = sinephile_taste::home::rails_at(
            &db,
            engine.semantic_mut(),
            p.id,
            p.is_kids,
            love.as_deref(),
            &MODELS,
            ask,
        )
        .await;
        if let Err(error) = built {
            tracing::warn!(%error, profile = p.id, "home not built ahead");
        }
    }
}

/// Rebuild a profile's taste model in the background after a signal is written (Phase 15
/// E5): the command that wrote it returns at once, and Home's next look finds the model
/// current. About 130 ms for a 650-film profile (`eval update`); searches wait on the
/// engine lock for that long at most, the UI not at all.
pub(crate) fn refresh_model(state: &AppState, profile: i64) {
    let (Some(db), Some(engine)) = (state.db(), state.engine()) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let today = sinephile_taste::model::day_of(&sinephile_downloads::now_iso()).unwrap_or(0.0);
        let started = std::time::Instant::now();
        let mut engine = engine.lock().await;
        if let Some(s) = engine.semantic_mut() {
            match MODELS.get(&db, s, profile, today).await {
                Ok(_) => tracing::debug!(
                    profile,
                    ms = started.elapsed().as_millis() as u64,
                    "taste model updated"
                ),
                Err(error) => tracing::warn!(%error, profile, "taste model not updated"),
            }
        }
    });
}
