//! The search relevance harness — exit criteria E1, E2 and E3.
//!
//! # Why the exact-title half is a separate number
//!
//! E2 asks for **100%** exact-title top-1 and E3 asks for nDCG@10 > 0.75. Averaging
//! them into one relevance score would let a good semantic result hide a wrong exact
//! one, and a wrong exact one is the failure a search engine is not allowed to have.
//! They are measured apart and reported apart.

use std::path::Path;
use std::time::Instant;

use sinephile_persistence::repositories::MatchReason;
use sinephile_persistence::Db;
use sinephile_search_engine::{Engine, Semantic};
use sinephile_vector_index::{index_path, VectorIndex};

use crate::error::EvalError;

/// Build the engine the application would build: hybrid when the model and the index
/// are both present, keyword-only otherwise.
///
/// Silence would be the bug here — a missing model would quietly turn every future E1
/// number into a keyword-only measurement wearing a hybrid label — so the caller prints
/// which one it got.
pub(crate) fn engine(data_dir: &Path) -> Result<(Engine, bool), EvalError> {
    engine_with(data_dir, VectorIndex::view)
}

/// The engine as the application opens it: the published graph and the companion of
/// titles given meaning since (ADR-0054). For what a person would see, not for recall,
/// whose exact answer is the published artefact alone.
pub(crate) fn engine_as_app(data_dir: &Path) -> Result<(Engine, bool), EvalError> {
    engine_with(data_dir, VectorIndex::open)
}

fn engine_with(
    data_dir: &Path,
    open: fn(&Path) -> Result<VectorIndex, sinephile_vector_index::VectorIndexError>,
) -> Result<(Engine, bool), EvalError> {
    let models = Path::new("models");
    let model = models.join(sinephile_catalogue::assets::MODEL_FILE);
    let tokenizer = models.join(sinephile_catalogue::assets::TOKENIZER_FILE);
    let index = index_path(data_dir);

    if !model.is_file() || !tokenizer.is_file() || !index.exists() {
        return Ok((Engine::keyword_only(), false));
    }

    let embedder = sinephile_embedder::Embedder::pinned(&model, &tokenizer)
        .map_err(|e| EvalError::Missing(e.to_string()))?;
    let index = open(&index)?;
    Ok((
        Engine::hybrid(Semantic::new(
            data_dir,
            index,
            sinephile_search_engine::model::QueryModel::loaded(embedder),
        )),
        true,
    ))
}

struct Case {
    query: String,
    expect_imdb: String,
    why: String,
}

fn load(path: &Path) -> Result<Vec<Case>, EvalError> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| EvalError::Fixture(path.display().to_string(), e.to_string()))?;
    let mut cases = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') || line.starts_with("query\t") {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 3 {
            return Err(EvalError::Fixture(
                path.display().to_string(),
                format!("expected 3 columns, got {}: {line}", fields.len()),
            ));
        }
        cases.push(Case {
            query: fields[0].to_string(),
            expect_imdb: fields[1].to_string(),
            why: fields[2].to_string(),
        });
    }
    Ok(cases)
}

/// What a single case did.
struct Outcome {
    case: Case,
    got_imdb: Option<String>,
    got_title: Option<String>,
    reason: Option<MatchReason>,
    millis: f64,
    passed: bool,
}

/// Run one query and print what comes back, with the reason for each hit.
///
/// Not a measurement — a way to LOOK at the results, which is the only way to judge
/// whether fusion is working at all. E2's fixture is exact titles by construction, so it
/// exercises the short-circuit and says nothing about whether the semantic half returns
/// anything defensible. E4 asks exactly that question about two named queries.
pub async fn one(
    data_dir: &Path,
    query: &str,
    negation: Option<Option<f64>>,
) -> Result<bool, EvalError> {
    let db = Db::open_in(data_dir).await?;
    let (mut engine, hybrid) = engine(data_dir)?;
    // `--negation W` (19.1; `--negation none` for no split) instead of the app's weight.
    if let Some(weight) = negation {
        engine.set_negation(weight);
    }

    let started = Instant::now();
    let hits = engine.search(&db, query, 10).await?;
    let millis = started.elapsed().as_secs_f64() * 1000.0;

    println!();
    println!(
        "  {query:?}   {millis:.1} ms   {}",
        if hybrid { "hybrid" } else { "keyword only" }
    );
    println!();
    for (rank, hit) in hits.iter().enumerate() {
        println!(
            "  {:>2}. {:<52} {:<6} {:?}",
            rank + 1,
            format!(
                "{} ({})",
                hit.title,
                hit.year
                    .map(|y| y.to_string())
                    .unwrap_or_else(|| "—".into())
            ),
            hit.kind,
            hit.why
        );
    }
    if hits.is_empty() {
        println!("  nothing");
    }
    println!();
    Ok(!hits.is_empty())
}

pub async fn run(data_dir: &Path, report: bool) -> Result<bool, EvalError> {
    run_with(data_dir, report, None).await
}

/// 18.4: search by meaning's popularity prior at each of `weights`, on the TUNING set
/// (`fixtures/search/meaning-tuning.tsv`), never on E3's: meaning nDCG@10 for each, the rule
/// in docs/eval-results.md choosing.
pub async fn tune_meaning(data_dir: &Path, weights: &[f64]) -> Result<bool, EvalError> {
    let db = Db::open_in(data_dir).await?;
    let (mut engine, hybrid) = engine(data_dir)?;
    if !hybrid {
        println!("search --tune-meaning: needs the meaning index and model");
        return Ok(false);
    }
    println!("search --tune-meaning: the popularity prior on the tuning set\n");
    for &weight in weights {
        engine.set_popularity_prior(weight);
        let outcomes = crate::relevance::run_on(
            Path::new("fixtures/search/meaning-tuning.tsv"),
            &mut engine,
            &db,
        )
        .await?;
        let meaning: Vec<&crate::relevance::Outcome> =
            outcomes.iter().filter(|o| o.kind == "meaning").collect();
        let mean = meaning.iter().map(|o| o.ndcg).sum::<f64>() / meaning.len().max(1) as f64;
        println!(
            "  prior {weight:.2}: meaning nDCG@10 {mean:.4} over {} queries",
            meaning.len()
        );
        for o in &meaning {
            println!("      {:.4}  {}", o.ndcg, o.query);
        }
    }
    Ok(true)
}

/// 19.1: the negation weight on the TUNING set, by the rule in docs/eval-results.md (19.1):
/// today's search (no split) first, then each of `weights`; the best mean meaning nDCG@10 over
/// every query wins, a tie to the smaller; 0.8 is tried once if the best is the grid's top.
/// Queries without a negation must score as they did with no split, and are checked here.
pub async fn tune_negation(data_dir: &Path, weights: &[f64]) -> Result<bool, EvalError> {
    let db = Db::open_in(data_dir).await?;
    let (mut engine, hybrid) = engine(data_dir)?;
    if !hybrid {
        println!("search --tune-negation: needs the meaning index and model");
        return Ok(false);
    }
    println!(
        "search --tune-negation: the negation weight on the tuning set
"
    );

    let baseline = meaning_rows(&mut engine, &db, None).await?;
    print_rows("no split", &baseline);

    let top = weights.iter().copied().fold(f64::MIN, f64::max);
    let mut grid: Vec<f64> = weights.to_vec();
    let mut best: Option<(f64, Vec<(String, f64)>)> = None;
    let mut untouched = true;
    let mut i = 0;
    while i < grid.len() {
        let weight = grid[i];
        let rows = meaning_rows(&mut engine, &db, Some(weight)).await?;
        print_rows(&format!("weight {weight:.2}"), &rows);
        for ((query, before), (_, now)) in baseline.iter().zip(&rows) {
            if !negated(query) && (before - now).abs() > 1e-9 {
                untouched = false;
                println!("      CHANGED without a negation: {query} {before:.4} -> {now:.4}");
            }
        }
        // Strictly better to replace: a tie stays with the smaller weight, tried first.
        let better = match &best {
            None => true,
            Some((_, kept)) => mean(&rows, |_| true) > mean(kept, |_| true) + 1e-12,
        };
        if better {
            best = Some((weight, rows));
        }
        let best_is_top = best.as_ref().is_some_and(|(w, _)| *w == top);
        if i + 1 == grid.len() && best_is_top && !grid.contains(&0.8) {
            grid.push(0.8);
        }
        i += 1;
    }

    let Some((weight, chosen)) = best else {
        return Ok(false);
    };
    let before = mean(&baseline, negated);
    let after = mean(&chosen, negated);
    println!();
    println!(
        "  chosen by the rule: weight {weight:.2}, meaning nDCG@10 {:.4} over every query ({:.4} with no split)",
        mean(&chosen, |_| true),
        mean(&baseline, |_| true)
    );
    println!(
        "  negated queries: {before:.4} with no split, {after:.4} chosen: {}",
        if after > before + 1e-12 {
            "the split ships"
        } else {
            "NOT better, so the split does not ship"
        }
    );
    println!(
        "  queries without a negation: {}",
        if untouched {
            "unchanged at every weight"
        } else {
            "CHANGED (see above)"
        }
    );
    Ok(untouched)
}

/// Each meaning query on the tuning set and its nDCG@10, with the negation weight at `weight`.
async fn meaning_rows(
    engine: &mut Engine,
    db: &Db,
    weight: Option<f64>,
) -> Result<Vec<(String, f64)>, EvalError> {
    engine.set_negation(weight);
    let outcomes =
        crate::relevance::run_on(Path::new("fixtures/search/meaning-tuning.tsv"), engine, db)
            .await?;
    Ok(outcomes
        .into_iter()
        .filter(|o| o.kind == "meaning")
        .map(|o| (o.query, o.ndcg))
        .collect())
}

/// Whether a query says what it is not, as the engine reads it.
fn negated(query: &str) -> bool {
    sinephile_search_engine::query::negation(query).is_some()
}

/// The mean nDCG@10 of the rows whose query `pick` keeps.
fn mean(rows: &[(String, f64)], pick: impl Fn(&str) -> bool) -> f64 {
    let kept: Vec<f64> = rows.iter().filter(|(q, _)| pick(q)).map(|r| r.1).collect();
    kept.iter().sum::<f64>() / kept.len().max(1) as f64
}

/// One line of the sweep, then each negated query's own score.
fn print_rows(label: &str, rows: &[(String, f64)]) {
    println!(
        "  {label:<10} all {:.4} over {}   negated {:.4} over {}   plain {:.4}",
        mean(rows, |_| true),
        rows.len(),
        mean(rows, negated),
        rows.iter().filter(|(q, _)| negated(q)).count(),
        mean(rows, |q| !negated(q)),
    );
    for (query, ndcg) in rows.iter().filter(|(q, _)| negated(q)) {
        println!("      {ndcg:.4}  {query}");
    }
}

/// [`run`] with the popularity prior at `prior` instead of the app's (`--prior`).
pub async fn run_with(
    data_dir: &Path,
    report: bool,
    prior: Option<f64>,
) -> Result<bool, EvalError> {
    let fixture = Path::new("fixtures/search/exact-titles.tsv");
    let cases = load(fixture)?;
    let db = Db::open_in(data_dir).await?;

    // THE WHOLE ENGINE, not the keyword half. E1's budget is keystroke to results and
    // says explicitly that the query embedding is inside it, so timing anything less
    // than this would be reporting a number the criterion does not ask for.
    //
    // Keyword-only when the model or the index is absent — which is not a fallback for
    // the harness's convenience, it is the Tier 0 path (SPEC.md 8, ADR-0014) and it
    // deserves to be measured too. The banner says which one ran.
    let (mut engine, hybrid) = engine(data_dir)?;
    if let Some(weight) = prior {
        engine.set_popularity_prior(weight);
        println!("  (popularity prior {weight:.2} for this run)");
    }

    let mut outcomes = Vec::with_capacity(cases.len());
    for case in cases {
        let started = Instant::now();
        let hits = engine.search(&db, &case.query, 5).await?;
        let millis = started.elapsed().as_secs_f64() * 1000.0;

        // Top-1 only. E2 is about what comes FIRST; a correct answer in position three
        // is a different and much weaker property.
        let (got_imdb, got_title, reason) = match hits.first() {
            Some(hit) => {
                let imdb: Option<String> = sqlx::query_scalar(
                    "SELECT external_id FROM external_ids
                      WHERE media_item_id = ? AND source = 'imdb'",
                )
                .bind(hit.media_item_id)
                .fetch_optional(db.pool())
                .await?;
                (imdb, Some(hit.title.clone()), Some(hit.why))
            }
            None => (None, None, None),
        };

        let passed = got_imdb.as_deref() == Some(case.expect_imdb.as_str());
        outcomes.push(Outcome {
            case,
            got_imdb,
            got_title,
            reason,
            millis,
            passed,
        });
    }

    // E3 shares this harness's engine deliberately: a relevance number taken against a
    // differently-configured engine than E1 and E2 would not be comparable to them.
    //
    // The model first, as the app loads it when the Search page opens (`search_warm`): exact titles skip it (I37), so
    // nothing above has loaded it, and the first query below would otherwise time the load, not a keystroke.
    let loading = Instant::now();
    engine
        .search(&db, "a film to load the model for", 1)
        .await?;
    let model_ms = loading.elapsed().as_millis();
    // And the words a misspelling can become, as the launch's warm-up reads them (a search never does): timed apart.
    let read = Instant::now();
    let vocabulary = sinephile_search_engine::spelling(&db).await?;
    let (words, read_ms) = (vocabulary.len(), read.elapsed().as_millis());
    engine.set_spelling(std::sync::Arc::new(vocabulary));
    let relevance = crate::relevance::run(data_dir, &mut engine, &db).await?;

    let total = outcomes.len();
    let passed = outcomes.iter().filter(|o| o.passed).count();
    let mut times: Vec<f64> = outcomes.iter().map(|o| o.millis).collect();
    times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p = |q: f64| times[((times.len().saturating_sub(1)) as f64 * q) as usize];

    println!();
    println!("  E2 — exact-title top-1");
    println!(
        "     {passed}/{total} = {:.1}%   (target 100%)",
        passed as f64 * 100.0 / total as f64
    );
    println!();
    println!(
        "  E1 — latency over the fixture ({})",
        if hybrid {
            "hybrid: query embedding + BM25 + vectors, fused"
        } else {
            "keyword only — no model or no index present"
        }
    );
    println!(
        "     p50 {:.1} ms   p95 {:.1} ms   max {:.1} ms   (target p95 < 80 ms)",
        p(0.50),
        p(0.95),
        times.last().copied().unwrap_or(0.0)
    );
    // Section 2.3's budget includes the query embedding, which an exact title no longer pays (I37): the meaning queries
    // always do, so they are timed too, and held to the same budget.
    let mut meaning_times: Vec<f64> = relevance.iter().map(|o| o.millis).collect();
    meaning_times.sort_by(f64::total_cmp);
    let mq = |q: f64| meaning_times[((meaning_times.len().saturating_sub(1)) as f64 * q) as usize];
    let meaning_p95 = if meaning_times.is_empty() {
        0.0
    } else {
        mq(0.95)
    };
    if !meaning_times.is_empty() {
        println!(
            "     meaning queries ({}, the embedding included): p50 {:.1} ms   p95 {meaning_p95:.1} ms   max {:.1} ms (a first query before them, {model_ms} ms)",
            meaning_times.len(),
            mq(0.50),
            meaning_times.last().copied().unwrap_or(0.0)
        );
    }

    let relevance_passed = crate::relevance::report(&relevance, report);

    if report {
        let failures: Vec<&Outcome> = outcomes.iter().filter(|o| !o.passed).collect();
        if !failures.is_empty() {
            println!();
            println!("  failures:");
            for o in failures {
                println!(
                    "    {:<38} expected {} but got {} {:?}",
                    o.case.query,
                    o.case.expect_imdb,
                    o.got_imdb.as_deref().unwrap_or("NOTHING"),
                    o.got_title.as_deref().unwrap_or("")
                );
                println!("      {} · {:?} · {:.1} ms", o.case.why, o.reason, o.millis);
            }
        }
        // The slowest cases, because a p95 hides which query is expensive and that is
        // the thing worth fixing.
        let mut slowest: Vec<&Outcome> = outcomes.iter().collect();
        slowest.sort_by(|a, b| {
            b.millis
                .partial_cmp(&a.millis)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        println!();
        println!("  slowest queries:");
        for o in slowest.iter().take(5) {
            println!(
                "    {:>8.1} ms  {:<34} {:?}",
                o.millis, o.case.query, o.reason
            );
        }
    }
    println!();

    // Appendix F, I36: typo tolerance, the film a misspelling means (fixtures/search/typos.tsv). Not an exit
    // criterion: measured beside E1 and E2 so a change to the tiers shows what it does to both.
    let typos = load(Path::new("fixtures/search/typos.tsv"))?;
    let (mut first, mut five, mut typo_ms) = (0usize, 0usize, Vec::new());
    let mut missed = Vec::new();
    let mut typo_timed: Vec<(f64, String)> = Vec::new();
    for case in &typos {
        let t = Instant::now();
        let hits = engine.search(&db, &case.query, 5).await?;
        typo_ms.push(t.elapsed().as_secs_f64() * 1000.0);
        typo_timed.push((t.elapsed().as_secs_f64() * 1000.0, case.query.clone()));
        let mut ids = Vec::new();
        for h in &hits {
            ids.push(
                sinephile_persistence::repositories::MediaRepository::new(&db)
                    .external_id(h.media_item_id, "imdb")
                    .await?,
            );
        }
        let place = ids
            .iter()
            .position(|i| i.as_deref() == Some(case.expect_imdb.as_str()));
        match place {
            Some(0) => first += 1,
            Some(_) => five += 1,
            None => {}
        }
        if place != Some(0) {
            let got = hits.first().map(|h| h.title.clone()).unwrap_or_default();
            let at = match place {
                Some(n) => format!(", the film at {}", n + 1),
                None => ", the film not in the first five".to_string(),
            };
            missed.push(format!(
                "    {:?} ({}): first {got:?}{at}",
                case.query, case.why
            ));
        }
    }
    typo_ms.sort_by(f64::total_cmp);
    let tq = |q: f64| {
        typo_ms[((typo_ms.len() as f64 * q) as usize).min(typo_ms.len().saturating_sub(1))]
    };
    println!(
        "  I36 — typos ({} misspellings, fixtures/search/typos.tsv; {words} words for correction read in {read_ms} ms)",
        typos.len()
    );
    println!(
        "     first {first}/{n}, in the first five {}/{n}; p50 {:.1} ms, p95 {:.1} ms, max {:.1} ms",
        first + five,
        tq(0.5),
        tq(0.95),
        typo_ms.last().copied().unwrap_or(0.0),
        n = typos.len()
    );
    if report {
        for m in &missed {
            println!("{m}");
        }
        let mut slow: Vec<(f64, &str)> =
            typo_timed.iter().map(|(ms, q)| (*ms, q.as_str())).collect();
        slow.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (ms, q) in slow.iter().take(4) {
            println!("    {ms:>8.1} ms  {q}");
        }
    }
    println!();

    let e2_met = passed == total;
    let e1_met = p(0.95) < 80.0 && meaning_p95 < 80.0;
    if !e2_met {
        println!(
            "  E2 NOT MET: {} of {total} queries return the wrong film first.",
            total - passed
        );
    }
    if !e1_met {
        println!(
            "  E1 NOT MET on this path: p95 {:.1} ms for exact titles and {meaning_p95:.1} ms for meaning queries, against 80 ms.",
            p(0.95)
        );
    }
    if !relevance_passed {
        println!("  E3 NOT MET: the meaning half is below the 0.75 target.");
    }
    Ok(e2_met && e1_met && relevance_passed)
}
