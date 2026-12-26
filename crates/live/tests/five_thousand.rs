//! Phase 25, E1 and E2: a list of 5,000 channels and a guide of 60,000 programmes, from their files to the page.
//!
//! The times allowed are several times what they take here in a debug build (list 0.4 s, guide 3 s, a page 3 ms, a search
//! 40 ms), because a shared machine is slow now and then: they catch a query that reads the whole guide for each channel,
//! not a slow afternoon. `docs/eval-results.md` has the measured numbers.

use std::fmt::Write as _;
use std::io::Write as _;
use std::time::{Duration, Instant};

use sinephile_live::bring::{self, Where};
use sinephile_live::fetch;
use sinephile_persistence::repositories::live::{ChannelsAsked, LiveRepository};
use sinephile_persistence::Db;

const CHANNELS: usize = 5_000;
const EACH: usize = 12;
/// 2026-12-26 12:00:00 UTC.
const NOW: i64 = 1_798_286_400;

const KINDS: [&str; 4] = ["News", "Film", "Culture", "Sport"];
const LANDS: [&str; 4] = ["UK", "FR", "JP", "BR"];

fn list() -> String {
    let mut out = String::from("#EXTM3U\n");
    for i in 0..CHANNELS {
        let (kind, land) = (KINDS[i % 4], LANDS[i / 4 % 4]);
        writeln!(
            out,
            "#EXTINF:-1 tvg-id=\"c{i}\" tvg-chno=\"{}\" group-title=\"{kind}\",{land}: {kind} {i} FHD\nhttp://tv.example/live/{i}.ts",
            i + 1
        )
        .unwrap();
    }
    out
}

/// Each channel's day, an hour to a programme, from four hours ago.
fn guide() -> Vec<u8> {
    let stamp = |h: usize| format!("20261226{:02}0000 +0000", 8 + h);
    let mut out = String::from("<tv>");
    for i in 0..CHANNELS {
        write!(
            out,
            "<channel id=\"c{i}\"><display-name>{i}</display-name></channel>"
        )
        .unwrap();
    }
    for i in 0..CHANNELS {
        for h in 0..EACH {
            write!(
                out,
                "<programme start=\"{}\" stop=\"{}\" channel=\"c{i}\"><title>Hour {h} of {i}</title><desc>What it is about, at some length.</desc></programme>",
                stamp(h),
                stamp(h + 1)
            )
            .unwrap();
        }
    }
    out.push_str("</tv>");
    let mut zipped = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    zipped.write_all(out.as_bytes()).unwrap();
    zipped.finish().unwrap()
}

fn within(allowed: Duration, what: &str, began: Instant) {
    let took = began.elapsed();
    println!("{what}: {took:?}");
    assert!(took < allowed, "{what} took {took:?}, of {allowed:?}");
}

#[tokio::test]
async fn five_thousand_channels_and_their_guide_come_in_and_are_found() {
    let dir = tempfile::tempdir().unwrap();
    let (channels, programmes) = (dir.path().join("mine.m3u"), dir.path().join("guide.gz"));
    std::fs::write(&programmes, guide()).unwrap();
    std::fs::write(&channels, list()).unwrap();
    let db = Db::open(&dir.path().join("t.db")).await.unwrap();
    let client = fetch::client();
    let repo = LiveRepository::new(&db);

    let began = Instant::now();
    let place = Where::typed(channels.to_str().unwrap()).unwrap();
    let read = bring::read(&client, &place).await.unwrap();
    let id = bring::add(&db, &place, "Mine", programmes.to_str(), read, NOW)
        .await
        .unwrap();
    within(Duration::from_secs(5), "the list", began);

    let source = repo
        .sources()
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.id == id);
    let began = Instant::now();
    let said = bring::guide(
        &db,
        &client,
        &source.unwrap(),
        &dir.path().join("cache"),
        NOW,
    )
    .await
    .unwrap();
    within(Duration::from_secs(40), "its guide", began);
    assert_eq!(said.channels, CHANNELS);
    assert_eq!(said.programmes, CHANNELS * EACH);
    assert!(programmes.exists(), "the person's own file is left alone");

    let me = 1;
    let asked = |text| ChannelsAsked {
        profile_id: me,
        text,
        now: NOW,
        ..ChannelsAsked::default()
    };
    let began = Instant::now();
    let (total, page) = repo.channels(&asked(None), 4_000, 60).await.unwrap();
    within(Duration::from_millis(250), "a page", began);
    assert_eq!((total, page.len()), (CHANNELS as i64, 60));
    assert_eq!(
        (page[0].name.as_str(), page[0].country.as_deref()),
        ("News 4000", Some("GB"))
    );

    // By its name, and by what is on it later; not by what is over.
    for (text, names) in [
        ("sport 4999", vec!["Sport 4999"]),
        ("hour 9 of 4321", vec!["Film 4321"]),
        ("hour 1 of 4321", vec![]),
    ] {
        let began = Instant::now();
        let (_, found) = repo.channels(&asked(Some(text)), 0, 60).await.unwrap();
        within(Duration::from_millis(500), text, began);
        let found: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(found, names, "{text}");
    }
}
