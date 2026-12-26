//! Cross-media recommendation (Phase 26): does nearness in meaning lead from what is read to what is watched, and back?
//!
//! The answers are known for the works the screen was made of. Told only what each is about, a manga's own anime should
//! be near it among a million titles, and the manga near the anime among every work there is. The pairs themselves are
//! never consulted: a recommendation that was made from the pair would prove nothing. Titles made of one another often
//! share a name; `--unnamed` leaves out the pairs whose names agree, so that a name in a document answers nothing.
//!
//! `eval reading --like "<title>"` prints what is recommended from one title, both ways, to be judged by eye.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::{
    MatchReason, MediaRepository, SearchRepository, WorkRepository,
};
use sinephile_persistence::Db;
use sinephile_search_engine::Semantic;
use sinephile_taste::reading::{near, seen_near, works_near, Library, Told, Weights, WEIGHTS};
use sinephile_works::index::plain;
use sinephile_works::WorkIndex;

use crate::error::EvalError;

const DEEP: usize = 100;
/// Works known by fewer pages than this are in no recommendation's way and are not asked about.
const ASKED: i64 = 8;

#[derive(Default, Clone, Copy)]
struct Score {
    asked: usize,
    first: usize,
    ten: usize,
    hundred: usize,
    reciprocal: f64,
}

impl Score {
    fn add(&mut self, rank: Option<usize>) {
        self.asked += 1;
        let Some(rank) = rank else { return };
        self.first += usize::from(rank == 0);
        self.ten += usize::from(rank < 10);
        self.hundred += usize::from(rank < DEEP);
        self.reciprocal += 1.0 / (rank + 1) as f64;
    }

    fn line(&self) -> String {
        let of = self.asked.max(1) as f64;
        format!(
            "{:>5} asked, first {:>5.1}%, in 10 {:>5.1}%, in 100 {:>5.1}%, MRR {:.3}",
            self.asked,
            self.first as f64 * 100.0 / of,
            self.ten as f64 * 100.0 / of,
            self.hundred as f64 * 100.0 / of,
            self.reciprocal / of
        )
    }
}

fn word(form: Form) -> &'static str {
    match form {
        Form::Manga => "manga",
        Form::Webtoon => "webtoon",
        Form::LightNovel => "light novel",
        Form::Comic => "comic",
        Form::Book => "book",
    }
}

pub async fn run(data_dir: &Path, sweep: bool, unnamed: bool) -> Result<bool, EvalError> {
    let db = Db::open_in(data_dir).await?;
    let (mut engine, hybrid) = crate::search::engine(data_dir)?;
    let works = WorkRepository::new(&db);
    let index = WorkIndex::new(works.names().await?);
    let Some(semantic) = engine
        .semantic_mut()
        .filter(|s| hybrid && !s.reading.is_empty())
    else {
        return Err(EvalError::Missing(
            "the model, the index and the vectors of what there is to read".into(),
        ));
    };
    println!(
        "reading: {} works, {} with a meaning",
        index.len(),
        semantic.reading.len()
    );

    // Each work with the titles made of it that can be found by meaning, and each title with its works.
    let mut made: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut from: HashMap<i64, Vec<i64>> = HashMap::new();
    let pairs = works.on_screen().await?;
    let ids: Vec<i64> = pairs.iter().map(|p| p.title).collect();
    let names: HashMap<i64, String> = SearchRepository::new(&db)
        .describe(&ids, MatchReason::Semantic)
        .await?
        .into_iter()
        .map(|h| (h.media_item_id, plain(&h.title)))
        .collect();
    for pair in &pairs {
        let Some(work) = index.get(pair.work) else {
            continue;
        };
        if semantic.reading.vector(pair.work).is_none()
            || semantic.index.vector(pair.title).is_none()
        {
            continue;
        }
        let same = names.get(&pair.title).is_some_and(|title| {
            std::iter::once(&work.title)
                .chain(&work.names)
                .any(|n| plain(n) == *title || title.contains(&plain(n)))
        });
        if unnamed && same {
            continue;
        }
        made.entry(pair.work).or_default().push(pair.title);
        from.entry(pair.title).or_default().push(pair.work);
    }
    println!(
        "  {} pairs both of whose sides have a meaning{}",
        made.values().map(Vec::len).sum::<usize>(),
        if unnamed { " and other names" } else { "" }
    );

    let genres = MediaRepository::new(&db)
        .genres_of(&from.keys().copied().collect::<Vec<_>>())
        .await?;
    let all: Vec<Weights> = if sweep {
        let knowns = [0.0, 0.05, 0.1, 0.15].map(|known| Weights {
            known,
            kinds: 0.0,
            ..WEIGHTS
        });
        let kinds = [0.02, 0.05, 0.08, 0.12, 0.2].map(|kinds| Weights { kinds, ..WEIGHTS });
        knowns.into_iter().chain(kinds).collect()
    } else {
        vec![WEIGHTS]
    };
    for weights in &all {
        let mut by_form: Vec<(Form, Score)> = Vec::new();
        for (work, titles) in &made {
            let Some(told) = index.get(*work).filter(|w| w.known >= ASKED) else {
                continue;
            };
            let vector = semantic.vector(*work).unwrap_or_default();
            let this = Told {
                vector: &vector,
                genres: &told.genres,
                company: &[],
            };
            let near = seen_near(&db, semantic, this, *weights, &HashSet::new(), 0, DEEP).await?;
            let rank = near.iter().position(|id| titles.contains(id));
            match by_form.iter_mut().find(|(f, _)| *f == told.form) {
                Some((_, score)) => score.add(rank),
                None => {
                    let mut score = Score::default();
                    score.add(rank);
                    by_form.push((told.form, score));
                }
            }
        }
        by_form.sort_by_key(|(f, _)| word(*f));
        println!("\n  from a work to its film or show, {weights:?}");
        for (form, score) in &by_form {
            println!("    {:<12} {}", word(*form), score.line());
        }
    }
    let votes = MediaRepository::new(&db)
        .votes_of(&from.keys().copied().collect::<Vec<_>>())
        .await?;
    for weights in &all {
        let mut score = Score::default();
        for (title, theirs) in &from {
            if votes.get(title).copied().unwrap_or(0) < 5_000 {
                continue;
            }
            let vector = semantic.vector(*title).unwrap_or_default();
            let this = Told {
                vector: &vector,
                genres: genres.get(title).map_or(&[], Vec::as_slice),
                company: &[],
            };
            let near = works_near(&semantic.reading, &index, this, *weights, |_| true, DEEP);
            score.add(near.iter().position(|id| theirs.contains(id)));
        }
        println!("\n  from a film or show to its work, {weights:?}");
        println!("    {:<12} {}", "", score.line());
    }
    Ok(true)
}

/// What one title leads to, for the eye.
pub async fn like(data_dir: &Path, title: &str) -> Result<bool, EvalError> {
    let db = Db::open_in(data_dir).await?;
    let (mut engine, _) = crate::search::engine(data_dir)?;
    let works = WorkRepository::new(&db);
    let index = WorkIndex::new(works.names().await?);
    let Some(semantic) = engine.semantic_mut() else {
        return Err(EvalError::Missing("the model and the index".into()));
    };
    let pairs = works.on_screen().await?;
    let mut said = Vec::new();
    if let Some(found) = index.find(title, &[], 1).first() {
        said.push(found.id);
    }
    let films = SearchRepository::new(&db).exact_title(title, 1).await?;
    said.extend(films.iter().map(|h| h.media_item_id));
    for id in said {
        print(&db, semantic, &index, id, &pairs).await?;
    }
    Ok(true)
}

async fn print(
    db: &Db,
    semantic: &Semantic,
    index: &WorkIndex,
    id: i64,
    pairs: &[sinephile_persistence::repositories::Pair],
) -> Result<(), EvalError> {
    let library = Library {
        index,
        pairs,
        reading: Some(&semantic.reading),
    };
    let found = near(db, semantic, library, id, |_| true, 12).await?;
    let of = |w: &sinephile_persistence::repositories::WorkNames| {
        format!(
            "{} ({}, {}; {})",
            w.title,
            word(w.form),
            w.year.map_or("?".into(), |y| y.to_string()),
            w.genres.join(", ")
        )
    };
    let described = MediaRepository::new(db).facts(&found.seen).await?;
    let own_facts = MediaRepository::new(db).facts(&[id]).await?;
    match index.get(id) {
        Some(w) => println!("\n== {}", of(w)),
        None => println!(
            "\n== {} (watched)",
            own_facts.first().map_or("?", |f| f.title.as_str())
        ),
    }
    println!("  to watch:");
    for id in &found.seen {
        if let Some(f) = described.iter().find(|f| f.id == *id) {
            println!(
                "    {} ({}; {})",
                f.title,
                f.year.map_or("?".into(), |y| y.to_string()),
                f.genres.join(", ")
            );
        }
    }
    println!("  to read:");
    for id in found.works {
        if let Some(w) = index.get(id) {
            println!("    {}", of(w));
        }
    }
    Ok(())
}
