//! The Films and TV Shows index (Phase 19, ADR-0058). **Thin**: the index is `sinephile_search_engine::browse`'s, read
//! by `BrowseRepository`; this holds it, builds it in the background (at launch, and again when the catalogue
//! refreshes), and turns a page of ids into cards.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{Listener, State};

use sinephile_persistence::repositories::{BrowseRepository, LibraryRepository, BROWSE_VOTES};
use sinephile_search_engine::browse::{BrowseIndex, Query, Sort};

use crate::commands::home::{home_cards, HomeCard};
use crate::state::AppState;

/// Set while an index is being read and built, so two are never built at once.
static BUILDING: AtomicBool = AtomicBool::new(false);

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

/// Read and build the index, unless one is being built already; then keep it.
async fn build(state: &AppState) {
    if BUILDING.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(db) = state.db() {
        let started = std::time::Instant::now();
        match BrowseRepository::new(&db).rows(BROWSE_VOTES).await {
            Ok(rows) => {
                let index = tokio::task::spawn_blocking(move || BrowseIndex::build(rows)).await;
                if let Ok(index) = index {
                    tracing::info!(
                        titles = index.len(),
                        ms = started.elapsed().as_millis() as u64,
                        "browse index built"
                    );
                    state.set_browse(Arc::new(index));
                }
            }
            Err(error) => tracing::warn!(%error, "browse index not built"),
        }
    }
    BUILDING.store(false, Ordering::SeqCst);
}

/// Build the index once the database is open, and again whenever the catalogue refreshes.
pub async fn warm(app: tauri::AppHandle) {
    use tauri::Manager as _;
    let state = app.state::<AppState>();
    while state.db().is_none() {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    build(&state).await;
    let again = app.clone();
    app.listen_any("catalogue-refreshed", move |_| {
        let app = again.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            build(&state).await;
        });
    });
}

/// The index, or `None` while it is still being built (the page says so and asks again). Nothing built and nothing
/// building (the launch's build failed, or the page was opened first): a build starts behind this call.
fn index(app: &tauri::AppHandle) -> Option<Arc<BrowseIndex>> {
    use tauri::Manager as _;
    let state = app.state::<AppState>();
    let found = state.browse();
    if found.is_none() && !BUILDING.load(Ordering::SeqCst) && state.db().is_some() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            build(&state).await;
        });
    }
    found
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
