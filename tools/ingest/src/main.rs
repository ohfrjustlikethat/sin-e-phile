//! `ingest` — the offline dataset pipeline (`SPEC.md` Phase 4).
//!
//! Phase 4 subtask 4.1 builds the resumable runner; the datasets themselves arrive
//! in 4.2 onward. Until then this binary can show job state and reset a job, which
//! is what makes the resume behaviour inspectable by hand rather than only by test.

use std::path::{Path, PathBuf};

use sinephile_catalogue::{Job, JobError};
use sinephile_persistence::{paths, DataLocation, Db};

const USAGE: &str = "\
ingest — offline dataset ingestion (SPEC.md Phase 4)

  ingest measure [--quick] report the catalogue's shape so the scope is chosen
                           from evidence (SPEC.md R4). Writes nothing. --quick
                           skips title.principals and title.akas, which are the
                           large ones and the whole point.
  ingest imdb              download and load the IMDb catalogue. Resumable —
                           re-run it after an interruption and it carries on.
  ingest credits           load cast and crew for core-tier titles. Needs
                           `ingest imdb` to have run first.
  ingest akas              load alternative titles (romaji/native/english) for
                           core-tier titles. Needs `ingest imdb` first.
  ingest normalise         backfill titles.normalised, which anime matching and
                           Phase 5's exact-title search both need
  ingest anime [--pages N] match the AniList catalogue onto ours and promote what
                           matches to anime_film/anime_series. Needs `ingest
                           normalise` first. --pages bounds the run; pages come
                           most-popular-first, so a bounded run is the useful
                           part of the catalogue rather than an arbitrary slice.
  ingest episodes          load episodes: media_items, episodes, seasons and
                           episode_numbering. --measure reports what the dataset
                           holds and writes nothing. --min-votes N also loads
                           non-anime series with at least N votes; anime is
                           always loaded in full (SPEC.md 6.2).
  ingest movielens [--set S] download MovieLens and join it onto the catalogue by
                           IMDb id. S is ml-25m (default) or ml-latest-small.
                           Ratings are NOT stored — they are an input to the
                           on-device matrix (ADR-0019), and Phase 4's job is to
                           measure what that will cost.
  ingest neighbours [--ml25m] what the app does at every launch (ADR-0054): fetch
                           MovieLens' rolling release when it changed, join it, and
                           store each title's best 50 neighbours. --ml25m builds from
                           the fixed ml-25m.zip in datasets/ (the evaluation's set).
  ingest neighbours --live AniList's and TMDB's recommendations for what each profile
                           loved, each title once a week (what the app does hourly).
  ingest regions [--limit N] countries and movements from Wikidata (ADR-0055): what
                           profiles met, then every title with 1,000 votes, never asked
                           (what the app does hourly, 12,000 titles at a time).
  ingest meaning           what the app does after every launch's check (ADR-0054):
                           up to 2,000 titles the catalogue gained since the published
                           meaning file get a synopsis and a vector in the companion
                           graph beside it.
  ingest works [--limit N] [--weeks N] what there is to read (ADR-0067): the week's list of manga,
                           comics and books from Wikidata, their stories from
                           Wikipedia, and a vector for each.
  ingest repair-variants   recompute titles.variant for rows the region-over-
                           language bug labelled english. Narrow and re-runnable.
  ingest keep              what the app does hourly: finish an interrupted refresh,
                           or refresh titles and episodes if IMDb republished
  ingest refresh           ADR-0030 layer 1: re-download title.basics and
                           title.ratings, insert only titles newer than the
                           highest id already held, and re-apply every rating.
                           Weekly is ample.
  ingest embed             produce the embedding artefact (ADR-0014) over the
                           core tier. Needs models/bge-small-en-v1.5-int8.onnx and
                           its tokenizer; both are checksum-pinned. Resumable.
  ingest search-index      build the FTS5 index (Phase 5). --trigram also builds
                           the typo-tolerance index, --trigram-core restricts it
                           to the core tier. Each index is measured separately.
  ingest wikipedia         load Wikipedia lead extracts as the embedding text source
                           (ADR-0033). --map does the Wikidata id mapping, --extracts
                           fetches the text, neither flag does both. --limit N bounds
                           the fetch; the queue is ordered by votes, so a bounded run
                           covers what people actually search for.
  ingest vector-index      build the HNSW index over the embedding artefact
                           (Phase 5 subtask 5.3). Derived on the machine rather
                           than downloaded, so it needs `ingest embed` to have
                           produced the artefact first. Re-runnable: it replaces
                           the index it finds.
  ingest artefact-keys     name the published artefact's vectors by IMDb id (ADR-0051)
  ingest tidy [--dry-run]  delete dataset archives whose loader has completed. They
                           are 2.1 GB of a 6.4 GB data directory and every one has
                           already been read. Re-downloadable; ml-25m.zip is never
                           touched because GroupLens cannot currently serve it.
  ingest verify-embeddings verify the artefact: checksum, header, and whether it
                           matches the model and document builder this build has
  ingest verify-anime      check the catalogue against
                           fixtures/anime/e5-hand-checked.tsv — exit criterion
                           E5's evidence. Exits non-zero on any mismatch.
  ingest compact           VACUUM the database and report what it recovered. Also
                           runs on its own after every command that writes the
                           catalogue (imdb through search-index), so the database
                           never keeps their slack (D29, D47). --no-compact skips it.
  ingest status            show every job and its steps
  ingest reset <name>      discard a job's progress so the next run starts clean

Options:
  --data-dir <path>        override the data directory (or set SINEPHILE_DATA_DIR)

Datasets arrive in Phase 4 subtasks 4.2 onward. Today this inspects job state.
";

#[tokio::main]
async fn main() -> Result<(), JobError> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_target(false)
        .init();

    let mut args = std::env::args().skip(1).collect::<Vec<_>>();

    let mut data_dir: Option<PathBuf> = None;
    if let Some(i) = args.iter().position(|a| a == "--data-dir") {
        data_dir = args.get(i + 1).map(PathBuf::from);
        args.drain(i..=(i + 1).min(args.len() - 1));
    }

    let command = args.first().map(String::as_str).unwrap_or("");
    if command.is_empty() || command == "--help" || command == "-h" {
        print!("{USAGE}");
        return Ok(());
    }

    // Development by default: a `cargo run` that wrote into target/ would lose the
    // database to the next `cargo clean` (see crates/persistence/src/paths.rs).
    let dir = match data_dir {
        Some(dir) => dir,
        None => paths::data_dir(DataLocation::Development)
            .map_err(|e| JobError::step("startup", e.to_string()))?,
    };
    let db = Db::open_in(&dir).await?;
    let compact_after =
        COMPACT_AFTER.contains(&command) && !args.iter().any(|a| a == "--no-compact");

    let outcome = match command {
        "measure" => {
            // Deliberately does not touch the database it was handed — a
            // measurement that mutates state cannot be re-run to check itself.
            let deep = !args.iter().any(|a| a == "--quick");
            let measurement =
                sinephile_catalogue::measure::run(&dir.join("datasets"), deep).await?;
            sinephile_catalogue::measure::report(&measurement);
            Ok(())
        }
        "imdb" => imdb(&db, &dir.join("datasets")).await,
        "credits" => credits(&db, &dir.join("datasets")).await,
        "akas" => akas(&db, &dir.join("datasets")).await,
        "normalise" => normalise(&db).await,
        "anime" => {
            let pages = args
                .iter()
                .position(|a| a == "--pages")
                .and_then(|i| args.get(i + 1))
                .and_then(|n| n.parse::<i64>().ok());
            anime(&db, pages).await
        }
        "episodes" => {
            let min_votes = args
                .iter()
                .position(|a| a == "--min-votes")
                .and_then(|i| args.get(i + 1))
                .and_then(|n| n.parse::<i64>().ok());
            episodes(
                &db,
                &dir.join("datasets"),
                args.iter().any(|a| a == "--measure"),
                min_votes,
            )
            .await
        }
        "movielens" => {
            let set = args
                .iter()
                .position(|a| a == "--set")
                .and_then(|i| args.get(i + 1))
                .and_then(|s| sinephile_catalogue::movielens::Release::parse(s))
                .unwrap_or(sinephile_catalogue::movielens::Release::Ml25m);
            movielens(&db, &dir.join("datasets"), set).await
        }
        "neighbours" if args.iter().any(|a| a == "--live") => {
            let transport: std::sync::Arc<dyn sinephile_metadata_api::Transport> =
                std::sync::Arc::new(sinephile_metadata_api::HttpTransport::new());
            let r = sinephile_catalogue::live::at_launch(&db, transport).await?;
            println!(
                "live neighbours: AniList asked about {} titles, {} rows; TMDB asked about {}, {} rows",
                r.anilist_asked, r.anilist_rows, r.tmdb_asked, r.tmdb_rows
            );
            Ok(())
        }
        "neighbours" => {
            neighbours(
                &db,
                &dir.join("datasets"),
                args.iter().any(|a| a == "--ml25m"),
            )
            .await
        }
        "regions" => {
            // Countries and movements from Wikidata (Phase 18, ADR-0055): the hourly check's
            // step, run to the end (`--limit N` for fewer).
            let limit = args
                .iter()
                .position(|a| a == "--limit")
                .and_then(|i| args.get(i + 1))
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(usize::MAX);
            let transport = sinephile_metadata_api::HttpTransport::new();
            let wiki = sinephile_metadata_api::wikipedia::Wikipedia::new(&transport).await;
            let started = std::time::Instant::now();
            let r = sinephile_catalogue::regions::ask(&db, &wiki, limit).await?;
            println!(
                "regions: asked about {} titles in {:.0} s: {} with a country, {} with a movement{}",
                r.asked,
                started.elapsed().as_secs_f64(),
                r.countries,
                r.movements,
                if r.finished { "" } else { " (Wikidata stopped answering)" }
            );
            Ok(())
        }
        "works" => {
            // What there is to read (Phase 26, ADR-0067): the launch's job, run to the end (`--limit N` for fewer). A
            // quarter of the list is asked about again each week: `--weeks N` is the run of N weeks from now.
            let number = |name: &str| {
                let at = args.iter().position(|a| a == name)?;
                args.get(at + 1)?.parse::<usize>().ok()
            };
            let limit = number("--limit").unwrap_or(usize::MAX);
            let later = number("--weeks").unwrap_or(0) as u64 * 7;
            let transport = std::sync::Arc::new(sinephile_metadata_api::HttpTransport::new());
            let today = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs()) / 86_400 + later;
            let started = std::time::Instant::now();
            let r = sinephile_catalogue::works::at_launch(
                &db,
                &dir,
                transport,
                today as i64,
                limit.min(1_000_000),
            )
            .await?;
            println!("works: {r:?} in {:.0} s", started.elapsed().as_secs_f64());
            Ok(())
        }
        "meaning" => meaning(&db, &dir).await,
        "repair-variants" => repair_variants(&db).await,
        "refresh" => refresh(&db, &dir.join("datasets")).await,
        "keep" => keep(&db, &dir.join("datasets")).await,
        "embed" => embed_artefact(&db, &dir).await,
        "search-index" => {
            let trigram = args.iter().any(|a| a == "--trigram");
            let trigram_core = args.iter().any(|a| a == "--trigram-core");
            search_index(&db, trigram || trigram_core, trigram_core).await
        }
        "wikipedia" => {
            let limit = args
                .iter()
                .position(|a| a == "--limit")
                .and_then(|i| args.get(i + 1))
                .and_then(|n| n.parse::<i64>().ok())
                .unwrap_or(i64::MAX);
            let map = args.iter().any(|a| a == "--map");
            let extracts = args.iter().any(|a| a == "--extracts");
            // Neither flag means both phases, which is what someone typing the bare
            // command almost certainly wants.
            let both = !map && !extracts;
            wikipedia(&db, map || both, extracts || both, limit).await
        }
        "tidy" => {
            tidy(
                &db,
                &dir.join("datasets"),
                args.iter().any(|a| a == "--dry-run"),
            )
            .await
        }
        "vector-index" => vector_index(&db, &dir).await,
        "artefact-keys" => artefact_keys(&db, &dir).await,
        "compact" => compact(&db).await,
        "verify-embeddings" => verify_embeddings(&dir),
        "verify-anime" => verify_anime(&db).await,
        "status" => status(&db).await,
        "reset" => match args.get(1) {
            Some(name) => {
                let removed = Job::reset(&db, name).await?;
                println!("ingest: cleared {removed} job(s) named {name:?}");
                Ok(())
            }
            None => {
                eprintln!("ingest: reset needs a job name");
                std::process::exit(2);
            }
        },
        other => {
            eprintln!("ingest: unknown command {other:?}\n");
            print!("{USAGE}");
            std::process::exit(2);
        }
    };
    outcome?;
    if compact_after {
        compact(&db).await?;
    }
    Ok(())
}

/// The commands that write enough to leave slack worth a VACUUM (D29, D47).
///
/// Not `embed` or `vector-index`, which write files beside the database rather than
/// into it, and not the read-only ones.
const COMPACT_AFTER: &[&str] = &[
    "imdb",
    "credits",
    "akas",
    "normalise",
    "anime",
    "episodes",
    "movielens",
    "repair-variants",
    "refresh",
    "keep",
    "wikipedia",
    "search-index",
];

/// VACUUM, and say what it bought. About 30 s on the real catalogue.
async fn compact(db: &Db) -> Result<(), JobError> {
    let started = std::time::Instant::now();
    let compacted = db.compact().await?;
    println!(
        "  compacted {} -> {} bytes ({:.3} -> {:.3} GB), recovered {} MiB in {:.0}s",
        compacted.before,
        compacted.after,
        compacted.before as f64 / 1e9,
        compacted.after as f64 / 1e9,
        compacted.recovered() / 1_048_576,
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// Download and load the IMDb catalogue.
async fn imdb(db: &Db, datasets: &Path) -> Result<(), JobError> {
    use std::sync::Arc;
    use std::time::Instant;

    let started = Instant::now();
    let downloader = sinephile_catalogue::Downloader::new();

    for dataset in [
        &sinephile_catalogue::imdb::TITLE_RATINGS,
        &sinephile_catalogue::imdb::TITLE_BASICS,
    ] {
        let path = datasets.join(dataset.filename);
        let result = downloader.fetch(&dataset.url(), &path, |_| {}).await?;
        tracing::info!(
            "{}: {:.1} MB{}",
            dataset.name,
            result.bytes as f64 / 1_048_576.0,
            if result.fetched {
                ""
            } else {
                " (already had it)"
            }
        );
        sinephile_catalogue::download::verify_gzip(&path)?;
    }

    let ratings_path = datasets.join(sinephile_catalogue::imdb::TITLE_RATINGS.filename);
    tracing::info!("reading ratings");
    let votes = Arc::new(sinephile_catalogue::load::load_votes(&ratings_path)?);
    let averages = Arc::new(sinephile_catalogue::load::load_average_ratings(
        &ratings_path,
    )?);
    tracing::info!("  {} rated titles", votes.len());

    let mut job = Job::begin(db, "imdb").await?;
    if job.is_resuming().await? {
        tracing::info!("resuming a previous run");
    }

    tracing::info!("loading titles");
    sinephile_catalogue::load::load_titles(
        &mut job,
        datasets.join(sinephile_catalogue::imdb::TITLE_BASICS.filename),
        votes,
        averages,
        sinephile_catalogue::imdb::CatalogueScope::DEFAULT,
        // A first ingestion starts at the top of the file; `ingest refresh` is the
        // same call with a watermark.
        None,
    )
    .await?;
    job.finish().await?;

    let (total, core) = sinephile_catalogue::load::counts(db).await?;
    let bytes = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    println!();
    println!("  {total} titles indexed, {core} in the core tier");
    println!(
        "  database {:.0} MB · {:.0}s",
        bytes as f64 / 1_048_576.0,
        started.elapsed().as_secs_f64()
    );
    println!();
    Ok(())
}

/// Cast and crew for core-tier titles — the R4 measurement that decides whether the
/// >=10 vote threshold survives.
async fn credits(db: &Db, datasets: &Path) -> Result<(), JobError> {
    use std::sync::Arc;
    use std::time::Instant;

    let started = Instant::now();
    let before = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    let downloader = sinephile_catalogue::Downloader::new();

    for dataset in [
        &sinephile_catalogue::imdb::TITLE_PRINCIPALS,
        &sinephile_catalogue::imdb::NAME_BASICS,
    ] {
        let path = datasets.join(dataset.filename);
        let result = downloader.fetch(&dataset.url(), &path, |_| {}).await?;
        tracing::info!(
            "{}: {:.1} MB{}",
            dataset.name,
            result.bytes as f64 / 1_048_576.0,
            if result.fetched {
                ""
            } else {
                " (already had it)"
            }
        );
        sinephile_catalogue::download::verify_gzip(&path)?;
    }

    let principals = datasets.join(sinephile_catalogue::imdb::TITLE_PRINCIPALS.filename);
    let names = datasets.join(sinephile_catalogue::imdb::NAME_BASICS.filename);

    tracing::info!("reading core title ids");
    let core = Arc::new(sinephile_catalogue::credits::core_title_ids(db).await?);
    if core.is_empty() {
        eprintln!("ingest: no core titles — run `ingest imdb` first");
        std::process::exit(2);
    }
    tracing::info!("  {} core titles", core.len());

    tracing::info!("scanning title.principals for the people they reference");
    let needed = Arc::new(sinephile_catalogue::credits::scan_needed_people(
        &principals,
        &core,
    )?);
    let needed_count = needed.len();
    tracing::info!("  {needed_count} people needed");

    let mut job = Job::begin(db, "imdb-credits").await?;
    if job.is_resuming().await? {
        tracing::info!("resuming a previous run");
    }

    tracing::info!("loading people");
    sinephile_catalogue::credits::load_people(&mut job, names, needed).await?;
    // Read back which people actually landed. principals references nconsts that
    // name.basics does not have, and a credit cannot exist without its person.
    let loaded = Arc::new(sinephile_catalogue::credits::loaded_people(db).await?);
    let missing = needed_count.saturating_sub(loaded.len());
    if missing > 0 {
        tracing::warn!(
            "{missing} people referenced by title.principals are absent from              name.basics; their credits are dropped"
        );
    }

    tracing::info!("loading credits");
    sinephile_catalogue::credits::load_credits(&mut job, principals, core, loaded).await?;
    job.finish().await?;

    let (people, credits) = sinephile_catalogue::credits::counts(db).await?;
    let after = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    println!();
    println!("  {people} people, {credits} credits");
    println!(
        "  database {:.0} MB (+{:.0} MB) · {:.0}s",
        after as f64 / 1_048_576.0,
        (after.saturating_sub(before)) as f64 / 1_048_576.0,
        started.elapsed().as_secs_f64()
    );
    println!();
    Ok(())
}

/// Alternative titles for core-tier titles — the last unmeasured R4 component.
async fn akas(db: &Db, datasets: &Path) -> Result<(), JobError> {
    use std::sync::Arc;
    use std::time::Instant;

    let started = Instant::now();
    let before = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);

    let dataset = &sinephile_catalogue::imdb::TITLE_AKAS;
    let path = datasets.join(dataset.filename);
    let result = sinephile_catalogue::Downloader::new()
        .fetch(&dataset.url(), &path, |_| {})
        .await?;
    tracing::info!(
        "{}: {:.1} MB{}",
        dataset.name,
        result.bytes as f64 / 1_048_576.0,
        if result.fetched {
            ""
        } else {
            " (already had it)"
        }
    );
    sinephile_catalogue::download::verify_gzip(&path)?;

    let core = Arc::new(sinephile_catalogue::credits::core_title_ids(db).await?);
    if core.is_empty() {
        eprintln!("ingest: no core titles — run `ingest imdb` first");
        std::process::exit(2);
    }
    tracing::info!("{} core titles", core.len());

    let mut job = Job::begin(db, "imdb-akas").await?;
    if job.is_resuming().await? {
        tracing::info!("resuming a previous run");
    }
    sinephile_catalogue::akas::load_akas(&mut job, path, core).await?;
    job.finish().await?;

    let titles: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM titles")
        .fetch_one(db.pool())
        .await?;
    let after = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    println!();
    println!("  {titles} title rows");
    println!(
        "  database {:.0} MB (+{:.0} MB) · {:.0}s",
        after as f64 / 1_048_576.0,
        (after.saturating_sub(before)) as f64 / 1_048_576.0,
        started.elapsed().as_secs_f64()
    );
    println!();
    Ok(())
}

/// Match the AniList catalogue onto ours (subtask 4.4).
async fn anime(db: &Db, max_pages: Option<i64>) -> Result<(), JobError> {
    use std::sync::Arc;
    use std::time::Instant;

    let unnormalised = sinephile_catalogue::normalise::remaining(db).await?;
    if unnormalised > 0 {
        // Failing loudly beats matching against a catalogue that is only partly
        // searchable: a NULL normalised form is invisible to the matcher, so the run
        // would "succeed" with a silently depressed match rate.
        eprintln!(
            "ingest: {unnormalised} titles have no normalised form. Run `ingest normalise` first."
        );
        std::process::exit(2);
    }

    let unmatched = db
        .path()
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("anilist-unmatched.tsv");

    let started = Instant::now();
    let transport: Arc<dyn sinephile_metadata_api::Transport> =
        Arc::new(sinephile_metadata_api::HttpTransport::new());
    let client = Arc::new(sinephile_metadata_api::AniList::owned(transport).await);

    let mut job = Job::begin(db, "anilist").await?;
    if job.is_resuming().await? {
        tracing::info!("resuming a previous run");
    }
    let report =
        sinephile_catalogue::anime::ingest(&mut job, client, max_pages, Some(&unmatched)).await?;
    job.finish().await?;

    println!();
    println!("  {} AniList entries seen", report.seen);
    println!(
        "  {} matched ({:.1}%)",
        report.matched,
        report.match_rate() * 100.0
    );
    println!("      {} exact title and year", report.exact_title_and_year);
    println!(
        "      {} title only, year unknown",
        report.exact_title_year_unknown
    );
    println!("      {} season-aware", report.season_aware);
    println!(
        "  {} already claimed by an earlier entry",
        report.already_claimed
    );
    println!("  {} not in catalogue", report.not_in_catalogue);
    println!("  {} ambiguous (refused)", report.ambiguous);
    println!("  {} year conflict", report.year_conflict);
    println!("  {:.0}s", started.elapsed().as_secs_f64());

    // The unmatched list is the deliverable for exit criterion E5, which hand-checks
    // fifty. The file is the real artefact; this is a legible summary of it.
    //
    // SPREAD, not the first twenty-five. The sweep is year-ascending, so the first
    // unmatched entries are all obscure shorts from the 1950s — a sample of the sweep
    // order rather than of the catalogue, and useless for the cases E5 actually names.
    println!(
        "
  what did NOT match, spread across the whole sweep:"
    );
    for entry in report.unmatched_spread(25) {
        let name = if entry.romaji.is_empty() {
            &entry.english
        } else {
            &entry.romaji
        };
        println!("    {name:<48}  {}", entry.reason);
    }
    println!(
        "
  all {} written to {}",
        report.unmatched.len(),
        unmatched.display()
    );
    println!(
        "
  a sample of what DID match:"
    );
    for (title, form, id) in report.matched_samples.iter().take(25) {
        println!("    {title:<48}  on {form:?} -> item {id}");
    }
    println!();
    Ok(())
}

/// Episodes: measure first, because title.episode is ~8.5M rows and R4 has 670 MB.
async fn episodes(
    db: &Db,
    datasets: &Path,
    measure_only: bool,
    min_votes: Option<i64>,
) -> Result<(), JobError> {
    let downloader = sinephile_catalogue::Downloader::new();
    let dataset = &sinephile_catalogue::imdb::TITLE_EPISODE;
    let path = datasets.join(dataset.filename);
    let result = downloader.fetch(&dataset.url(), &path, |_| {}).await?;
    tracing::info!(
        "{}: {:.1} MB{}",
        dataset.name,
        result.bytes as f64 / 1_048_576.0,
        if result.fetched {
            ""
        } else {
            " (already had it)"
        }
    );
    sinephile_catalogue::download::verify_gzip(&path)?;

    if measure_only {
        let measurement = sinephile_catalogue::episodes::measure(db, datasets).await?;
        measurement.report();
        return Ok(());
    }

    use sinephile_catalogue::episodes_load as ep;
    use std::sync::Arc;
    use std::time::Instant;

    let started = Instant::now();
    let before = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    let (episodes_before, _) = ep::count_episodes(db).await?;

    let scope = ep::EpisodeScope {
        all_anime: true,
        min_votes: min_votes.unwrap_or(i64::MAX),
    };
    let series = ep::series(db).await?;
    let skip = ep::already_loaded(db).await?;
    tracing::info!(
        "{} series in the catalogue, {} episodes already loaded",
        series.len(),
        skip.len()
    );

    let wanted = ep::collect(&path, &series, scope, &Default::default(), &skip)?;
    tracing::info!("{} episodes in scope", wanted.len());
    if wanted.is_empty() {
        println!(
            "
  nothing new in scope
"
        );
        return Ok(());
    }

    let by_id: std::collections::HashMap<u32, ep::Wanted> =
        wanted.iter().map(|w| (w.tconst, *w)).collect();
    let wanted = Arc::new(wanted);

    let mut job = Job::begin(db, "episodes").await?;
    if job.is_resuming().await? {
        tracing::info!("resuming a previous run");
    }
    ep::load_series_rows(&mut job, Arc::clone(&wanted)).await?;
    ep::load_episodes(
        &mut job,
        datasets.join(sinephile_catalogue::imdb::TITLE_BASICS.filename),
        Arc::new(by_id),
    )
    .await?;
    ep::load_seasons(&mut job).await?;
    job.finish().await?;

    let (episodes, seasons) = ep::count_episodes(db).await?;
    let after = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    let added = after.saturating_sub(before);
    println!();
    println!("  {episodes} episodes, {seasons} seasons");
    println!(
        "  database {:.0} MB (+{:.0} MB) · {:.0}s",
        after as f64 / 1_048_576.0,
        added as f64 / 1_048_576.0,
        started.elapsed().as_secs_f64()
    );
    // Per NEW episode, not per total. Dividing the delta by the whole table made an
    // incremental run report 244 bytes against the 405 the same data cost when it was
    // first loaded — a number that gets better every time you widen the scope, which
    // is exactly the direction a cost estimate must never drift.
    let new_episodes = episodes - episodes_before;
    if new_episodes > 0 {
        println!(
            "  {new_episodes} new · {:.0} bytes per new episode, measured",
            added as f64 / new_episodes as f64
        );
    }
    println!();
    Ok(())
}

/// MovieLens: join by IMDb id, and measure what the on-device matrix will cost.
/// The item-item matrix (Phase 17). By default exactly what the app does at every launch
/// (ADR-0054): MovieLens' rolling release, fetched, joined and built only when it changed.
/// `--ml25m` builds from the fixed ml-25m archive in datasets/ instead (the release the
/// evaluation is measured on).
async fn meaning(db: &Db, dir: &Path) -> Result<(), JobError> {
    let transport: std::sync::Arc<dyn sinephile_metadata_api::Transport> =
        std::sync::Arc::new(sinephile_metadata_api::HttpTransport::new());
    let started = std::time::Instant::now();
    match sinephile_catalogue::meaning::at_launch(db, dir, transport).await? {
        Some(r) => println!(
            "meaning: {} waiting, {} asked; described by TMDB {}, AniList {}, Wikipedia {}; {} embedded; {:.1} s",
            r.waiting,
            r.asked,
            r.tmdb,
            r.anilist,
            r.wikipedia,
            r.embedded,
            started.elapsed().as_secs_f64()
        ),
        None => println!("meaning: no model, published file or graph here yet"),
    }
    Ok(())
}

async fn neighbours(db: &Db, datasets: &Path, ml25m: bool) -> Result<(), JobError> {
    use sinephile_catalogue::movielens::Release;
    use sinephile_catalogue::neighbours::{self, Outcome};
    let before = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    let built = if ml25m {
        neighbours::build(db, &datasets.join(Release::Ml25m.filename())).await?
    } else {
        let transport = sinephile_metadata_api::HttpTransport::new();
        let on_build = || println!("MovieLens has a release this copy has not built: fetching it");
        match neighbours::keep_current(db, datasets, &transport, &on_build).await {
            Outcome::Built(built) => built,
            other => {
                println!("neighbours: {other:?}");
                return Ok(());
            }
        }
    };
    let after = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    println!(
        "neighbours: {} ratings, {} likes by {} people over {} titles; {} rows; build {:.1} s, {:.1} MB fetched, {:.1} s in all; database {:+.1} MB",
        built.ratings,
        built.likes,
        built.people,
        built.titles,
        built.rows,
        built.seconds,
        built.fetched as f64 / 1_048_576.0,
        built.total_seconds,
        (after as f64 - before as f64) / 1_048_576.0
    );
    Ok(())
}

async fn movielens(
    db: &Db,
    datasets: &Path,
    release: sinephile_catalogue::movielens::Release,
) -> Result<(), JobError> {
    use sinephile_catalogue::movielens as ml;
    use std::time::Instant;

    let started = Instant::now();
    let before = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    let downloader = sinephile_catalogue::Downloader::new();

    let path = datasets.join(release.filename());

    // A manually-placed archive is verified and used as-is. files.grouplens.org has
    // served an expired certificate since 2026-08-28, so the supported path while that
    // lasts is: fetch ml-25m.zip by hand, and check it against the MD5 published on
    // grouplens.org, which HAS a valid certificate. See movielens::ML25M_MD5.
    if path.is_file() {
        tracing::info!("{} is already here — verifying it", path.display());
        if release == ml::Release::Ml25m {
            ml::verify_md5(&path, ml::ML25M_MD5)?;
            tracing::info!("md5 matches the pinned value (see movielens::ML25M_MD5 for what that does and does not prove)");
        }
    } else {
        let result = downloader.fetch(&release.url(), &path, |_| {}).await?;
        tracing::info!(
            "{}: {:.1} MB",
            release.name(),
            result.bytes as f64 / 1_048_576.0
        );
        if release == ml::Release::Ml25m {
            ml::verify_md5(&path, ml::ML25M_MD5)?;
        }
    }

    // The same join the app runs at launch (ADR-0054).
    let mut measurement = ml::join(db, &path).await?;
    tracing::info!("{} films in links.csv", measurement.links);

    // The number ADR-0019 requires Phase 4 to produce: streaming every rating is the
    // floor on what the on-device item-item matrix costs on first run.
    let (ratings, seconds) = ml::scan_ratings(&path)?;
    measurement.ratings = ratings;
    measurement.ratings_scan_seconds = seconds;
    measurement.report(release);

    let after = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    println!(
        "  {} catalogue items carry a MovieLens id",
        ml::mapped(db).await?
    );
    println!(
        "  database {:.0} MB (+{:.0} MB) · {:.0}s total",
        after as f64 / 1_048_576.0,
        after.saturating_sub(before) as f64 / 1_048_576.0,
        started.elapsed().as_secs_f64()
    );
    println!();
    Ok(())
}

/// What the app's hourly timer does (Phase 16): finish an interrupted refresh, or refresh
/// if IMDb has republished, titles then episodes. The same function the app calls.
async fn keep(db: &Db, datasets: &Path) -> Result<(), JobError> {
    let started = std::time::Instant::now();
    let transport = sinephile_metadata_api::HttpTransport::new();
    let outcome = sinephile_catalogue::freshness::refresh(db, &transport, datasets, false).await;
    println!();
    println!("  {outcome:?}");
    println!("  {:.0}s", started.elapsed().as_secs_f64());
    println!();
    Ok(())
}

/// ADR-0030 layer 1 — incremental bulk refresh.
async fn refresh(db: &Db, datasets: &Path) -> Result<(), JobError> {
    use std::sync::Arc;
    use std::time::Instant;

    let started = Instant::now();
    let before = sinephile_catalogue::refresh::title_count(db).await?;
    let watermark = sinephile_catalogue::refresh::watermark(db).await?;
    match &watermark {
        Some(w) => tracing::info!("{before} titles held; refreshing past {w}"),
        None => tracing::info!("empty catalogue — this is a first ingestion"),
    }

    // Both files are re-fetched: gzip cannot be seeked and IMDb publishes no
    // changelog, so the download is the unavoidable cost of layer 1.
    let downloader = sinephile_catalogue::Downloader::new();
    for dataset in [
        &sinephile_catalogue::imdb::TITLE_RATINGS,
        &sinephile_catalogue::imdb::TITLE_BASICS,
    ] {
        let path = datasets.join(dataset.filename);
        // Deleting first, because the downloader skips a file it already has — which
        // is right for resumption and exactly wrong for a refresh.
        let _ = std::fs::remove_file(&path);
        let result = downloader.fetch(&dataset.url(), &path, |_| {}).await?;
        tracing::info!(
            "{}: {:.1} MB",
            dataset.name,
            result.bytes as f64 / 1_048_576.0
        );
        sinephile_catalogue::download::verify_gzip(&path)?;
    }

    let ratings_path = datasets.join(sinephile_catalogue::imdb::TITLE_RATINGS.filename);
    let votes = Arc::new(sinephile_catalogue::load::load_votes(&ratings_path)?);
    let averages = Arc::new(sinephile_catalogue::load::load_average_ratings(
        &ratings_path,
    )?);

    let mut job = Job::begin(db, "refresh").await?;
    if job.is_resuming().await? {
        tracing::info!("resuming a previous refresh");
    }
    sinephile_catalogue::load::load_titles(
        &mut job,
        datasets.join(sinephile_catalogue::imdb::TITLE_BASICS.filename),
        Arc::clone(&votes),
        Arc::clone(&averages),
        sinephile_catalogue::imdb::CatalogueScope::DEFAULT,
        watermark,
    )
    .await?;
    let rerated = sinephile_catalogue::refresh::ratings(&mut job, votes, averages).await?;
    job.finish().await?;

    let after = sinephile_catalogue::refresh::title_count(db).await?;
    println!();
    println!("  {} titles added", after - before);
    println!("  {rerated} ratings re-applied");
    println!("  {:.0}s", started.elapsed().as_secs_f64());
    println!();
    println!("  Not covered, deliberately: a REVISION to an existing title other than");
    println!("  its rating — a corrected year, a changed runtime. Those stay stale");
    println!("  until a full re-ingest (219 s). See docs/specs/catalogue-freshness.md.");
    println!();
    Ok(())
}

/// Produce the embedding artefact (ADR-0014, subtask 4.10).
async fn embed_artefact(db: &Db, dir: &Path) -> Result<(), JobError> {
    use sinephile_catalogue::embed;
    use std::time::Instant;

    let models = Path::new("models");
    let model = models.join(sinephile_catalogue::assets::MODEL_FILE);
    let tokenizer = models.join(sinephile_catalogue::assets::TOKENIZER_FILE);
    for (path, expected) in [
        (&model, embed::MODEL_SHA256),
        (&tokenizer, embed::TOKENIZER_SHA256),
    ] {
        if !path.is_file() {
            eprintln!(
                "ingest: {} is missing.
  Download it from {}
  (see embed::MODEL_URL / TOKENIZER_URL)",
                path.display(),
                embed::MODEL_URL
            );
            std::process::exit(2);
        }
        // A model that changed underneath would invalidate every vector while the
        // artefact's own checksum stayed perfectly valid.
        embed::verify_sha256(path, expected)?;
    }

    let started = Instant::now();
    let count = embed::core_count(db).await?;
    // The catalogue snapshot this artefact describes. An input, never today's date —
    // ADR-0014 wants a rebuild to be byte-comparable.
    // The catalogue's own latest change, asked of SQLite rather than computed from a
    // file timestamp — the first version did day arithmetic on the database's mtime and
    // produced 2026-09-21 for a file written on the 5th. This is both correct and the
    // right semantic: the snapshot date is when the CATALOGUE last changed, not when the
    // artefact happened to be built. An override exists so a rebuild can reproduce an
    // older artefact exactly.
    let snapshot: String = match std::env::var("SINEPHILE_SNAPSHOT_DATE") {
        Ok(explicit) => explicit,
        Err(_) => {
            sqlx::query_scalar("SELECT COALESCE(MAX(date(updated_at)), 'unknown') FROM media_items")
                .fetch_one(db.pool())
                .await?
        }
    };

    tracing::info!("embedding {count} core-tier titles, snapshot {snapshot}");
    let mut embedder = embed::OnnxEmbedder::pinned(&model, &tokenizer)
        .map_err(|e| JobError::step("embed", e.to_string()))?;

    let artefact_path = sinephile_embedding::artefact_path(dir);
    let mut job = Job::begin(db, "embed").await?;
    if job.is_resuming().await? {
        tracing::info!("resuming a previous run");
    }
    let produced = embed::produce(
        &mut job,
        db,
        &mut embedder,
        &artefact_path,
        &snapshot,
        sinephile_embedding::TEXT_SOURCE,
    )
    .await?;
    job.finish().await?;

    println!();
    println!("  {} vectors", produced.count);
    println!(
        "  {:.0} MB · {:.0}s",
        produced.bytes as f64 / 1_048_576.0,
        started.elapsed().as_secs_f64()
    );
    println!("  sha256 {}", produced.checksum_hex());
    println!("  {}", artefact_path.display());
    println!();
    Ok(())
}

/// Build the FTS5 index, measuring each half separately.
async fn search_index(db: &Db, trigram: bool, trigram_core: bool) -> Result<(), JobError> {
    use sinephile_catalogue::search_index as si;
    use std::time::Instant;

    let started = Instant::now();
    let before = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);

    let mut job = Job::begin(db, "search-index").await?;
    if job.is_resuming().await? {
        tracing::info!("resuming a previous run");
    }
    let main = si::build_main(&mut job, db).await?;
    let after_main = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);

    println!();
    println!("  main index");
    println!("    {main} items");
    println!(
        "    +{:.0} MB on disk, {:.0} MB reported by dbstat",
        (after_main.saturating_sub(before)) as f64 / 1_048_576.0,
        si::index_bytes(db, "search_index").await? as f64 / 1_048_576.0
    );

    if trigram {
        // Built and measured SEPARATELY, because it is the half most likely to be cut.
        let n = si::build_trigram(&mut job, db, trigram_core).await?;
        let after_trigram = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
        println!();
        println!(
            "  trigram index{}",
            if trigram_core {
                " (core tier only)"
            } else {
                ""
            }
        );
        println!("    {n} titles");
        println!(
            "    +{:.0} MB on disk, {:.0} MB reported by dbstat",
            (after_trigram.saturating_sub(after_main)) as f64 / 1_048_576.0,
            si::index_bytes(db, "search_trigram").await? as f64 / 1_048_576.0
        );
    }
    job.finish().await?;

    let after = std::fs::metadata(db.path()).map(|m| m.len()).unwrap_or(0);
    println!();
    println!(
        "  database {:.0} MB (+{:.0} MB) · {:.0}s",
        after as f64 / 1_048_576.0,
        (after.saturating_sub(before)) as f64 / 1_048_576.0,
        started.elapsed().as_secs_f64()
    );
    println!();
    Ok(())
}

/// Verify the embedding artefact, as the application will at startup.
///
/// Delete dataset archives whose loader has finished with them.
///
/// # Why this exists
///
/// The seven archives are 2.1 GB of a 6.4 GB data directory and every one of them was
/// consumed during ingestion. They are kept only because nothing deleted them. Measured
/// 2026-09-07: `title.principals` 745 MB, `title.akas` 489 MB, `name.basics` 295 MB,
/// `ml-25m.zip` 250 MB, `title.basics` 216 MB, `title.episode` 52 MB, `title.ratings`
/// 8 MB.
///
/// # Why a command rather than a line at the end of each loader
///
/// A loader that deletes its own input makes re-running it a 745 MB download, and makes
/// a *resumed* run depend on the deletion having not happened yet. Doing it in one
/// place, explicitly, after checking the job actually completed, cannot surprise anyone.
///
/// The first-run flow will call this once the catalogue is built (subtask 4.9).
async fn tidy(db: &Db, datasets: &Path, dry_run: bool) -> Result<(), JobError> {
    // Which job must have COMPLETED before a file is spare. A file whose loader never
    // finished is still work in progress, and deleting it would turn a resumable run
    // into a fresh download.
    let owned: [(&str, &str); 6] = [
        ("title.basics.tsv.gz", "imdb"),
        ("title.ratings.tsv.gz", "imdb"),
        ("name.basics.tsv.gz", "imdb-credits"),
        ("title.principals.tsv.gz", "imdb-credits"),
        ("title.akas.tsv.gz", "imdb-akas"),
        ("title.episode.tsv.gz", "episodes"),
    ];

    let mut freed = 0u64;
    let mut kept = 0u64;
    println!();
    for (filename, job) in owned {
        let path = datasets.join(filename);
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let complete: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM ingest_jobs WHERE name = ? AND status = 'complete'",
        )
        .bind(job)
        .fetch_one(db.pool())
        .await?;

        let megabytes = meta.len() as f64 / 1_048_576.0;
        if complete == 0 {
            println!("  keep    {filename:<26} {megabytes:>6.0} MB  ({job} has not completed)");
            kept += meta.len();
            continue;
        }
        if dry_run {
            println!("  would   {filename:<26} {megabytes:>6.0} MB");
        } else {
            std::fs::remove_file(&path)
                .map_err(|e| JobError::step("tidy", format!("{}: {e}", path.display())))?;
            println!("  removed {filename:<26} {megabytes:>6.0} MB");
        }
        freed += meta.len();
    }

    // ml-25m.zip is deliberately never touched. GroupLens has served an expired
    // certificate since 2026-08-28, so this file was placed here BY HAND after the
    // author accepted a browser warning. Deleting a file the machine cannot re-fetch,
    // to save 250 MB, is not a trade worth making on someone's behalf.
    if let Ok(meta) = std::fs::metadata(datasets.join("ml-25m.zip")) {
        println!(
            "  keep    {:<26} {:>6.0} MB  (hand-placed; GroupLens is unreachable)",
            "ml-25m.zip",
            meta.len() as f64 / 1_048_576.0
        );
        kept += meta.len();
    }

    println!();
    println!(
        "  {} {:.0} MB · {:.0} MB kept",
        if dry_run { "would free" } else { "freed" },
        freed as f64 / 1_048_576.0,
        kept as f64 / 1_048_576.0
    );
    if !dry_run && freed > 0 {
        println!("  Everything removed is re-downloadable; re-running a loader fetches it again.");
    }
    Ok(())
}

/// Load Wikipedia lead extracts into the catalogue (ADR-0033).
///
/// Two phases. `--map` walks Wikidata for the IMDb-id → article mapping; `--extracts`
/// fetches the text. Run separately because the first is an hour and the second is
/// several, and because a bounded extract run is genuinely useful on its own — the
/// queue is ordered by votes, so the first 50,000 cover what anyone searches for.
async fn wikipedia(db: &Db, map: bool, extracts: bool, limit: i64) -> Result<(), JobError> {
    use sinephile_metadata_api::wikipedia::Wikipedia;
    use sinephile_persistence::repositories::WikipediaRepository;
    use std::time::Instant;

    let transport = sinephile_metadata_api::HttpTransport::new();
    let wiki = Wikipedia::new(&transport).await;
    let started = Instant::now();

    if map {
        println!("ingest: mapping IMDb ids to Wikipedia articles through Wikidata");
        let loaded = sinephile_catalogue::wikipedia::map(db, &wiki, |prefix, loaded| {
            println!(
                "  {prefix:<10} {} mappings seen, {} in this catalogue  ({:.0}s)",
                loaded.mapped,
                loaded.matched,
                started.elapsed().as_secs_f64()
            );
        })
        .await?;
        println!();
        println!("  {} queries", loaded.queried);
        println!("  {} mappings offered by Wikidata", loaded.mapped);
        println!("  {} matched onto this catalogue", loaded.matched);
    }

    if extracts {
        println!("ingest: fetching lead extracts, most-voted first");
        let loaded = sinephile_catalogue::wikipedia::extracts(db, &wiki, limit, |loaded| {
            let done = loaded.fetched + loaded.empty;
            if done % 200 == 0 {
                let rate = done as f64 / started.elapsed().as_secs_f64().max(0.001);
                // `--limit` defaults to i64::MAX, and printing that at someone is
                // noise rather than information.
                let of = if limit == i64::MAX {
                    String::new()
                } else {
                    format!("/{limit}")
                };
                println!(
                    "  {done}{of}  {} with text, {} without  {rate:.1}/s",
                    loaded.fetched, loaded.empty
                );
            }
        })
        .await?;
        println!();
        println!("  {} extracts stored", loaded.fetched);
        println!("  {} articles had no usable lead", loaded.empty);
    }

    let (mapped, fetched, with_text) = WikipediaRepository::new(db)
        .counts()
        .await
        .map_err(|e| JobError::step("wikipedia", e.to_string()))?;
    println!();
    println!(
        "  {mapped} articles mapped · {fetched} fetched · {with_text} items now carry a synopsis"
    );
    println!("  {:.0}s total", started.elapsed().as_secs_f64());
    Ok(())
}

/// Build the HNSW index over the artefact (subtask 5.3).
///
/// Not a `Job`: it is one indivisible pass that ends in a single `save`, so there is no
/// half-done state a checkpoint could resume from. Interrupt it and the previous index
/// is still there, untouched, because the new one is written to a temporary path and
/// moved into place only once it is complete.
/// Write the key file that names the published artefact's vectors by IMDb id (ADR-0051),
/// from the catalogue the artefact was built from: this one. Refuses unless this
/// catalogue's first core ids are exactly the artefact's, so the keys can only be true.
/// Written into `crates/catalogue/assets/`, where the app compiles it in.
async fn artefact_keys(db: &Db, dir: &Path) -> Result<(), JobError> {
    use sinephile_embedding::keys::Keys;
    use sinephile_persistence::repositories::CatalogueRepository;

    let artefact_path = sinephile_embedding::artefact_path(dir);
    let mut file = std::fs::File::open(&artefact_path)?;
    let artefact = sinephile_embedding::Artefact::read(&mut file)
        .map_err(|e| JobError::step("artefact-keys", e.to_string()))?;
    let count = artefact.header.count as usize;

    let repository = CatalogueRepository::new(db);
    let core = repository.core_ids().await?;
    if core.len() < count
        || sinephile_embedding::id_digest(&core[..count]) != artefact.header.id_digest
    {
        return Err(JobError::step(
            "artefact-keys",
            "this catalogue is not the one the artefact was built from: its first core ids \
             differ, so keys written from it would name the wrong films",
        ));
    }
    let with_text = repository.core_ids_for_vectors().await?;
    let wanted: Vec<i64> = with_text.iter().take(count).flatten().copied().collect();
    let imdb = repository.imdb_for_ids(&wanted).await?;
    let pairs: Vec<(u32, u32)> = with_text
        .iter()
        .take(count)
        .enumerate()
        .filter_map(|(position, id)| {
            id.and_then(|id| imdb.get(&id))
                .map(|n| (position as u32, *n))
        })
        .collect();
    let keys = Keys {
        artefact_digest: artefact.header.id_digest,
        count: artefact.header.count,
        pairs,
    };
    let out = Path::new("crates/catalogue/assets")
        .join(format!("embeddings-{}.keys", sinephile_embedding::MODEL));
    let mut bytes = Vec::new();
    keys.write(&mut bytes)?;
    std::fs::write(&out, &bytes)?;
    println!(
        "ingest: {} of {count} positions named by IMDb id ({} worth indexing, {} without one), {} bytes -> {}",
        keys.pairs.len(),
        wanted.len(),
        wanted.len() - keys.pairs.len(),
        bytes.len(),
        out.display()
    );
    Ok(())
}

async fn vector_index(db: &Db, dir: &Path) -> Result<(), JobError> {
    // Routed through `sinephile_catalogue::index::build` rather than calling
    // `VectorIndex::build` directly, because the application builds an index too (D44)
    // and two copies of "how an index is derived" would agree on the day they were
    // written and never again. This CLI is the progress reporting around it.
    let artefact_path = sinephile_embedding::artefact_path(dir);
    if !artefact_path.is_file() {
        return Err(JobError::step(
            "vector-index",
            format!(
                "{} is missing
Run `ingest embed` first, or download the published artefact.",
                artefact_path.display()
            ),
        ));
    }

    // The verification embeds a handful of documents, so the model is needed even though
    // the graph itself is pure arithmetic over vectors that already exist. That is the
    // point: the check exists for a DOWNLOADED artefact, where the catalogue underneath
    // may have moved, and the model is one of the three files downloaded alongside it.
    let models = Path::new("models");
    let mut embedder = sinephile_catalogue::embed::OnnxEmbedder::pinned(
        &models.join(sinephile_catalogue::assets::MODEL_FILE),
        &models.join(sinephile_catalogue::assets::TOKENIZER_FILE),
    )
    .map_err(|e| JobError::step("vector-index", e.to_string()))?;

    println!("ingest: reading {}", artefact_path.display());
    let started = std::time::Instant::now();
    let built = sinephile_catalogue::index::build(db, &mut embedder, dir, |done, total| {
        if done > 0 && done % 50_000 == 0 {
            let rate = done as f64 / started.elapsed().as_secs_f64();
            println!(
                "  {done}/{total}  {rate:.0}/s  eta {:.0}s",
                (total - done) as f64 / rate.max(1e-9)
            );
        }
    })
    .await?;

    println!();
    println!("  {}", built.path.display());
    println!(
        "  vectors          {} of {} considered",
        built.indexed, built.considered
    );
    if built.beyond_artefact > 0 {
        println!(
            "  beyond artefact  {} core titles the catalogue has gained since — keyword only",
            built.beyond_artefact
        );
    }
    println!(
        "  index size       {:.0} MB  ({:.1}x the artefact's {:.0} MB)",
        built.bytes as f64 / 1_048_576.0,
        built.bytes as f64 / artefact_bytes(&artefact_path).max(1.0),
        artefact_bytes(&artefact_path) / 1_048_576.0
    );
    println!(
        "  build            {:.0}s  ({:.0} vectors/s)",
        built.seconds,
        built.indexed as f64 / built.seconds.max(1e-9)
    );
    println!();
    println!("  Recall is NOT measured here — `cargo run -p eval --release -- vector --report`");
    println!("  compares this index against brute force over the same artefact.");
    Ok(())
}

fn artefact_bytes(path: &Path) -> f64 {
    std::fs::metadata(path)
        .map(|m| m.len() as f64)
        .unwrap_or(0.0)
}

/// Reproduces the check that matters: not merely "is the file intact" but "would
/// loading it produce meaningful results on this build". A mismatched artefact is
/// intact and useless.
fn verify_embeddings(dir: &Path) -> Result<(), JobError> {
    use sinephile_catalogue::embed;
    use sinephile_embedding::{document, Artefact};

    let path = sinephile_embedding::artefact_path(dir);
    let mut file = std::fs::File::open(&path)
        .map_err(|e| JobError::step("verify", format!("{}: {e}", path.display())))?;
    let artefact =
        Artefact::read(&mut file).map_err(|e| JobError::step("verify", e.to_string()))?;

    println!();
    println!("  {}", path.display());
    println!("  model            {}", artefact.header.model);
    println!("  dimension        {}", artefact.header.dimension);
    println!("  quantisation     {:?}", artefact.header.quantisation);
    println!(
        "  document builder v{}",
        artefact.header.document_builder_version
    );
    println!("  catalogue        {}", artefact.header.snapshot_date);
    println!("  text source      {}", artefact.header.text_source);
    println!("  vectors          {}", artefact.header.count);
    println!("  sha256           {}", artefact.checksum_hex());

    match artefact
        .header
        .compatible_with(embed::MODEL_IDENTITY, document::VERSION)
    {
        Ok(()) => println!("  compatible       yes"),
        Err(e) => {
            println!("  compatible       NO — {e}");
            std::process::exit(1);
        }
    }

    // A vector nobody would notice being wrong: the last one. An off-by-one in the
    // layout shows up here and nowhere else.
    let last = artefact.header.count.saturating_sub(1);
    match artefact.vector(last) {
        Some(v) if v.len() == artefact.header.dimension as usize => {
            let magnitude: f64 = v.iter().map(|c| (*c as f64).powi(2)).sum::<f64>().sqrt();
            println!(
                "  last vector      {} dimensions, magnitude {magnitude:.1}",
                v.len()
            );
            // A vector of zeros would mean the model returned nothing and it was
            // written anyway.
            if magnitude < 1.0 {
                println!("  WARNING: the last vector is all but empty");
                std::process::exit(1);
            }
        }
        _ => {
            println!("  last vector      MISSING — the layout is wrong");
            std::process::exit(1);
        }
    }
    println!();
    Ok(())
}

/// Check the catalogue against the E5 fixture.
async fn verify_anime(db: &Db) -> Result<(), JobError> {
    let path = Path::new("fixtures/anime/e5-hand-checked.tsv");
    let rows = sinephile_catalogue::verify::load(path)?;
    let outcomes = sinephile_catalogue::verify::run(db, &rows).await?;
    if !sinephile_catalogue::verify::report(&outcomes) {
        // Non-zero, so this is usable as evidence in CI rather than only by eye.
        std::process::exit(1);
    }
    Ok(())
}

/// Recompute variants the region-over-language bug got wrong.
async fn repair_variants(db: &Db) -> Result<(), JobError> {
    use std::time::Instant;

    let started = Instant::now();
    let before = sinephile_catalogue::repair::mislabelled_english(db).await?;
    tracing::info!("{before} rows claim to be english while carrying another language");

    let mut job = Job::begin(db, "repair-variants").await?;
    sinephile_catalogue::repair::english_variants(&mut job).await?;
    job.finish().await?;

    let after = sinephile_catalogue::repair::mislabelled_english(db).await?;
    println!();
    println!(
        "  {} rows repaired, {after} still mislabelled",
        before - after
    );
    println!("  {:.0}s", started.elapsed().as_secs_f64());
    println!();
    Ok(())
}

/// Backfill the normalised title form (migration 0009).
async fn normalise(db: &Db) -> Result<(), JobError> {
    use std::time::Instant;

    let started = Instant::now();
    let before = sinephile_catalogue::normalise::remaining(db).await?;
    tracing::info!("{before} titles need normalising");

    let mut job = Job::begin(db, "titles-normalise").await?;
    if job.is_resuming().await? {
        tracing::info!("resuming a previous run");
    }
    sinephile_catalogue::normalise::backfill(&mut job).await?;
    job.finish().await?;

    let after = sinephile_catalogue::normalise::remaining(db).await?;
    println!();
    println!(
        "  {} titles normalised, {after} still without a form",
        before - after
    );
    println!("  {:.0}s", started.elapsed().as_secs_f64());
    println!();
    Ok(())
}

async fn status(db: &Db) -> Result<(), JobError> {
    let jobs: Vec<(i64, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, name, status, started_at, error
         FROM ingest_jobs ORDER BY started_at DESC LIMIT 20",
    )
    .fetch_all(db.pool())
    .await?;

    if jobs.is_empty() {
        println!("ingest: no jobs have been run in {}", db.path().display());
        return Ok(());
    }

    for (id, name, status, started, error) in jobs {
        println!("\n  {name}  [{status}]  started {started}  (job {id})");
        if let Some(error) = error {
            println!("    error: {error}");
        }

        let steps: Vec<(String, String, i64, Option<i64>)> = sqlx::query_as(
            "SELECT name, status, items_done, items_total
             FROM ingest_steps WHERE job_id = ? ORDER BY ordinal",
        )
        .bind(id)
        .fetch_all(db.pool())
        .await?;

        for (step, step_status, done, total) in steps {
            // An unknown total is normal for a streamed file, so it is shown as
            // unknown rather than as a fabricated percentage.
            let progress = match total {
                Some(total) if total > 0 => format!("{done}/{total} ({}%)", done * 100 / total),
                _ => format!("{done} items"),
            };
            println!("    {step_status:<9} {step:<28} {progress}");
        }
    }
    println!();
    Ok(())
}
