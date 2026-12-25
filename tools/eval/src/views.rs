//! Phase 20 E4 (docs/specs/smart-views.md, section 3): the smart views over a real watchlist, the 50 films `eval import`
//! puts on one (MovieLens' most-rated, ranks 551 to 600 of the export, every twelfth), in a profile made for it and
//! deleted after. With `--ask` the default install's sources (this PC's files, the Internet Archive) are asked about
//! each first, as the daily check would. Each view's titles are checked against facts read straight from the database,
//! both ways (every title shown meets the view's definition; every title meeting it is shown); Matches your mood
//! prints its first five per mood for a judgement by hand.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use sinephile_imports::{import, read};
use sinephile_persistence::repositories::{ListRef, NewProfile, ProfileRepository};
use sinephile_persistence::Db;
use sinephile_taste::views::{self, Shown, Why};

use crate::error::EvalError;

/// Where the import's watchlist comes from unless `--from` says: the export's films from this rank (the tuning list).
pub const FROM: usize = 550;
/// The evening the harness judges Tonight at: 21:30, tonight ending at the default 23:30.
const EVENING: i64 = 21 * 60 + 30;

fn ids(v: &[Shown]) -> Vec<i64> {
    v.iter().map(|s| s.id).collect()
}

/// Every title in `shown` meets `holds`, and every title on the list that meets it is shown: the failures in words.
fn both_ways(
    name: &str,
    list: &[i64],
    shown: &[Shown],
    holds: impl Fn(i64) -> bool,
    names: &HashMap<i64, String>,
) -> Vec<String> {
    let inside: HashSet<i64> = ids(shown).into_iter().collect();
    let mut out = Vec::new();
    for id in &inside {
        if !holds(*id) {
            out.push(format!(
                "{name}: {} is shown but does not meet the view",
                names[id]
            ));
        }
    }
    for id in list {
        if holds(*id) && !inside.contains(id) {
            out.push(format!(
                "{name}: {} meets the view but is not shown",
                names[id]
            ));
        }
    }
    out
}

pub async fn run(data_dir: &Path, ask: bool, from: usize) -> Result<bool, EvalError> {
    println!("views — the smart views over a real watchlist (Phase 20 E4), the export's films from rank {}\n", from + 1);
    let export = crate::imports::export(data_dir, from)?;
    let db = Db::open_in(data_dir).await?;
    let (_, entries) = read(&export.path).map_err(|e| EvalError::Missing(e.to_string()))?;
    let profiles = ProfileRepository::new(&db);
    let me = profiles
        .create_with(&NewProfile {
            name: &format!("eval-views-{}", std::process::id()),
            ..Default::default()
        })
        .await?;
    let result = judge(&db, data_dir, me, &entries, ask).await;
    profiles.delete(me).await?;
    result
}

async fn judge(
    db: &Db,
    data_dir: &Path,
    me: i64,
    entries: &[sinephile_imports::Entry],
    ask: bool,
) -> Result<bool, EvalError> {
    import(db, me, entries, "2026-12-25 12:00:00").await?;
    let list: Vec<i64> = ProfileRepository::new(db).watchlist(me).await?;
    let names: HashMap<i64, String> = sinephile_persistence::repositories::MediaRepository::new(db)
        .facts(&list)
        .await?
        .into_iter()
        .map(|f| (f.id, format!("{} ({})", f.title, f.year.unwrap_or(0))))
        .collect();
    println!(
        "  the watchlist: {} titles from the export's {} on it",
        list.len(),
        entries.iter().filter(|e| e.watchlist).count()
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);

    if ask {
        let http: Arc<dyn sinephile_metadata_api::Transport> =
            Arc::new(sinephile_metadata_api::HttpTransport::new());
        let resolver = sinephile_sources::Resolver::new(vec![
            sinephile_sources::Entry::new(Arc::new(
                sinephile_sources::backends::local::LocalFileBackend::new(Some(db.clone())),
            )),
            sinephile_sources::Entry::new(Arc::new(
                sinephile_sources::backends::archive::InternetArchiveBackend::new(http),
            )),
        ]);
        let t0 = std::time::Instant::now();
        let asked = sinephile_playback::ask_about(
            db,
            &resolver,
            &list,
            now,
            std::time::Duration::from_millis(300),
        )
        .await
        .map_err(|e| EvalError::Missing(e.to_string()))?;
        println!(
            "  asked this PC's files and the Internet Archive about {asked} titles in {:.0} s",
            t0.elapsed().as_secs_f64()
        );
    }

    // The raw facts, read without the views' code: runtimes, the sources' answers, what plays here.
    let runtime: HashMap<i64, Option<i64>> = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT id, runtime_minutes FROM media_items WHERE id IN (SELECT media_item_id FROM watchlist_items WHERE profile_id = ?)",
    )
    .bind(me)
    .fetch_all(db.pool())
    .await?
    .into_iter()
    .collect();
    let answers: HashMap<i64, (i64, String)> = sqlx::query_as::<_, (i64, i64, String)>(
        "SELECT media_item_id, streams, checked_at FROM title_availability
         WHERE media_item_id IN (SELECT media_item_id FROM watchlist_items WHERE profile_id = ?)",
    )
    .bind(me)
    .fetch_all(db.pool())
    .await?
    .into_iter()
    .map(|(id, n, at)| (id, (n, at)))
    .collect();
    let here: HashSet<i64> = sqlx::query_scalar::<_, i64>(
        "SELECT DISTINCT m.media_item_id FROM local_file_matches m JOIN local_files f ON f.id = m.local_file_id
         WHERE f.missing_since IS NULL
         UNION SELECT media_item_id FROM playable_now
         UNION SELECT media_item_id FROM downloads WHERE state = 'done' AND media_item_id IS NOT NULL",
    )
    .fetch_all(db.pool())
    .await?
    .into_iter()
    .collect();
    let week_ago = sinephile_persistence::time::iso_of(now - views::FRESH_DAYS * 86_400);
    let month_ago = sinephile_persistence::time::iso_of(now - views::HARD_DAYS * 86_400);

    let facts = views::gather(db, me, ListRef::Watchlist, &HashMap::new()).await?;
    let mut failures = Vec::new();

    let available = views::available_now(&facts, now);
    failures.extend(both_ways(
        "Available now",
        &list,
        &available,
        |id| {
            here.contains(&id)
                || answers
                    .get(&id)
                    .is_some_and(|(n, at)| *n > 0 && *at >= week_ago)
        },
        &names,
    ));
    let hard = views::hard_to_find(&facts, now);
    failures.extend(both_ways(
        "Hard to find",
        &list,
        &hard,
        |id| {
            !here.contains(&id)
                && answers
                    .get(&id)
                    .is_some_and(|(n, at)| *n == 0 && *at >= month_ago)
        },
        &names,
    ));
    let (tonight, unknown) = views::short_enough(&facts, EVENING, views::BEDTIME);
    let limit = views::tonight_limit(EVENING, views::BEDTIME);
    failures.extend(both_ways(
        "Short enough for tonight",
        &list,
        &tonight,
        |id| {
            runtime
                .get(&id)
                .copied()
                .flatten()
                .is_some_and(|m| m > 0 && m <= limit)
        },
        &names,
    ));
    let newly = views::newly_available(&facts, now);

    let line = |s: &Shown| match &s.why {
        Why::OnThisPc => "on this PC".to_string(),
        Why::Downloaded => "downloaded".into(),
        Why::FreeToStream => "free to stream (Playable now)".into(),
        Why::Sources { streams, .. } => format!("{streams} found"),
        Why::NoSource { .. } => "no source had it".into(),
        Why::FitsTonight { minutes, done_by } => format!(
            "{minutes} min, done by {:02}:{:02}",
            done_by / 60,
            done_by % 60
        ),
        Why::CloseToMood { closeness } => format!("closeness {closeness:.3}"),
        Why::Found { .. } => "found lately".into(),
    };
    let show = |name: &str, v: &[Shown]| {
        println!("\n  {name}: {}", v.len());
        for s in v.iter().take(12) {
            println!(
                "    {:<52} {}",
                names.get(&s.id).cloned().unwrap_or_default(),
                line(s)
            );
        }
        if v.len() > 12 {
            println!("    ... and {} more", v.len() - 12);
        }
    };
    show("Available now", &available);
    show("Hard to find", &hard);
    show(
        &format!(
            "Short enough for tonight (21:30, up to {limit} min; {unknown} without a runtime)"
        ),
        &tonight,
    );
    show("Newly available (none expected on a first answer)", &newly);
    if !newly.is_empty() {
        failures.push("Newly available holds titles on their first answer".into());
    }

    // Matches your mood: each mood's first five, for the judgement by hand.
    let (engine, _) = crate::search::engine(data_dir)?;
    let mut engine = engine;
    match engine.semantic_mut() {
        None => println!("\n  Matches your mood: no meaning index in this data, not judged"),
        Some(s) => {
            let indexed = s.index.len();
            for mood in sinephile_taste::mood::MOODS {
                let Ok(v) = s.embedder.embed_query(mood.sentence) else {
                    continue;
                };
                let Some(cut) = views::mood_cut(&*s, &v, indexed) else {
                    continue;
                };
                let close = views::closeness_to(&*s, &v, &list);
                let facts = views::gather(db, me, ListRef::Watchlist, &close).await?;
                let matched = views::by_mood(&facts, cut, &mood);
                println!(
                    "\n  Matches your mood, \"{}\" (cut {cut:.3}): {} of {}",
                    mood.title,
                    matched.len(),
                    close.len()
                );
                let genres: HashMap<i64, String> =
                    facts.iter().map(|f| (f.id, f.genres.join(", "))).collect();
                for s in matched.iter().take(5) {
                    println!(
                        "    {:<52} {}  [{}]",
                        names.get(&s.id).cloned().unwrap_or_default(),
                        line(s),
                        genres.get(&s.id).cloned().unwrap_or_default()
                    );
                }
                let mut nearest: Vec<(i64, f32)> = close.iter().map(|(id, c)| (*id, *c)).collect();
                nearest.sort_by(|a, b| b.1.total_cmp(&a.1));
                let words: Vec<String> = nearest
                    .iter()
                    .take(5)
                    .map(|(id, c)| format!("{} {c:.3}", names.get(id).cloned().unwrap_or_default()))
                    .collect();
                println!("      the five closest, cut or not: {}", words.join("; "));
            }
        }
    }

    println!();
    for f in &failures {
        println!("  FAIL {f}");
    }
    let met = failures.is_empty();
    println!(
        "  E4 (each view holds exactly what its definition says, by the database's own facts): {}",
        if met {
            "met, moods judged by hand below"
        } else {
            "NOT MET"
        }
    );
    Ok(met)
}
