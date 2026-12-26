//! B19's option (a), probed before a full run (Phase 22): would Wikidata's main subjects (P921) and genres (P136) in
//! each title's document lift the meaning half of search?
//!
//! For each meaning query, its 200 nearest titles in the vector index and its graded answers form a pool. Every title
//! in the pool is embedded twice by the real document builder, as its document is and with its themes added ("About
//! grief, mourning. A heist film, neo-noir."), ranked by closeness to the query, and scored by the fixture's grades
//! (nDCG@10). The whole pool is re-embedded both ways, so the two rankings are compared on equal terms; a title outside
//! the pool that its themes would have brought in is missed, so a gain here is a lower bound.
//!
//! `eval themes --pool <file>` writes the pool's IMDb ids, for their themes to be asked of Wikidata;
//! `eval themes --score <file>` (IMDb id, subjects, genres, tab-separated) scores.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use sinephile_persistence::Db;

use crate::error::EvalError;

const NEAREST: usize = 200;

/// A meaning query, its graded answers, and its pool's catalogue ids.
type Pool = (String, BTreeMap<String, f64>, Vec<i64>);

/// The pool of each meaning query.
async fn pools(
    data_dir: &Path,
    db: &Db,
) -> Result<(sinephile_search_engine::Engine, Vec<Pool>), EvalError> {
    let (mut engine, hybrid) = crate::search::engine(data_dir)?;
    if !hybrid {
        return Err(EvalError::Fixture(
            "models".into(),
            "the probe needs the model and the vector index".into(),
        ));
    }
    let cases = crate::relevance::meaning_cases(Path::new("fixtures/search/semantic-queries.tsv"))?;
    let mut out = Vec::new();
    for (query, graded) in cases {
        let semantic = engine.semantic_mut().expect("hybrid");
        let vector = semantic.embedder.embed_query(&query).map_err(emb)?;
        let quantised = sinephile_embedding::quantise::quantise(&vector);
        let mut ids: Vec<i64> = semantic
            .index
            .search(&quantised.values, NEAREST)?
            .into_iter()
            .map(|n| n.media_item_id)
            .collect();
        for imdb in graded.keys() {
            let found: Option<i64> = sqlx::query_scalar(
                "SELECT media_item_id FROM external_ids WHERE source = 'imdb' AND external_id = ?",
            )
            .bind(imdb)
            .fetch_optional(db.pool())
            .await?;
            if let Some(id) = found.filter(|id| !ids.contains(id)) {
                ids.push(id);
            }
        }
        out.push((query, graded, ids));
    }
    Ok((engine, out))
}

async fn imdb_of(db: &Db, id: i64) -> Result<Option<String>, EvalError> {
    Ok(sqlx::query_scalar(
        "SELECT external_id FROM external_ids WHERE media_item_id = ? AND source = 'imdb'",
    )
    .bind(id)
    .fetch_optional(db.pool())
    .await?)
}

/// Write every pool's IMDb ids, one a line.
pub async fn pool(data_dir: &Path, out: &Path) -> Result<bool, EvalError> {
    let db = Db::open_in(data_dir).await?;
    let (_, pools) = pools(data_dir, &db).await?;
    let mut ids = std::collections::BTreeSet::new();
    for (_, _, members) in &pools {
        for id in members {
            if let Some(imdb) = imdb_of(&db, *id).await? {
                ids.insert(imdb);
            }
        }
    }
    let text: String = ids.iter().map(|i| format!("{i}\n")).collect();
    std::fs::write(out, text)
        .map_err(|e| EvalError::Fixture(out.display().to_string(), e.to_string()))?;
    println!(
        "themes: {} titles in {} pools, written to {}",
        ids.len(),
        pools.len(),
        out.display()
    );
    Ok(true)
}

/// The words a title's themes add to its document.
pub fn themed(document: &str, subjects: &str, genres: &str) -> String {
    let mut out = document.trim_end().to_string();
    if !subjects.trim().is_empty() {
        out.push_str(&format!(" About {}.", subjects.trim()));
    }
    if !genres.trim().is_empty() {
        out.push_str(&format!(" {}.", genres.trim()));
    }
    out
}

fn emb(e: sinephile_embedder::EmbedError) -> EvalError {
    EvalError::Fixture("embedding".into(), e.to_string())
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Score each meaning query's pool with and without its themes.
pub async fn score(data_dir: &Path, themes_path: &Path) -> Result<bool, EvalError> {
    let text = std::fs::read_to_string(themes_path)
        .map_err(|e| EvalError::Fixture(themes_path.display().to_string(), e.to_string()))?;
    let themes: HashMap<String, (String, String)> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 3).then(|| (f[0].to_string(), (f[1].to_string(), f[2].to_string())))
        })
        .collect();
    let db = Db::open_in(data_dir).await?;
    let (mut engine, pools) = pools(data_dir, &db).await?;
    let semantic = engine.semantic_mut().expect("hybrid");
    let (mut plain_sum, mut themed_sum, mut with_themes, mut members) = (0.0, 0.0, 0usize, 0usize);
    println!("themes: B19 option (a), probed on each meaning query's {NEAREST} nearest and its graded answers");
    for (query, graded, ids) in &pools {
        let q = semantic.embedder.embed_query(query).map_err(emb)?;
        let (mut plain, mut themed_rank) = (Vec::new(), Vec::new());
        for id in ids {
            let Some(document) = sinephile_catalogue::embed::document_for(&db, *id)
                .await
                .map_err(|e| EvalError::Fixture("document".into(), e.to_string()))?
            else {
                continue;
            };
            let imdb = imdb_of(&db, *id).await?.unwrap_or_default();
            let (subjects, genres) = themes.get(&imdb).cloned().unwrap_or_default();
            members += 1;
            if !subjects.is_empty() || !genres.is_empty() {
                with_themes += 1;
            }
            let grade = graded.get(&imdb).copied().unwrap_or(0.0);
            plain.push((
                dot(
                    &q,
                    &semantic.embedder.embed_document(&document).map_err(emb)?,
                ),
                grade,
            ));
            let t = themed(&document, &subjects, &genres);
            themed_rank.push((
                dot(&q, &semantic.embedder.embed_document(&t).map_err(emb)?),
                grade,
            ));
        }
        let available: Vec<f64> = graded.values().copied().collect();
        let top = |mut v: Vec<(f32, f64)>| {
            v.sort_by(|a, b| b.0.total_cmp(&a.0));
            v.into_iter().take(10).map(|(_, g)| g).collect::<Vec<f64>>()
        };
        let (p, t) = (
            crate::relevance::ndcg(&top(plain), &available),
            crate::relevance::ndcg(&top(themed_rank), &available),
        );
        plain_sum += p;
        themed_sum += t;
        println!("  {query:?}: nDCG@10 {p:.4} as is, {t:.4} with themes");
    }
    let n = pools.len().max(1) as f64;
    println!(
        "  mean over {} queries: {:.4} as is, {:.4} with themes ({with_themes} of {members} pool titles had themes)",
        pools.len(),
        plain_sum / n,
        themed_sum / n
    );
    Ok(true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn themes_are_added_as_prose_after_the_document() {
        assert_eq!(
            super::themed("(1950) drama film.", "grief, mourning", "heist film"),
            "(1950) drama film. About grief, mourning. heist film."
        );
        assert_eq!(
            super::themed("(1950) drama film.", "", ""),
            "(1950) drama film."
        );
    }
}
