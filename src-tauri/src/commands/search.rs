//! The search IPC surface. **Thin, as `SPEC.md` §7 requires** — every decision here
//! belongs to `crates/search-engine`, and this file converts types and nothing else.

use serde::{Deserialize, Serialize};
use tauri::State;

use sinephile_persistence::repositories::{CatalogueRepository, MatchReason};

use crate::state::AppState;

/// One result, as the UI needs it.
///
/// A DTO rather than re-exporting the engine's `Hit`: the engine's type carries a BM25
/// score whose scale is meaningless outside the ranker, and a UI that received it would
/// eventually display it.
/// # Why the numbers are annotated
///
/// **Specta refuses to export `i64`, and it is right to.** A JavaScript number is a
/// double, so anything past 2^53 arrives silently wrong — the failure would be the wrong
/// film opening, with no error anywhere. The objection is answered rather than
/// suppressed: catalogue ids are SQLite rowids over 2.7 million titles, nine orders of
/// magnitude below that ceiling, and years are four digits.
///
/// If an id could ever exceed 2^53 these must become strings.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SearchHit {
    #[specta(type = i32)]
    pub id: i64,
    pub title: String,
    #[specta(type = Option<i32>)]
    pub year: Option<i64>,
    pub kind: String,
    /// Why this is on the page — the "why this matched" hint §15 asks for.
    pub why: Why,
    /// Director, or a series' creator; up to two names.
    pub made_by: Option<String>,
    #[specta(type = Option<i32>)]
    pub runtime_minutes: Option<i64>,
    /// The synopsis without its encyclopedia lead, cut to a couple of lines.
    pub excerpt: Option<String>,
}

/// The engine's [`MatchReason`], in the words a person would use.
///
/// Translated here rather than in the UI because the mapping is a product decision, not
/// a rendering one, and a second copy of it in TypeScript would drift.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The query is this title.
    ExactTitle,
    /// The words matched.
    Keyword,
    /// Matched after typo tolerance.
    Fuzzy,
    /// Close in meaning, possibly sharing no words at all.
    Semantic,
    /// Both halves found it — the strongest signal the engine has.
    Both,
    /// Retrieved because it satisfies a filter the query asked for.
    Filter,
    /// The query named a person, who acts in it (ADR-0057).
    Starring,
    /// The query named a person, who directed or created it.
    Directed,
    /// The query named a person, who wrote it.
    Written,
}

impl From<MatchReason> for Why {
    fn from(reason: MatchReason) -> Self {
        match reason {
            MatchReason::ExactTitle => Why::ExactTitle,
            MatchReason::Keyword => Why::Keyword,
            MatchReason::Fuzzy => Why::Fuzzy,
            MatchReason::Semantic => Why::Semantic,
            MatchReason::Both => Why::Both,
            MatchReason::Filter => Why::Filter,
            MatchReason::Starring => Why::Starring,
            MatchReason::Directed => Why::Directed,
            MatchReason::Written => Why::Written,
        }
    }
}

/// What a search returned, **and what the catalogue is**.
///
/// # Why readiness travels with the results
///
/// "No results" means something entirely different at 3% ingested than at 100%, and a
/// screen that cannot tell the difference will confidently inform someone their film
/// does not exist. Rather than trust every caller to remember to ask, the answer carries
/// its own context — the UI cannot render the lie because it never holds the data alone.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct SearchResponse {
    pub hits: Vec<SearchHit>,
    /// Titles searchable right now.
    #[specta(type = i32)]
    pub searchable_titles: i64,
    /// Is the catalogue still being built? If so, "nothing found" is not an answer.
    pub catalogue_partial: bool,
    /// Is the semantic half available? Without it, a query like "films about grief"
    /// matches words rather than meaning, and the UI should not imply otherwise.
    pub semantic: bool,
    /// Not ready yet — the database or the model is still loading. Distinct from
    /// "found nothing", and the two must never render the same.
    pub ready: bool,
    /// The person the query named, by their credited name, when it named one (ADR-0057):
    /// their work is first, each card saying "With …" or "Directed by …".
    pub person: Option<String>,
}

impl SearchResponse {
    fn not_ready() -> Self {
        Self {
            hits: Vec::new(),
            searchable_titles: 0,
            catalogue_partial: true,
            semantic: false,
            ready: false,
            person: None,
        }
    }
}

/// Search the catalogue.
///
/// `limit` is `i32` rather than `i64`: it is clamped to 1..=100, and a function
/// parameter cannot carry the specta annotation a struct field can.
#[tauri::command]
#[specta::specta]
pub async fn search(
    state: State<'_, AppState>,
    query: String,
    limit: Option<i32>,
) -> Result<SearchResponse, String> {
    let (Some(db), Some(engine)) = (state.db(), state.engine()) else {
        // Still starting. Not an error, and emphatically not "no results".
        return Ok(SearchResponse::not_ready());
    };

    let limit = i64::from(limit.unwrap_or(20).clamp(1, 100));
    let kids = crate::commands::profiles::kids(&state).await;
    let mut engine = engine.lock().await;
    // A kids profile sees only what suits children, so it asks for more and keeps those.
    let mut hits = engine
        .search(&db, &query, if kids { limit * 5 } else { limit })
        .await
        .map_err(|e| e.to_string())?;
    if kids {
        let ids: Vec<i64> = hits.iter().map(|h| h.media_item_id).collect();
        let ok = sinephile_persistence::repositories::MediaRepository::new(&db)
            .suitable_for_children(&ids)
            .await
            .map_err(|e| e.to_string())?;
        hits.retain(|h| ok.contains(&h.media_item_id));
        hits.truncate(limit as usize);
    }

    let readiness = CatalogueRepository::new(&db)
        .readiness()
        .await
        .map_err(|e| e.to_string())?;

    let ids: Vec<i64> = hits.iter().map(|hit| hit.media_item_id).collect();
    let mut cards = sinephile_search_engine::card::cards(&db, &ids)
        .await
        .map_err(|e| e.to_string())?;

    Ok(SearchResponse {
        hits: hits
            .into_iter()
            .map(|hit| {
                let card = cards.remove(&hit.media_item_id).unwrap_or_default();
                SearchHit {
                    id: hit.media_item_id,
                    title: hit.title,
                    year: hit.year,
                    kind: hit.kind,
                    why: hit.why.into(),
                    made_by: card.made_by,
                    runtime_minutes: card.runtime_minutes,
                    excerpt: card.excerpt,
                }
            })
            .collect(),
        searchable_titles: readiness.searchable_titles(),
        catalogue_partial: readiness.is_partial(),
        semantic: engine.is_hybrid(),
        ready: true,
        person: engine.person().map(str::to_string),
    })
}

/// Phase 22: the search page has opened; load the query model now (it is loaded on demand and let go when idle), so
/// the first search rarely waits for it. On a blocking thread: loading takes a few hundred milliseconds.
#[tauri::command]
#[specta::specta]
pub async fn search_warm(state: State<'_, AppState>) -> Result<(), String> {
    let Some(engine) = state.engine() else {
        return Ok(());
    };
    tokio::task::block_in_place(|| {
        let mut engine = engine.blocking_lock();
        if let Some(s) = engine.semantic_mut() {
            if let Err(error) = s.embedder.embed_query("") {
                tracing::warn!(%error, "the query model could not be loaded");
            }
        }
    });
    Ok(())
}

/// Phase 22: from launch, once a minute, an unused query model is let go (`QueryModel::idle`, ten minutes).
pub async fn model_upkeep(app: tauri::AppHandle) {
    use tauri::Manager as _;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        let Some(engine) = app.state::<AppState>().engine() else {
            continue;
        };
        let mut engine = engine.lock().await;
        if let Some(s) = engine.semantic_mut() {
            if s.embedder.idle(std::time::Instant::now()) {
                tracing::info!("query model let go, unused for ten minutes");
            }
        }
    }
}

/// Appendix F, I37 (D34, D82): once, 30 seconds after launch (Home and the launch's first work are done by then), the
/// indexes a first search and a first profile switch read are touched, and the vector index read through the
/// operating system's cache (not the app's memory), so neither waits on the disk.
pub async fn warm_after_launch(app: tauri::AppHandle) {
    use tauri::Manager as _;
    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
    let state = app.state::<AppState>();
    let started = std::time::Instant::now();
    if let Some(db) = state.db() {
        if let Err(error) = sinephile_persistence::repositories::SearchRepository::new(&db)
            .warm()
            .await
        {
            tracing::warn!(%error, "the search indexes were not warmed");
        }
    }
    let mut read = 0;
    if let Some(dir) = state.data_dir() {
        let index = sinephile_vector_index::index_path(&dir);
        read = tauri::async_runtime::spawn_blocking(move || {
            sinephile_vector_index::warm(&index).unwrap_or(0)
        })
        .await
        .unwrap_or(0);
    }
    // Appendix F, I36: the words a misspelling can become, read here rather than by the first misspelt search. Read
    // before the engine is locked, so a search typed meanwhile is not held up.
    let mut words = 0;
    if let (Some(db), Some(engine)) = (state.db(), state.engine()) {
        if !engine.lock().await.has_spelling() {
            match sinephile_search_engine::spelling(&db).await {
                Ok(vocabulary) => {
                    words = vocabulary.len();
                    engine
                        .lock()
                        .await
                        .set_spelling(std::sync::Arc::new(vocabulary));
                }
                Err(error) => tracing::warn!(%error, "the words for spelling were not read"),
            }
        }
    }
    tracing::info!(
        ms = started.elapsed().as_millis() as u64,
        vector_index_mb = read / 1_048_576,
        spelling_words = words,
        memory_mb = sinephile_desktop::win::private_mb() as u32,
        "search warmed"
    );
}
