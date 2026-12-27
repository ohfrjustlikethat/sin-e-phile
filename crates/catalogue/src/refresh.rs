//! Incremental catalogue refresh — ADR-0030 layer 1.
//!
//! IMDb republishes daily and we ingest once, so the catalogue is a snapshot that
//! ages. A film released after ingestion is not merely stale, it is **absent** — it
//! cannot be searched for at all.
//!
//! # ADR-0030's mechanism does not work, and the file says so
//!
//! The ADR specified `seek_past(the highest id we already hold)` and inserting the
//! tail, on the premise that "IMDb's files are sorted by id and new titles get higher
//! ids". **`title.basics` is sorted LEXICOGRAPHICALLY, not numerically**, and the two
//! stopped being the same thing the moment IMDb issued its eight-millionth id:
//!
//! ```text
//! sorted lexicographically: true
//! sorted numerically      : false
//! first numeric decrease at row 967,458:  tt10001008 -> tt1000101
//! last id in the file:                    tt9916880   (not the largest)
//! ```
//!
//! So a new `tt45000000` lands in the middle of the file, in the `tt4…` block — not at
//! the end. Seeking past our numeric maximum walks straight into the `tt5…`–`tt9…`
//! rows we already hold, and the first insert dies on a UNIQUE violation. It did.
//!
//! # What is done instead
//!
//! Scan the whole file and **skip by numeric id**. The saving ADR-0030 was actually
//! after is still there: the expensive half is inserting 2.7 million rows, not reading
//! them, and nothing already held is inserted or even parsed into a row. What is lost
//! is the seek, which was never the costly part.
//!
//! `seek_past` remains exactly where it was for crash resumption, where it is still
//! correct: a job cursor is the last id processed *in file order*.
//!
//! # What it deliberately does not do
//!
//! It does not catch a *revision* to an existing title: a corrected year, a runtime
//! that changed. `title.ratings` is only 8 MB so ratings are re-applied in full, and
//! everything else is accepted as stale until a full re-ingest. Saying so is the point
//! — an "incremental refresh" that quietly missed corrections while implying otherwise
//! would be worse than one with a documented limit.

use std::collections::HashMap;

use sinephile_persistence::Db;

use crate::job::{Batch, Job, JobError, SqliteTx};

/// Rows per transaction when re-applying ratings: about 0.15 s of them, which is how long a person's own write may
/// have to wait behind one. Of 20,000 it was 1.4 s.
const BATCH: usize = 2_000;

/// The highest IMDb title id the catalogue already holds, as a number.
///
/// A NUMBER, not a `tt` string, and that is the whole correction: the id is compared
/// arithmetically against every row, never used as a position to seek to.
///
/// **Episodes are excluded deliberately.** They carry IMDb ids from the same space and
/// are loaded only for series in scope, so the highest stored id is easily an episode
/// far above the highest *title* the scan considered. Including them would raise the
/// floor past titles a refresh exists to find.
///
/// `None` when the catalogue is empty, in which case a refresh is a first ingestion.
pub async fn watermark(db: &Db) -> Result<Option<u32>, JobError> {
    let highest: Option<i64> = sqlx::query_scalar(
        "SELECT MAX(CAST(SUBSTR(e.external_id, 3) AS INTEGER))
           FROM external_ids e
           JOIN media_items m ON m.id = e.media_item_id
          WHERE e.source = 'imdb' AND m.kind <> 'episode'",
    )
    .fetch_one(db.pool())
    .await?;
    Ok(highest.map(|n| n as u32))
}

/// How many titles the catalogue holds, for reporting what a refresh added.
pub async fn title_count(db: &Db) -> Result<i64, JobError> {
    Ok(
        sqlx::query_scalar("SELECT COUNT(*) FROM media_items WHERE kind NOT IN ('episode', 'manga_chapter', 'comic_issue')")
            .fetch_one(db.pool())
            .await?,
    )
}

/// Re-apply every rating and vote count.
///
/// Ratings move constantly and a stale rating is a wrong sort order, not merely an old
/// number. `title.ratings` is 8 MB, so the download is trivial and the only real cost
/// is the UPDATE — which is why this is a separate, resumable step rather than folded
/// into the title load.
pub async fn ratings(
    job: &mut Job<'_>,
    votes: std::sync::Arc<HashMap<u32, i64>>,
    averages: std::sync::Arc<HashMap<u32, i64>>,
) -> Result<i64, JobError> {
    // A stable order, so the cursor means the same thing across runs. A HashMap's
    // iteration order does not survive a restart, and a cursor into an unstable order
    // is a cursor that silently skips rows.
    let mut ordered: Vec<u32> = votes.keys().copied().collect();
    ordered.sort_unstable();
    let ordered = std::sync::Arc::new(ordered);
    let updated = std::sync::Arc::new(std::sync::Mutex::new(0i64));
    let sink = std::sync::Arc::clone(&updated);

    job.run_step("title.ratings.refresh", move |turn, cursor| {
        let ordered = std::sync::Arc::clone(&ordered);
        let votes = std::sync::Arc::clone(&votes);
        let averages = std::sync::Arc::clone(&averages);
        let sink = std::sync::Arc::clone(&sink);
        Box::pin(async move {
            let from: usize = cursor.as_deref().and_then(|c| c.parse().ok()).unwrap_or(0);
            if from >= ordered.len() {
                return Ok(Batch::finished(0));
            }
            let end = (from + BATCH).min(ordered.len());
            let chunk = &ordered[from..end];

            let n = apply(turn.tx().await?, chunk, &votes, &averages).await?;
            *sink.lock().expect("count lock") += n;

            Ok(if end >= ordered.len() {
                Batch::finished(chunk.len() as i64)
            } else {
                Batch::more(end.to_string(), chunk.len() as i64)
            })
        })
    })
    .await?;

    let n = *updated.lock().expect("count lock");
    Ok(n)
}

async fn apply(
    tx: &mut SqliteTx<'_>,
    chunk: &[u32],
    votes: &HashMap<u32, i64>,
    averages: &HashMap<u32, i64>,
) -> Result<i64, JobError> {
    let mut updated = 0i64;
    for group in chunk.chunks(200) {
        // Joined through external_ids rather than updating by id: a title we never
        // ingested (wrong type, adult, out of scope) simply matches nothing, which is
        // what should happen. IMDb rates far more titles than we keep.
        let values: Vec<String> = group
            .iter()
            .map(|id| {
                format!(
                    "('tt{id:07}', {}, {})",
                    averages.get(id).copied().unwrap_or(0),
                    votes.get(id).copied().unwrap_or(0)
                )
            })
            .collect();

        // A count that changed keeps the one before it and when (migration 0032): what a
        // title gained since IMDb's last update is what "Rising now" ranks by (ADR-0054
        // step 6). The right-hand sides all read the row as it was. A title rated for the
        // first time has nothing before it, so it does not "gain" its whole count.
        //
        // CORRELATED, NOT `UPDATE ... FROM`. The FROM form read naturally and took 17 s a
        // chunk on the real catalogue (8 ms this way): the planner put `external_ids`
        // outside, by `source` alone, and scanned 3.3 million IMDb ids for each chunk;
        // forcing the order with CROSS JOIN took 187 s. Here the `WHERE id IN` touches
        // only the chunk's rows, and each subquery is one primary-key probe and a scan of
        // 200 constants. Guarded by `a_ratings_chunk_touches_only_its_own_rows`.
        let new_votes = "(SELECT votes FROM incoming
                            JOIN external_ids e ON e.external_id = incoming.tconst
                           WHERE e.source = 'imdb' AND e.media_item_id = media_items.id)";
        let moved = format!("rating_votes IS NOT NULL AND rating_votes IS NOT {new_votes}");
        let sql = format!(
            "WITH incoming(tconst, rating, votes) AS (VALUES {})
             UPDATE media_items
                SET rating = (SELECT rating FROM incoming
                               JOIN external_ids e ON e.external_id = incoming.tconst
                              WHERE e.source = 'imdb' AND e.media_item_id = media_items.id),
                    previous_votes = CASE WHEN {moved} THEN rating_votes
                                          ELSE previous_votes END,
                    votes_changed_at = CASE WHEN {moved} THEN datetime('now')
                                            ELSE votes_changed_at END,
                    rating_votes = {new_votes},
                    updated_at = datetime('now')
              WHERE id IN (SELECT e.media_item_id FROM external_ids e
                            JOIN incoming ON incoming.tconst = e.external_id
                           WHERE e.source = 'imdb')",
            values.join(", ")
        );

        updated += sqlx::query(sinephile_persistence::fixed(&sql))
            .execute(&mut **tx)
            .await
            .map_err(|e| JobError::step("title.ratings.refresh", e.to_string()))?
            .rows_affected() as i64;
    }
    Ok(updated)
}

/// What one refresh did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refreshed {
    pub titles_added: i64,
    pub ratings_reapplied: i64,
}

/// Run ADR-0030 layer 1 end to end: fetch, insert what is new, re-apply every rating.
///
/// # Why this is here and not in the CLI
///
/// It was in `tools/ingest/src/main.rs`, which meant the only way to refresh a catalogue
/// was to type a command — so an installed application never did (D37). The application
/// calls this on launch now, through
/// [`crate::freshness::refresh_if_stale`], and the CLI calls the same function.
///
/// Both files are re-fetched: gzip cannot be seeked and IMDb publishes no changelog, so
/// the download is the unavoidable cost of layer 1. What it avoids is the expensive
/// half — re-inserting 2.7 million rows — because anything already held is skipped
/// before it is parsed.
pub async fn run(db: &Db, datasets: &std::path::Path) -> Result<Refreshed, JobError> {
    download(datasets).await?;
    load(db, datasets).await
}

/// Fetch the two datasets. **The expensive, non-resumable half.**
///
/// Split from [`load`] so a caller can act between them — specifically, so the launch
/// path can record the publisher's validator once the 216 MB is safely on disk. See
/// `freshness::refresh_if_stale` for why that boundary and not another.
pub async fn download(datasets: &std::path::Path) -> Result<(), JobError> {
    let downloader = crate::download::Downloader::new();
    for dataset in [
        &crate::imdb::TITLE_RATINGS,
        &crate::imdb::TITLE_BASICS,
        // 52 MB: the episodes, which the title refresh never covered (Phase 16).
        &crate::imdb::TITLE_EPISODE,
    ] {
        let path = datasets.join(dataset.filename);
        // Deleted first, because the downloader skips a file it already has — which is
        // right for resumption and exactly wrong for a refresh.
        let _ = std::fs::remove_file(&path);
        downloader.fetch(&dataset.url(), &path, |_| {}).await?;
        crate::download::verify_gzip(&path)?;
    }
    Ok(())
}

/// Where the watermark a refresh started from is kept while it runs.
const STARTED_FROM: &str = "catalogue.refresh_watermark";

/// Insert what is new and re-apply every rating. **The resumable half**, through `Job`.
///
/// A resumed refresh reads past the watermark it STARTED from, kept in a setting. Taken
/// afresh, it would include the new ids the interrupted run already stored, and since the
/// file is ordered as text, the new titles still to come below that higher mark would be
/// skipped for good (Phase 16).
pub async fn load(db: &Db, datasets: &std::path::Path) -> Result<Refreshed, JobError> {
    use std::sync::Arc;

    let before = title_count(db).await?;
    let settings = sinephile_persistence::repositories::ProfileRepository::new(db);

    let ratings_path = datasets.join(crate::imdb::TITLE_RATINGS.filename);
    let votes = Arc::new(crate::load::load_votes(&ratings_path)?);
    let averages = Arc::new(crate::load::load_average_ratings(&ratings_path)?);

    let mut job = Job::begin(db, "refresh").await?;
    let kept = settings
        .setting(STARTED_FROM)
        .await?
        .and_then(|w| w.parse::<u32>().ok());
    let watermark = match (job.is_resuming().await?, kept) {
        (true, Some(w)) => Some(w),
        _ => {
            let w = watermark(db).await?;
            if let Some(w) = w {
                settings.set_setting(STARTED_FROM, &w.to_string()).await?;
            }
            w
        }
    };
    crate::load::load_titles(
        &mut job,
        datasets.join(crate::imdb::TITLE_BASICS.filename),
        Arc::clone(&votes),
        Arc::clone(&averages),
        crate::imdb::CatalogueScope::DEFAULT,
        watermark,
    )
    .await?;
    let ratings_reapplied = ratings(&mut job, votes, averages).await?;
    job.finish().await?;

    Ok(Refreshed {
        titles_added: title_count(db).await? - before,
        ratings_reapplied,
    })
}

/// Series a profile has: matched in the library, on a watchlist, or with a watched
/// episode. Their new episodes are loaded whatever their votes.
pub async fn followed_series(db: &Db) -> Result<std::collections::HashSet<i64>, JobError> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT m.id FROM media_items m
          WHERE m.kind IN ('series', 'anime_series') AND (
                m.id IN (SELECT media_item_id FROM local_file_matches)
             OR m.id IN (SELECT media_item_id FROM watchlist_items)
             OR m.id IN (SELECT series_id FROM followed_shows)
             OR m.id IN (SELECT e.series_id FROM episodes e
                           JOIN local_file_matches l ON l.media_item_id = e.media_item_id)
             OR m.id IN (SELECT e.series_id FROM episodes e
                           JOIN watch_events w ON w.media_item_id = e.media_item_id))",
    )
    .fetch_all(db.pool())
    .await?;
    Ok(ids.into_iter().collect())
}

/// The vote threshold the catalogue's episodes were first loaded at: a series earns its
/// episodes by being one people sit down and watch through (see `EpisodeScope`).
pub const EPISODE_VOTES: i64 = 5_000;

/// ADR-0030 layer 1 for episodes, which the title refresh never covered: add every
/// episode in `title.episode` not yet held, of a series in scope (anime, a series over
/// `EPISODE_VOTES`, or one the user follows). Reads the file `download` fetched (fetching
/// it only if it is gone) and `title.basics` (episode titles and years come from it).
/// Resumable through its own `Job`.
pub async fn episodes(db: &Db, datasets: &std::path::Path) -> Result<i64, JobError> {
    use crate::episodes_load as ep;
    use std::sync::Arc;

    let path = datasets.join(crate::imdb::TITLE_EPISODE.filename);
    let mut job = Job::begin(db, "refresh-episodes").await?;
    if !path.is_file() {
        crate::download::Downloader::new()
            .fetch(&crate::imdb::TITLE_EPISODE.url(), &path, |_| {})
            .await?;
        crate::download::verify_gzip(&path)?;
    }
    let (before, _) = ep::count_episodes(db).await?;
    let scope = ep::EpisodeScope {
        all_anime: true,
        min_votes: EPISODE_VOTES,
    };
    let series = ep::series(db).await?;
    let followed = followed_series(db).await?;
    let skip = ep::already_loaded(db).await?;
    let wanted = ep::collect(&path, &series, scope, &followed, &skip)?;
    if !wanted.is_empty() {
        let by_id: std::collections::HashMap<u32, ep::Wanted> =
            wanted.iter().map(|w| (w.tconst, *w)).collect();
        ep::load_series_rows(&mut job, Arc::new(wanted)).await?;
        ep::load_episodes(
            &mut job,
            datasets.join(crate::imdb::TITLE_BASICS.filename),
            Arc::new(by_id),
        )
        .await?;
        ep::load_seasons(&mut job).await?;
    }
    job.finish().await?;
    let (after, _) = ep::count_episodes(db).await?;
    Ok(after - before)
}

/// Whether a refresh was interrupted and should be finished before anything else.
pub async fn unfinished(db: &Db) -> Result<bool, JobError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ingest_jobs
          WHERE name IN ('refresh', 'refresh-episodes') AND status IN ('running', 'failed')",
    )
    .fetch_one(db.pool())
    .await?;
    Ok(n > 0)
}
