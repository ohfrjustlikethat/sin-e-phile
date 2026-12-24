//! Phase 19 (I79): the Films and TV Shows index on the real catalogue: how long it takes to read and build, and how
//! long each kind of question takes, the selective filters that were slow in SQL above all.

use std::path::Path;
use std::time::Instant;

use sinephile_persistence::repositories::{BrowseRepository, BROWSE_VOTES};
use sinephile_persistence::Db;
use sinephile_search_engine::browse::{BrowseIndex, Query, Sort};

use crate::error::EvalError;

pub async fn run(data_dir: &Path) -> Result<bool, EvalError> {
    let db = Db::open_in(data_dir).await?;
    println!("browse — the Films and TV Shows index on this catalogue\n");
    let t = Instant::now();
    let rows = BrowseRepository::new(&db).rows(BROWSE_VOTES).await?;
    let read = t.elapsed().as_secs_f64() * 1000.0;
    let counts = (
        rows.titles.len(),
        rows.genres.len(),
        rows.regions.len(),
        rows.makers.len(),
    );
    let t = Instant::now();
    let index = BrowseIndex::build(rows);
    let built = t.elapsed().as_secs_f64() * 1000.0;
    println!(
        "  read {read:.0} ms ({} titles, {} genres, {} regions, {} makers), built {built:.0} ms\n",
        counts.0, counts.1, counts.2, counts.3
    );

    let q = |f: fn(&mut Query)| {
        let mut q = Query::default();
        f(&mut q);
        q
    };
    let cases: Vec<(&str, Query)> = vec![
        ("all films, most seen", q(|_| {})),
        ("all films, page 50", q(|q| q.page = 50)),
        ("Documentary", q(|q| q.genre = Some("Documentary".into()))),
        ("Western", q(|q| q.genre = Some("Western".into()))),
        ("War", q(|q| q.genre = Some("War".into()))),
        (
            "Western, page 20",
            q(|q| {
                q.genre = Some("Western".into());
                q.page = 20;
            }),
        ),
        ("1990s", q(|q| q.decade = Some(1990))),
        ("France", q(|q| q.country = Some("France".into()))),
        (
            "Cinema Novo",
            q(|q| q.movement = Some("Cinema Novo".into())),
        ),
        ("letter M", q(|q| q.letter = Some('M'))),
        ("highest rated", q(|q| q.sort = Sort::HighestRated)),
        ("newest", q(|q| q.sort = Sort::Newest)),
        ("Wong Kar-wai", q(|q| q.maker = Some("Wong Kar-wai".into()))),
        (
            "France, 1990s, Drama",
            q(|q| {
                q.country = Some("France".into());
                q.decade = Some(1990);
                q.genre = Some("Drama".into());
            }),
        ),
        (
            "TV shows, A to Z",
            q(|q| {
                q.shows = true;
                q.sort = Sort::Title;
            }),
        ),
        ("kids", q(|q| q.kids = true)),
    ];
    let mut slowest: f64 = 0.0;
    for (name, query) in &cases {
        let mut best = f64::MAX;
        let mut page = Default::default();
        for _ in 0..5 {
            let t = Instant::now();
            page = index.query(query);
            best = best.min(t.elapsed().as_secs_f64() * 1000.0);
        }
        let first = page.ids.first().copied();
        println!(
            "  {name:<24} {best:7.2} ms   {:>7} found, page {} of {}   first {first:?}",
            page.total,
            page.page + 1,
            page.pages
        );
        slowest = slowest.max(best);
    }
    let f = index.facets(false);
    println!(
        "\n  facets (films): {} genres, {} decades, {} countries, {} movements; makers starting \"kuro\": {:?}",
        f.genres.len(),
        f.decades.len(),
        f.countries.len(),
        f.movements.len(),
        index.makers_starting("kuro", 3)
    );
    println!("  slowest question {slowest:.2} ms (target under 50 ms, the page's own budget)");
    Ok(slowest < 50.0)
}
