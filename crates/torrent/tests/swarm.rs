//! The engine against a real swarm on loopback (see `common`).

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use rand::{Rng, SeedableRng};
use sinephile_torrent::{SeedingPolicy, State, StreamServer, Wanted};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

const LAYOUT: &[(&str, usize)] = &[
    ("Test.Film.1922.mkv", 12 * MIB + 12_345),
    ("Sample/test.film.sample.mkv", 2 * MIB),
    ("readme.txt", 900),
];

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_leecher_gets_every_byte_and_finds_the_feature() {
    let s = swarm(LAYOUT, None).await;
    let dir = temp();
    let (leech, id) = s.leecher(dir.path(), SeedingPolicy::KeepSeeding).await;

    let main = leech.main_file(&id, Wanted::default()).unwrap();
    assert_eq!(
        main.path, "Test.Film.1922.mkv",
        "not the sample, not the readme"
    );

    wait_finished(&leech, &id, Duration::from_secs(60)).await;
    for (rel, bytes) in &s.files {
        let file = leech
            .files(&id)
            .unwrap()
            .into_iter()
            .find(|f| &f.path == rel)
            .unwrap();
        let on_disk = std::fs::read(leech.file_path(&id, &file).unwrap()).unwrap();
        assert!(on_disk == *bytes, "{rel} differs from the source");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn health_says_the_port_and_who_connected_in() {
    // Appendix F, I51. The leecher connects out to the seeder: on the seeder's side that peer came in (the port is
    // reachable), on the leecher's it did not. Slowed, so the peers are still connected when asked. DHT is off here.
    let s = swarm(LAYOUT, Some(1024 * 1024)).await;
    let dir = temp();
    let (leech, _id) = s.leecher(dir.path(), SeedingPolicy::KeepSeeding).await;
    let started = Instant::now();
    let seeder = loop {
        let h = s.seeder.health();
        if h.peers_in > 0 || started.elapsed() > Duration::from_secs(20) {
            break h;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(seeder.port.is_some(), "{seeder:?}");
    assert_eq!(seeder.dht_nodes, None, "DHT off in the test's engines");
    assert!(seeder.peers_in >= 1, "the leecher came in: {seeder:?}");
    let leecher = leech.health();
    assert!(leecher.peers >= 1, "{leecher:?}");
    assert_eq!(
        leecher.peers_in, 0,
        "it went out to the seeder: {leecher:?}"
    );
    assert_eq!(leecher.adapter, None);
}

/// The author, 2026-11-21: after a finished download was deleted, playing the same torrent
/// from Streams tried to play the deleted files. The session still held the torrent and
/// counted every piece as had. A held torrent whose files are all gone is dropped and fetched
/// again; one whose files are there is left alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_held_torrent_whose_files_were_deleted_is_fetched_again() {
    use sinephile_torrent::{AddOptions, Source};
    let s = swarm(LAYOUT, None).await;
    let dir = temp();
    let (leech, id) = s.leecher(dir.path(), SeedingPolicy::KeepSeeding).await;
    wait_finished(&leech, &id, Duration::from_secs(60)).await;
    assert!(
        !leech.drop_if_files_gone(&id).await.unwrap(),
        "its files are there: kept"
    );
    assert!(leech.has(&id));

    // Deleted behind the engine's back, as clearing a download used to.
    let main = leech.main_file(&id, Wanted::default()).unwrap();
    let file = leech.file_path(&id, &main).unwrap();
    let folder = file.parent().unwrap().to_path_buf();
    for (rel, _) in LAYOUT {
        let _ = std::fs::remove_file(folder.join(rel));
    }
    assert!(!file.exists());

    // Asked for again: fetched from nothing, not "finished" over files that are gone.
    let again = leech
        .add(
            Source::File(s.torrent.clone()),
            AddOptions {
                initial_peers: vec![s.peer],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(again, id);
    wait_finished(&leech, &id, Duration::from_secs(60)).await;
    let on_disk = std::fs::read(&file).expect("the file is back");
    assert!(on_disk == s.bytes("Test.Film.1922.mkv"), "and whole");
}

/// ADR-0057 (the author found 524 GB of streams kept): streaming one file of a torrent
/// fetched every file in it. Only the file watched is fetched now.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn streaming_fetches_only_the_file_watched() {
    use sinephile_torrent::play::prepare;
    use sinephile_torrent::{AddOptions, Engine, Source};
    let s = swarm(LAYOUT, None).await;
    let dir = temp();
    let engine = Arc::new(Engine::start(offline_config(dir.path())).await.unwrap());
    let server = StreamServer::start().await.unwrap();
    let p = prepare(
        &engine,
        &server,
        Source::File(s.torrent.clone()),
        None,
        Wanted::default(),
        AddOptions {
            initial_peers: vec![s.peer],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(p.file.path, "Test.Film.1922.mkv");
    assert!(engine.is_stream(&p.id));
    wait_finished(&engine, &p.id, Duration::from_secs(60)).await;
    let main = (12 * MIB + 12_345) as u64;
    let had = engine.status(&p.id).unwrap().progress_bytes;
    assert!(
        had <= main + MIB as u64,
        "fetched {had} bytes for a {main}-byte file: the sample came too"
    );
    let on_disk = std::fs::read(engine.file_path(&p.id, &p.file).unwrap()).unwrap();
    assert!(
        on_disk == s.bytes("Test.Film.1922.mkv"),
        "the film is whole"
    );
    let record =
        std::fs::read_to_string(engine.config().session_dir().join("stream-cache.json")).unwrap();
    assert!(
        record.contains(&p.id),
        "when it was watched is kept: {record}"
    );
}

/// Playing another file of a torrent that is still coming chooses its files again, and librqbit 9.0.1 could stop for
/// good there: it took the torrent's state and then its peers, while a peer asking for its next piece takes the two the
/// other way round. Nothing in the engine moves after that. Seen once, in the pre-push run; here it is asked for.
///
/// Its own runtime, because one with a stuck thread in it can only be left behind, not waited for.
#[test]
fn choosing_other_files_while_they_come_never_stops_the_engine() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap();
    let (tell, told) = std::sync::mpsc::channel();
    rt.spawn(async move {
        let s = swarm(LAYOUT, Some(4 * MIB as u32)).await;
        let dir = temp();
        let (leech, id) = s.leecher(dir.path(), SeedingPolicy::KeepSeeding).await;
        let film = leech.main_file(&id, Wanted::default()).unwrap().index;
        let all: Vec<usize> = (0..LAYOUT.len()).collect();
        let mut chosen = 0;
        while !leech.status(&id).unwrap().finished {
            chosen += 1;
            let files = if chosen % 2 == 0 { &[film][..] } else { &all };
            leech.select_files(&id, files).await.unwrap();
        }
        tell.send(chosen).unwrap();
    });
    match told.recv_timeout(Duration::from_secs(30)) {
        Ok(chosen) => assert!(chosen > 50, "too few to have met it: {chosen}"),
        Err(e) => {
            rt.shutdown_background();
            panic!("the engine stopped: {e}");
        }
    }
}

/// Appendix F, I53 (D70): subtitles in the torrent of what is watched, fetched when they are the ones to show.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_subtitle_in_the_torrent_is_brought_here_and_nothing_else_is() {
    use sinephile_torrent::play::{beside, prepare, streamed};
    use sinephile_torrent::{AddOptions, Engine, Source};
    let layout: &[(&str, usize)] = &[
        ("Subs/English.srt", 70_000),
        ("Extras/Interview.mkv", 9 * MIB),
        ("Test.Film.1922.mkv", 12 * MIB),
    ];
    let s = swarm(layout, None).await;
    let dir = temp();
    let engine = Arc::new(Engine::start(offline_config(dir.path())).await.unwrap());
    let server = StreamServer::start().await.unwrap();
    let opts = AddOptions {
        initial_peers: vec![s.peer],
        ..Default::default()
    };
    let source = Source::File(s.torrent.clone());
    let p = prepare(&engine, &server, source, None, Wanted::default(), opts)
        .await
        .unwrap();
    let index = |name: &str| {
        let files = engine.files(&p.id).unwrap();
        files.iter().find(|f| f.path == name).unwrap().index
    };
    let (srt, extra) = (index("Subs/English.srt"), index("Extras/Interview.mkv"));
    let route = server.route_of(&p.url).unwrap();
    assert_eq!(
        streamed(&engine, &route),
        Some((p.id.clone(), p.file.index))
    );
    assert_eq!(streamed(&engine, "0123456789abcdef-0"), None);
    let wait = Duration::from_secs(20);
    let here = beside(&engine, &p.id, p.file.index, srt, wait)
        .await
        .unwrap();
    assert!(
        std::fs::read(&here).unwrap() == s.bytes("Subs/English.srt"),
        "whole"
    );
    assert!(
        beside(&engine, &p.id, p.file.index, extra, wait)
            .await
            .is_err(),
        "a film's length of anything is not a subtitle"
    );
    wait_finished(&engine, &p.id, Duration::from_secs(60)).await;
    let mut kept = engine.selected_files(&p.id).unwrap().unwrap();
    kept.sort_unstable();
    let mut both = vec![srt, p.file.index];
    both.sort_unstable();
    assert_eq!(
        kept, both,
        "the film goes on coming, and the interview never does"
    );
}

/// ADR-0057: past the cap the streams least recently watched are deleted, never one playing;
/// at start, what nothing streams from is deleted too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_stream_cache_keeps_to_its_cap_and_clears_what_nothing_owns() {
    use sinephile_torrent::play::prepare;
    use sinephile_torrent::{AddOptions, Engine, Source};
    let s = swarm(LAYOUT, None).await;
    let dir = temp();
    let mut config = offline_config(dir.path());
    config.stream_cache_bytes = MIB as u64;
    let engine = Arc::new(Engine::start(config).await.unwrap());
    let server = StreamServer::start().await.unwrap();
    let p = prepare(
        &engine,
        &server,
        Source::File(s.torrent.clone()),
        None,
        Wanted::default(),
        AddOptions {
            initial_peers: vec![s.peer],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    wait_finished(&engine, &p.id, Duration::from_secs(60)).await;
    let film = engine.file_path(&p.id, &p.file).unwrap();
    let stray = engine.config().downloads_dir().join("Left from before");
    std::fs::create_dir_all(&stray).unwrap();
    std::fs::write(stray.join("old.mkv"), b"not anything's").unwrap();

    // Playing (named, and the stream opened last): kept, however far over the cap; the
    // stray goes.
    let gone = engine
        .trim_streams(std::slice::from_ref(&p.id), true)
        .await
        .unwrap();
    assert!(gone.is_empty(), "{gone:?}");
    assert!(engine.has(&p.id) && film.exists());
    assert!(!stray.exists(), "nothing owned it");
    let gone = engine.trim_streams(&[], false).await.unwrap();
    assert!(
        gone.is_empty(),
        "the stream opened last is taken to be playing: {gone:?}"
    );

    // Another stream opened since, and this one over the cap: removed, files and all.
    engine.touch_stream("another-stream");
    let gone = engine.trim_streams(&[], false).await.unwrap();
    assert_eq!(gone, vec![p.id.clone()]);
    assert!(!engine.has(&p.id));
    let deadline = Instant::now() + Duration::from_secs(5);
    while film.exists() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!film.exists(), "its file is deleted");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn seeding_stops_at_completion_by_default() {
    let s = swarm(LAYOUT, None).await;
    let (a, b) = (temp(), temp());
    let (stopper, id1) = s.leecher(a.path(), SeedingPolicy::StopAtCompletion).await;
    let (keeper, id2) = s.leecher(b.path(), SeedingPolicy::KeepSeeding).await;
    wait_finished(&stopper, &id1, Duration::from_secs(60)).await;
    wait_finished(&keeper, &id2, Duration::from_secs(60)).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        stopper.status(&id1).unwrap().state,
        State::Paused,
        "still seeding"
    );
    assert_eq!(
        keeper.status(&id2).unwrap().state,
        State::Live,
        "the user chose to keep seeding"
    );
}

/// GET through the streaming server, with an optional Range header.
async fn get(url: &str, range: Option<&str>) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut sock = tokio::net::TcpStream::connect(host).await.unwrap();
    let mut req = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n");
    if let Some(r) = range {
        req.push_str(&format!("Range: {r}\r\n"));
    }
    req.push_str("\r\n");
    sock.write_all(req.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    sock.read_to_end(&mut raw).await.unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let mut lines = head.split("\r\n");
    let status: u16 = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    (status, headers, raw[split + 4..].to_vec())
}

fn header<'a>(h: &'a [(String, String)], k: &str) -> Option<&'a str> {
    h.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_stream_is_byte_identical_to_the_source_whole_and_in_ranges() {
    // Phase 7 E5: "Range requests are byte-correct — verified by streaming a file and
    // comparing its hash to a full download." Compared byte for byte, which is stricter.
    let s = swarm(LAYOUT, None).await;
    let dir = temp();
    let (leech, id) = s.leecher(dir.path(), SeedingPolicy::KeepSeeding).await;
    let leech = Arc::new(leech);
    let file = leech.main_file(&id, Wanted::default()).unwrap();
    let server = StreamServer::start().await.unwrap();
    let url = server.publish("film", leech.stream_source(&id, &file).unwrap());
    let source = s.bytes("Test.Film.1922.mkv");
    let len = source.len();

    // Ranges first, while the torrent is still downloading: these come from the live
    // stream, out of order, which is exactly what a seeking player does.
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    for _ in 0..20 {
        let a = rng.gen_range(0..len - 1);
        let b = (a + rng.gen_range(1..300_000)).min(len - 1);
        let (status, h, body) = get(&url, Some(&format!("bytes={a}-{b}"))).await;
        assert_eq!(status, 206);
        assert_eq!(
            header(&h, "content-range"),
            Some(format!("bytes {a}-{b}/{len}").as_str())
        );
        assert!(body == source[a..=b], "range {a}-{b} differs");
    }
    let (status, _, tail) = get(&url, Some("bytes=-1000")).await;
    assert_eq!((status, tail.as_slice()), (206, &source[len - 1000..]));

    let (status, h, whole) = get(&url, None).await;
    assert_eq!(status, 200);
    assert_eq!(header(&h, "content-type"), Some("video/x-matroska"));
    assert_eq!(header(&h, "accept-ranges"), Some("bytes"));
    assert!(whole == source, "the full stream differs from the source");

    let (status, h, _) = get(&url, Some(&format!("bytes={len}-"))).await;
    assert_eq!(status, 416);
    assert_eq!(
        header(&h, "content-range"),
        Some(format!("bytes */{len}").as_str())
    );

    // The token is the key: the same path without it is not found.
    let bad = url.replace(&url.split('/').nth(3).unwrap().to_string(), "wrong-token");
    assert_eq!(get(&bad, None).await.0, 404);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_seek_into_an_unbuffered_region_is_served_quickly() {
    // Phase 7 E2's mechanism, on loopback: the seek moves librqbit's lookahead window.
    let s = swarm(&[("Test.Film.1922.mkv", 40 * MIB)], Some(8 * MIB as u32)).await;
    let dir = temp();
    let (leech, id) = s.leecher(dir.path(), SeedingPolicy::KeepSeeding).await;
    let mut stream = leech.stream(&id, 0).await.unwrap();
    let mut buf = vec![0u8; MIB];
    stream.read_exact(&mut buf).await.unwrap();
    let source = s.bytes("Test.Film.1922.mkv");
    let at = 32 * MIB as u64;
    let start = Instant::now();
    stream.seek(std::io::SeekFrom::Start(at)).await.unwrap();
    stream.read_exact(&mut buf).await.unwrap();
    let took = start.elapsed();
    assert!(
        buf == source[at as usize..at as usize + MIB],
        "wrong bytes after the seek"
    );
    assert!(took < Duration::from_secs(5), "seek took {took:?}");
    println!("seek to 80% and read 1 MiB: {took:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_dead_swarm_fails_fast_with_a_clear_error() {
    // Phase 7 E4. The only "peer" is a port nobody listens on.
    let s = swarm(LAYOUT, None).await;
    let dead = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap()
    };
    let dir = temp();
    let mut config = offline_config(dir.path());
    config.dead_swarm_after = std::time::Duration::from_secs(3);
    let engine = Arc::new(sinephile_torrent::Engine::start(config).await.unwrap());
    let id = engine
        .add(
            sinephile_torrent::Source::File(s.torrent.clone()),
            sinephile_torrent::AddOptions {
                initial_peers: vec![dead],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let file = engine.main_file(&id, Wanted::default()).unwrap();
    let server = StreamServer::start().await.unwrap();
    let url = server.publish("film", engine.stream_source(&id, &file).unwrap());
    let start = Instant::now();
    let err = engine.wait_for_peers(&id).await.unwrap_err();
    let took = start.elapsed();
    assert!(err.to_string().contains("nobody is sharing this"), "{err}");
    assert!(took < Duration::from_secs(5), "took {took:?}");
    // Through the server the request ends rather than hanging — and says why, with a
    // 503, rather than promising a 206 whose body never arrives.
    let ended = tokio::time::timeout(Duration::from_secs(10), get(&url, Some("bytes=0-99"))).await;
    let (status, _, body) = ended.expect("the streaming request hung on a dead swarm");
    assert_eq!((status, body.len()), (503, 0));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_download_survives_a_restart() {
    // Subtask 7.7: stop mid-download, start again from the same data directory.
    let s = swarm(&[("Test.Film.1922.mkv", 24 * MIB)], Some(4 * MIB as u32)).await;
    let dir = temp();
    let (leech, id) = s.leecher(dir.path(), SeedingPolicy::KeepSeeding).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let before = leech.status(&id).unwrap();
    assert!(!before.finished, "too fast to test a restart: {before:?}");
    leech.stop().await;
    // The record of which pieces are done is on disk the moment stop returns. librqbit
    // writes it from a background task, every 16 MiB and when a torrent is dropped; the
    // 10 MiB here never reached the first, so the restart below depended on winning a race
    // with the second (D83: lost twice on CI).
    let saved: u32 = std::fs::read_dir(dir.path().join("torrent-session"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "bitv"))
        .map(|e| {
            std::fs::read(e.path())
                .unwrap()
                .iter()
                .map(|b| b.count_ones())
                .sum::<u32>()
        })
        .sum();
    assert!(
        saved > 0,
        "no finished piece was on disk when stop returned"
    );

    let mut config = offline_config(dir.path());
    config.seeding = SeedingPolicy::KeepSeeding;
    let again = sinephile_torrent::Engine::start(config).await.unwrap();
    let listed = again.list();
    assert_eq!(listed.len(), 1, "the torrent was not remembered");
    assert_eq!(listed[0].id, id);
    // Progress came back from disk (fastresume), not from zero.
    again.wait_ready(&id).await.unwrap();
    let resumed = again.status(&id).unwrap();
    assert!(
        resumed.progress_bytes >= before.progress_bytes && resumed.progress_bytes > 0,
        "progress lost: {} before the stop, {} after ({resumed:?})",
        before.progress_bytes,
        resumed.progress_bytes
    );
    // With DHT and trackers off nothing can find the seeder again, which in real use
    // they would. Stand in for them: forget the torrent but keep its files, and add it
    // back with the seeder as a peer. The kept pieces are re-checked, not re-fetched.
    again.remove(&id, false).await.unwrap();
    let readded = again
        .add(
            sinephile_torrent::Source::File(s.torrent.clone()),
            sinephile_torrent::AddOptions {
                initial_peers: vec![s.peer],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(readded, id);
    assert!(
        again.status(&id).unwrap().progress_bytes >= before.progress_bytes,
        "the kept pieces were thrown away"
    );
    wait_finished(&again, &id, Duration::from_secs(60)).await;
    let file = again.files(&id).unwrap().remove(0);
    let on_disk = std::fs::read(again.file_path(&id, &file).unwrap()).unwrap();
    assert!(
        on_disk == s.bytes("Test.Film.1922.mkv"),
        "the resumed file differs"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn prepare_turns_a_torrent_into_a_playable_address() {
    let s = swarm(LAYOUT, None).await;
    let dir = temp();
    let mut config = offline_config(dir.path());
    config.seeding = SeedingPolicy::KeepSeeding;
    let engine = Arc::new(sinephile_torrent::Engine::start(config).await.unwrap());
    let server = StreamServer::start().await.unwrap();
    let prepared = sinephile_torrent::play::prepare(
        &engine,
        &server,
        sinephile_torrent::Source::File(s.torrent.clone()),
        None,
        Wanted::default(),
        sinephile_torrent::AddOptions {
            initial_peers: vec![s.peer],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(prepared.file.path, "Test.Film.1922.mkv");
    let (status, _, body) = get(&prepared.url, Some("bytes=0-65535")).await;
    assert_eq!(status, 206);
    assert!(body == s.bytes("Test.Film.1922.mkv")[..65536]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_the_fallback_gives_up_on_is_paused_and_taken_down() {
    // Appendix F, I52 (D69). Slowed, so it is still fetching when abandoned.
    let s = swarm(LAYOUT, Some(512 * 1024)).await;
    let dir = temp();
    let engine = Arc::new(
        sinephile_torrent::Engine::start(offline_config(dir.path()))
            .await
            .unwrap(),
    );
    let server = StreamServer::start().await.unwrap();
    let prepared = sinephile_torrent::play::prepare(
        &engine,
        &server,
        sinephile_torrent::Source::File(s.torrent.clone()),
        None,
        Wanted::default(),
        sinephile_torrent::AddOptions {
            initial_peers: vec![s.peer],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(engine.is_stream(&prepared.id));
    assert!(
        !sinephile_torrent::play::abandon(&engine, &server, "http://127.0.0.1:9/elsewhere/x").await,
        "an address this server never published is left alone"
    );
    assert!(sinephile_torrent::play::abandon(&engine, &server, &prepared.url).await);
    assert_eq!(engine.status(&prepared.id).unwrap().state, State::Paused);
    let (status, _, _) = get(&prepared.url, None).await;
    assert_eq!(status, 404, "its address is taken down");
    assert!(
        !sinephile_torrent::play::abandon(&engine, &server, &prepared.url).await,
        "once"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_resolved_torrent_the_engine_holds_plays_without_being_added_again() {
    use sinephile_torrent::play::{target, Target};
    use source_protocol::PlayableStream;
    let s = swarm(LAYOUT, None).await;
    let dir = temp();
    let (leech, id) = s.leecher(dir.path(), SeedingPolicy::KeepSeeding).await;
    let leech = Arc::new(leech);
    let server = StreamServer::start().await.unwrap();
    // DHT and trackers are off, so if this went to the network for metadata it would
    // never return: holding the torrent already is the only way it can succeed.
    let stream = PlayableStream::Torrent {
        info_hash: id.to_uppercase(),
        file_index: None,
        trackers: vec![],
    };
    let t = tokio::time::timeout(
        Duration::from_secs(10),
        target(&leech, &server, &stream, Wanted::default()),
    )
    .await
    .expect("went looking for metadata")
    .unwrap();
    let Target::Url(url) = t else {
        panic!("not a url")
    };
    let (status, _, body) = get(&url, Some("bytes=0-1023")).await;
    assert_eq!(
        (status, body.as_slice()),
        (206, &s.bytes("Test.Film.1922.mkv")[..1024])
    );
    let http = PlayableStream::Http {
        url: "https://films.example/a.mp4".into(),
        content_type: None,
        size_bytes: None,
    };
    assert_eq!(
        target(&leech, &server, &http, Wanted::default())
            .await
            .unwrap(),
        Target::Url("https://films.example/a.mp4".into())
    );
}

/// Found in Phase 13 by the advisor's trials: the reported download rate was 8.4 times too
/// low (librqbit's "mbps" is mebibytes per second, read as megabits). The rate the engine
/// reports must match the rate the bytes actually arrive at.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_reported_rate_is_the_rate_bytes_arrive_at() {
    let s = swarm(&[("Test.Film.1922.mkv", 48 * MIB)], Some(4 * MIB as u32)).await;
    let dir = temp();
    let (leech, id) = s.leecher(dir.path(), SeedingPolicy::KeepSeeding).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let a = leech.status(&id).unwrap();
    let t = std::time::Instant::now();
    let mut reported = Vec::new();
    for _ in 0..8 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        reported.push(leech.status(&id).unwrap().download_bps);
    }
    let b = leech.status(&id).unwrap();
    assert!(!b.finished, "too fast to measure");
    let actual = (b.progress_bytes - a.progress_bytes) as f64 / t.elapsed().as_secs_f64();
    let shown = reported.iter().sum::<f64>() / reported.len() as f64;
    println!(
        "bytes arrived at {:.2} MiB/s; the engine reported {:.2} MiB/s",
        actual / MIB as f64,
        shown / MIB as f64
    );
    assert!(
        (shown - actual).abs() <= actual * 0.35,
        "reported {:.2} MiB/s, actual {:.2} MiB/s",
        shown / MIB as f64,
        actual / MIB as f64
    );
}
