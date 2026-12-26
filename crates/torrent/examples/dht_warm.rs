//! Appendix F, I52 (D61, D63): does a short session leave a warm DHT routing table for the next start? Starts the
//! engine with DHT on (librqbit's own bootstrap; no torrent is added), keeps it for `seconds`, stops it, and says how
//! many nodes it knew and whether `dht.json` was written; run again on the same folder to see what the next start
//! begins with.
//!
//! `cargo run --release -p sinephile-torrent --example dht_warm -- <folder> <seconds> <save every, seconds>`

use std::time::{Duration, Instant};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let folder = std::path::PathBuf::from(args.get(1).expect("a folder"));
    let seconds: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(15);
    let every: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);
    let mut config = sinephile_torrent::EngineConfig::new(&folder);
    (config.trackers, config.lsd) = (false, false);
    config.dht_saved_every = Duration::from_secs(every);
    let saved = config.session_dir().join("dht.json");
    let before = saved.exists();
    let started = Instant::now();
    let engine = sinephile_torrent::Engine::start(config)
        .await
        .expect("engine");
    let mut seen = Vec::new();
    for at in [0.5f64, 1.0, 2.0, 5.0] {
        let wait = Duration::from_secs_f64(at).saturating_sub(started.elapsed());
        tokio::time::sleep(wait).await;
        seen.push(format!(
            "{at} s: {}",
            engine.health().dht_nodes.unwrap_or(0)
        ));
    }
    tokio::time::sleep(Duration::from_secs(seconds).saturating_sub(started.elapsed())).await;
    let nodes = engine.health().dht_nodes.unwrap_or(0);
    engine.stop().await;
    println!(
        "saved every {every} s; session {seconds} s; dht.json before: {before}; nodes {}; at end {nodes}; dht.json after: {}",
        seen.join(", "),
        saved.exists()
    );
}
