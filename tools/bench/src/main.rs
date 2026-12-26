//! The tracked benchmarks (Phase 22, E4: "CI fails on a > 10% regression in any tracked benchmark").
//!
//! Wall-clock time on a shared CI runner moves by more than 10% from one run to the next, so a 10% gate on it would
//! fail for nothing and teach everyone to re-run. What is tracked instead is cost that repeats exactly: the heap
//! allocations and bytes each hot path makes over the same synthetic data, counted by a global allocator. More work, or
//! more memory churned, shows as a larger count, every time. Timings stay measured where they are budgets (the
//! harnesses, `tools/uiaudit`), against absolute numbers.
//!
//! Prints one JSON object; `tools/bench/compare.py` holds it to `tools/bench/baseline.json`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

use sinephile_persistence::repositories::{BrowseRows, MediaRepository, SearchRepository};
use sinephile_persistence::{Db, MediaKind, NewMediaItem};
use sinephile_search_engine::browse::{BrowseIndex, Query, Sort};

struct Counting;

static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

// SAFETY: every call is passed to the system allocator unchanged; only counted on the way.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// Allocations and bytes from here to `end`.
fn start() -> (u64, u64) {
    (
        ALLOCS.load(Ordering::Relaxed),
        BYTES.load(Ordering::Relaxed),
    )
}

fn since(from: (u64, u64)) -> (u64, u64) {
    let now = start();
    (now.0 - from.0, now.1 - from.1)
}

/// A deterministic word list for synthetic titles.
const WORDS: [&str; 24] = [
    "night", "river", "silent", "city", "garden", "winter", "stranger", "light", "house", "road",
    "summer", "ghost", "mirror", "ocean", "letter", "blue", "fire", "last", "dream", "north",
    "glass", "song", "black", "morning",
];

fn title(i: usize) -> String {
    let a = WORDS[i % WORDS.len()];
    let b = WORDS[(i / WORDS.len() + 7) % WORDS.len()];
    let c = WORDS[(i / (WORDS.len() * WORDS.len()) + 3) % WORDS.len()];
    match i % 4 {
        0 => format!("The {a} {b}"),
        1 => format!("{a} of {b}"),
        2 => format!("{a} {b} {c}"),
        _ => format!("A {a} {c}"),
    }
}

/// 50,000 titles with genres, regions and makers, as the browse read returns them.
fn browse_rows() -> BrowseRows {
    const GENRES: [&str; 12] = [
        "Drama",
        "Comedy",
        "Thriller",
        "Horror",
        "Romance",
        "Crime",
        "Documentary",
        "Animation",
        "War",
        "Western",
        "Mystery",
        "Family",
    ];
    let mut rows = BrowseRows::default();
    for i in 0..50_000usize {
        let id = i as i64 + 1;
        let kind = if i % 5 == 0 {
            MediaKind::Series
        } else {
            MediaKind::Film
        };
        let votes = (i as i64 * 7_919) % 900_000 + 100;
        rows.titles.push((
            id,
            kind,
            Some(1920 + (i % 104) as i64),
            votes,
            Some((i % 90) as i64 + 10),
            title(i),
        ));
        rows.genres.push((id, GENRES[i % GENRES.len()].to_string()));
        rows.genres
            .push((id, GENRES[(i / 3 + 5) % GENRES.len()].to_string()));
        if i % 5 == 0 {
            rows.regions.push((
                id,
                "country".into(),
                ["France", "Japan", "Italy", "Korea"][i % 4].into(),
            ));
        }
        rows.makers
            .push((id, (i % 5_000) as i64 + 1, format!("Maker {}", i % 5_000)));
    }
    rows
}

fn browse_queries(index: &BrowseIndex) -> usize {
    let mut found = 0;
    for shows in [false, true] {
        for sort in [
            Sort::MostSeen,
            Sort::HighestRated,
            Sort::Newest,
            Sort::Title,
        ] {
            for genre in [None, Some("Drama"), Some("Horror"), Some("Western")] {
                for page in 0..3 {
                    let q = Query {
                        shows,
                        genre: genre.map(str::to_string),
                        sort,
                        page,
                        ..Default::default()
                    };
                    found += index.query(&q).ids.len();
                }
            }
            let q = Query {
                shows,
                decade: Some(1960),
                country: Some("Japan".into()),
                sort,
                ..Default::default()
            };
            found += index.query(&q).ids.len();
            let q = Query {
                shows,
                maker: Some("Maker 42".into()),
                sort,
                ..Default::default()
            };
            found += index.query(&q).ids.len();
            let q = Query {
                shows,
                sort: Sort::Title,
                letter: Some('M'),
                ..Default::default()
            };
            found += index.query(&q).ids.len();
        }
    }
    found
}

/// 3,000 films in a migrated in-memory catalogue, searchable.
async fn catalogue() -> Db {
    let db = Db::in_memory().await.expect("database");
    let media = MediaRepository::new(&db);
    let search = SearchRepository::new(&db);
    for i in 0..3_000usize {
        let name = title(i);
        let id = media
            .insert(&NewMediaItem {
                kind: Some(MediaKind::Film),
                primary_title: name.clone(),
                release_year: Some(1940 + (i % 80) as i64),
                runtime_minutes: Some(80 + (i % 60) as i64),
                rating_votes: Some((i as i64 * 7_919) % 500_000 + 100),
                ..Default::default()
            })
            .await
            .expect("insert");
        sqlx::query("UPDATE titles SET normalised = ? WHERE media_item_id = ?")
            .bind(name.to_lowercase())
            .bind(id)
            .execute(db.pool())
            .await
            .expect("normalise");
        search
            .index_item(id, &name, "", "", "")
            .await
            .expect("index");
    }
    db
}

/// A playlist and its guide, as services write them.
fn television() -> (String, String) {
    let mut list = String::from("#EXTM3U\n");
    let mut guide = String::from("<tv>");
    for i in 0..5_000usize {
        let name = title(i);
        list += &format!(
            "#EXTINF:-1 tvg-id=\"c{i}\" tvg-chno=\"{i}\" group-title=\"UK | Films\",UK: {name} FHD\nhttp://tv.example/live/{i}.ts\n"
        );
        guide += &format!("<channel id=\"c{i}\"><display-name>{name}</display-name></channel>");
    }
    for i in 0..50_000usize {
        let (channel, hour) = (i / 10, i % 10 + 10);
        guide += &format!(
            "<programme start=\"20261226{hour}0000 +0000\" stop=\"20261226{}0000 +0000\" channel=\"c{channel}\"><title>{}</title><desc>What it is about.</desc><category>Film</category><date>19{}</date></programme>",
            hour + 1,
            title(i * 7),
            20 + i % 80
        );
    }
    guide += "</tv>";
    (list, guide)
}

fn main() {
    let mut out: Vec<(String, u64)> = Vec::new();
    let mut record = |name: &str, (allocs, bytes): (u64, u64)| {
        out.push((format!("{name}_allocs"), allocs));
        out.push((format!("{name}_bytes"), bytes));
    };

    // The file names a library scan reads, every fixture name ten times.
    let names: Vec<String> = ["names.psv", "heldout.psv"]
        .iter()
        .flat_map(|f| {
            let path =
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/filenames/").to_string() + f;
            std::fs::read_to_string(path)
                .expect("fixtures")
                .lines()
                .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
                .filter_map(|l| l.split('|').next().map(|n| n.trim().to_string()))
                .collect::<Vec<_>>()
        })
        .collect();
    let at = start();
    let mut parsed = 0;
    for _ in 0..10 {
        for n in &names {
            parsed += usize::from(filename_parser::parse(n).year.is_some());
        }
    }
    record("filenames_parse", since(at));

    // The Films and TV index: built from 50,000 rows, then asked what the page asks.
    let rows = browse_rows();
    let at = start();
    let index = BrowseIndex::build(rows);
    record("browse_build", since(at));
    let at = start();
    let found = browse_queries(&index);
    record("browse_queries", since(at));

    // Live television (Phase 25): a list of 5,000 channels, and a guide of 50,000 programmes read as it comes.
    let (list, guide) = television();
    let at = start();
    let channels = sinephile_live::m3u::read(&list, None)
        .expect("a list")
        .channels
        .len();
    record("live_list", since(at));
    let days = sinephile_live::xmltv::Days {
        from: 0,
        until: i64::MAX,
    };
    let at = start();
    let mut programmes = 0;
    sinephile_live::xmltv::read(guide.as_bytes(), days, |_| true, |_| programmes += 1)
        .expect("a guide");
    record("live_guide", since(at));

    // Search and identification over a catalogue, on one thread.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let (searched, identified) = runtime.block_on(async {
        let db = catalogue().await;
        let search = SearchRepository::new(&db);
        let at = start();
        let mut hits = 0;
        for i in 0..100 {
            hits += search
                .keyword(&title(i * 17), 20)
                .await
                .expect("search")
                .len();
        }
        record("search_keyword", since(at));
        let at = start();
        let mut ok = 0;
        for i in 0..300 {
            let name = format!(
                "{}.{}.1080p.BluRay.x264-GROUP.mkv",
                title(i * 11).replace(' ', "."),
                1940 + (i * 11) % 80
            );
            let evidence = sinephile_library::Evidence {
                name,
                ..Default::default()
            };
            let id = sinephile_library::identify(&db, &evidence)
                .await
                .expect("identify");
            ok += usize::from(id.best().is_some());
        }
        record("identify", since(at));
        (hits, ok)
    });

    let fields: Vec<String> = out.iter().map(|(k, v)| format!("  \"{k}\": {v}")).collect();
    println!("{{\n{}\n}}", fields.join(",\n"));
    eprintln!(
        "bench: {parsed} names with a year, {found} browse results, {searched} search hits, {identified} identified, \
         {channels} channels, {programmes} programmes"
    );
}
