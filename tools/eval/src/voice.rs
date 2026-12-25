//! `eval voice` (Phase 21, docs/specs/voice-search.md section 4): the search set's queries spoken by Windows' own
//! desktop voice into WAVs and heard back by its offline recogniser, then cleaned as the voice key cleans them.
//! Two measures: how close the words are (word accuracy), and what matters to the person, whether the heard title
//! finds its film (the exact-title set searched as heard: first, and in the first five). Synthetic speech: it measures
//! the pipeline (recogniser, dictation, cleaning, search) on clear speech, not a person's voice.
//! `--whisper DIR`: the same WAVs heard by Whisper on the PC instead (D100, Tier 2's voice key), from the model's
//! files in DIR.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use sinephile_persistence::Db;
use sinephile_voice::{clean, sapi};

use crate::error::EvalError;

/// A query, and for the exact-title set the IMDb id it must find.
fn queries() -> Result<Vec<(String, Option<String>)>, EvalError> {
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    for (file, column, expect) in [
        ("fixtures/search/exact-titles.tsv", 0, Some(1)),
        ("fixtures/search/semantic-queries.tsv", 1, None),
    ] {
        let text = std::fs::read_to_string(file)
            .map_err(|e| EvalError::Missing(format!("{file}: {e}")))?;
        for line in text.lines().filter(|l| !l.starts_with('#')).skip(1) {
            let cols: Vec<&str> = line.split('\t').collect();
            let Some(q) = cols.get(column).map(|q| q.trim()).filter(|q| !q.is_empty()) else {
                continue;
            };
            if out.iter().any(|(o, _)| o == q) {
                continue;
            }
            out.push((
                q.to_string(),
                expect
                    .and_then(|i| cols.get(i))
                    .map(|s| s.trim().to_string()),
            ));
        }
    }
    Ok(out)
}

async fn imdb_of(db: &Db, id: i64) -> Result<Option<String>, EvalError> {
    Ok(sqlx::query_scalar(
        "SELECT external_id FROM external_ids WHERE media_item_id = ? AND source = 'imdb'",
    )
    .bind(id)
    .fetch_optional(db.pool())
    .await?)
}

/// No bar is set for synthetic speech (the spec records the numbers), so it reports met.
pub async fn run(
    data_dir: &Path,
    phrases: usize,
    whisper: Option<&Path>,
) -> Result<bool, EvalError> {
    let mut whisper = match whisper {
        Some(dir) => Some(
            sinephile_whisper::Whisper::load(dir).map_err(|e| EvalError::Missing(e.to_string()))?,
        ),
        None => None,
    };
    let Some(name) = (if whisper.is_some() {
        Some("Whisper base.en, on the PC".to_string())
    } else {
        sapi::recognizer()
    }) else {
        println!(
            "voice: no Windows speech recogniser on this machine; the voice key is hidden here too"
        );
        return Ok(true);
    };
    let qs = queries()?;
    let db = Db::open_in(data_dir).await?;
    let (mut engine, hybrid) = crate::search::engine(data_dir)?;
    // The phrase list the app gives the recogniser: the most-voted titles, made sayable.
    let titles_in = sinephile_persistence::repositories::media::MediaRepository::new(&db)
        .most_voted_titles(phrases as i64)
        .await?;
    let mut said_titles: Vec<String> = Vec::new();
    for t in titles_in.iter().filter_map(|t| clean::speakable(t)) {
        if !said_titles.contains(&t) {
            said_titles.push(t);
        }
    }
    println!(
        "  phrases offered beside dictation: {} (the {phrases} most-voted titles, sayable)",
        said_titles.len()
    );
    println!(
        "voice — {} search-set queries, spoken by Windows' desktop voice, heard by {name}; search {}",
        qs.len(),
        if hybrid { "hybrid" } else { "keyword-only" }
    );
    let dir = tempfile::tempdir().map_err(|e| EvalError::Missing(e.to_string()))?;
    let (mut errors, mut exact, mut slowest) = (0.0f64, 0usize, Duration::ZERO);
    let (mut titles, mut first, mut five) = (0usize, 0usize, 0usize);
    let mut misses = Vec::new();
    for (i, (q, expect)) in qs.iter().enumerate() {
        let wav = dir.path().join(format!("{i}.wav"));
        sapi::speak_to_file(q, &wav).map_err(|e| EvalError::Missing(e.to_string()))?;
        let t0 = Instant::now();
        let heard = match whisper.as_mut() {
            Some(w) => {
                let bytes = std::fs::read(&wav).map_err(|e| EvalError::Missing(e.to_string()))?;
                let samples = sinephile_whisper::wav::samples(&bytes)
                    .map_err(|e| EvalError::Missing(e.to_string()))?;
                w.transcribe(&samples, 32)
                    .map_err(|e| EvalError::Missing(e.to_string()))?
            }
            None => sapi::listen(
                sapi::Source::File(&wav),
                Duration::from_secs(30),
                &AtomicBool::new(false),
                &said_titles,
                |_| {},
            )
            .map_err(|e| EvalError::Missing(e.to_string()))?
            .unwrap_or_default(),
        };
        slowest = slowest.max(t0.elapsed());
        let query = clean::query_from(&heard);
        let wer = clean::word_error_rate(q, &query).min(1.0);
        errors += wer;
        if wer == 0.0 {
            exact += 1;
        }
        let mut found = String::new();
        if let Some(expect) = expect {
            titles += 1;
            let hits = if query.is_empty() {
                Vec::new()
            } else {
                engine.search(&db, &query, 5).await?
            };
            let mut ids = Vec::new();
            for h in &hits {
                ids.push(imdb_of(&db, h.media_item_id).await?);
            }
            if ids.first().cloned().flatten().as_deref() == Some(expect.as_str()) {
                first += 1;
            } else if ids.iter().flatten().any(|i| i == expect) {
                five += 1;
                found = " (found in the first five)".into();
            } else {
                found = " (not found)".into();
            }
        }
        if wer > 0.0 || !found.is_empty() {
            misses.push(format!(
                "    said {q:?}, heard {query:?} (WER {wer:.2}){found}"
            ));
        }
    }
    let n = qs.len().max(1) as f64;
    println!(
        "  word accuracy {:.1}% (1 - mean WER, each capped at 1)",
        (1.0 - errors / n) * 100.0
    );
    println!(
        "  exactly right after cleaning: {exact}/{} = {:.1}%",
        qs.len(),
        exact as f64 / n * 100.0
    );
    let t = titles.max(1) as f64;
    println!(
        "  titles found by what was heard: first {first}/{titles} = {:.1}%, in the first five {}/{titles} = {:.1}%",
        first as f64 / t * 100.0,
        first + five,
        (first + five) as f64 / t * 100.0
    );
    println!(
        "  slowest recognition of a file: {} ms",
        slowest.as_millis()
    );
    if !misses.is_empty() {
        println!("  not exactly right, or not found first:");
        for m in &misses {
            println!("{m}");
        }
    }
    Ok(true)
}
