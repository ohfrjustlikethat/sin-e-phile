//! The Films and TV Shows index (Phase 19, ADR-0058). **Thin**: the index is `sinephile_search_engine::browse`'s, read
//! by `BrowseRepository`; this holds it as `sinephile_search_engine::holding` decides (Phase 22: built when first
//! asked for, rebuilt after a refresh only when next used, let go after ten minutes unused), and turns a page of ids
//! into cards.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{Listener, State};

use sinephile_persistence::repositories::{BrowseRepository, LibraryRepository};
use sinephile_search_engine::browse::{BrowseIndex, Query, Sort};
use sinephile_search_engine::holding::Holding;

use crate::commands::home::{home_cards, HomeCard};
use crate::state::AppState;

/// When the index is built, kept and let go.
static HOLDING: Mutex<Holding> = Mutex::new(Holding::new());
/// The steady clock the holding's seconds count on.
static CLOCK: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

fn now_secs() -> u64 {
    CLOCK.elapsed().as_secs()
}

/// How the index is ordered.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum BrowseSort {
    #[default]
    MostSeen,
    HighestRated,
    Newest,
    Title,
}

/// What the page asks the index.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Default)]
pub struct BrowseAsk {
    pub shows: bool,
    pub genre: Option<String>,
    /// A decade by its first year: 1990 for the 1990s.
    pub decade: Option<i32>,
    pub country: Option<String>,
    pub movement: Option<String>,
    /// A director's or creator's name, as the catalogue spells it.
    pub maker: Option<String>,
    /// Only what is on this PC.
    pub on_this_pc: bool,
    pub sort: BrowseSort,
    /// "A" to "Z" or "#": in A-to-Z order, the page where it starts.
    pub letter: Option<String>,
    pub page: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct BrowsePageView {
    pub cards: Vec<HomeCard>,
    pub total: u32,
    /// From 0.
    pub page: u32,
    pub pages: u32,
    /// The letters some title found begins with.
    pub letters: Vec<String>,
    /// After a jump to a letter, where on the page its first title is.
    pub focus: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct Facet {
    pub name: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct BrowseFacets {
    pub genres: Vec<Facet>,
    pub decades: Vec<Facet>,
    pub countries: Vec<Facet>,
    pub movements: Vec<Facet>,
}

/// Read and build the index of catalogue generation `generation`, then keep it.
async fn build(state: &AppState, generation: u64) {
    let mut ok = false;
    if let Some(db) = state.db() {
        let started = Instant::now();
        match BrowseRepository::new(&db).rows().await {
            Ok(rows) => {
                let index = tokio::task::spawn_blocking(move || BrowseIndex::build(rows)).await;
                if let Ok(index) = index {
                    tracing::info!(
                        titles = index.len(),
                        ms = started.elapsed().as_millis() as u64,
                        "browse index built"
                    );
                    state.set_browse(Arc::new(index));
                    ok = true;
                }
            }
            Err(error) => tracing::warn!(%error, "browse index not built"),
        }
    }
    HOLDING.lock().expect("holding").finished(generation, ok);
}

/// From launch: a catalogue refresh marks the index stale (the next use builds a fresh one), and once a minute an
/// index unused for ten minutes is let go. Nothing is built here: the first page asks.
pub async fn warm(app: tauri::AppHandle) {
    use tauri::Manager as _;
    app.listen_any("catalogue-refreshed", move |_| {
        HOLDING.lock().expect("holding").refreshed();
    });
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        if HOLDING.lock().expect("holding").idle(now_secs()) {
            app.state::<AppState>().clear_browse();
            tracing::info!("browse index let go, unused for ten minutes");
        }
    }
}

/// The index, or `None` while the first one is being built (the page says so and asks again). Asking starts a build
/// when none is kept or the kept one is stale; a stale one still answers meanwhile.
fn index(app: &tauri::AppHandle) -> Option<Arc<BrowseIndex>> {
    use tauri::Manager as _;
    let state = app.state::<AppState>();
    state.db()?;
    if let Some(generation) = HOLDING.lock().expect("holding").asked(now_secs()) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            build(&state, generation).await;
        });
    }
    state.browse()
}

/// One page of the Films (or TV Shows) index.
#[tauri::command]
#[specta::specta]
pub async fn browse(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    ask: BrowseAsk,
) -> Result<Option<BrowsePageView>, String> {
    let Some(index) = index(&app) else {
        return Ok(None);
    };
    let db = state.db().ok_or("the library is still opening")?;
    let within = if ask.on_this_pc {
        Some(
            LibraryRepository::new(&db)
                .library_titles(ask.shows)
                .await
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let query = Query {
        shows: ask.shows,
        genre: ask.genre,
        decade: ask.decade.map(i64::from),
        country: ask.country,
        movement: ask.movement,
        maker: ask.maker,
        within,
        kids: crate::commands::profiles::kids(&state).await,
        sort: match ask.sort {
            BrowseSort::MostSeen => Sort::MostSeen,
            BrowseSort::HighestRated => Sort::HighestRated,
            BrowseSort::Newest => Sort::Newest,
            BrowseSort::Title => Sort::Title,
        },
        letter: ask.letter.and_then(|l| l.chars().next()),
        page: ask.page as usize,
    };
    let page = index.query(&query);
    Ok(Some(BrowsePageView {
        cards: home_cards(&db, &page.ids).await?,
        total: page.total as u32,
        page: page.page as u32,
        pages: page.pages as u32,
        letters: page.letters.iter().map(char::to_string).collect(),
        focus: page.focus.map(|f| f as u32),
    }))
}

/// What the filter column offers for films (or TV shows), with counts; `None` while the index is being built.
#[tauri::command]
#[specta::specta]
pub async fn browse_facets(
    app: tauri::AppHandle,
    shows: bool,
) -> Result<Option<BrowseFacets>, String> {
    let Some(index) = index(&app) else {
        return Ok(None);
    };
    let f = index.facets(shows);
    let named = |list: &[(String, usize)], n: usize| -> Vec<Facet> {
        list.iter()
            .take(n)
            .map(|(name, count)| Facet {
                name: name.clone(),
                count: *count as u32,
            })
            .collect()
    };
    Ok(Some(BrowseFacets {
        genres: named(&f.genres, 40),
        decades: f
            .decades
            .iter()
            .map(|(d, count)| Facet {
                name: d.to_string(),
                count: *count as u32,
            })
            .collect(),
        countries: named(&f.countries, 40),
        movements: named(&f.movements, 30),
    }))
}

/// Directors and creators whose name begins with `prefix`, those with the most titles first.
#[tauri::command]
#[specta::specta]
pub async fn browse_makers(app: tauri::AppHandle, prefix: String) -> Result<Vec<String>, String> {
    Ok(index(&app).map_or_else(Vec::new, |index| index.makers_starting(&prefix, 8)))
}
