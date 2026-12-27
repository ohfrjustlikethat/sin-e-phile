//! How fast a film is converted for another screen, by what the app itself uses for it (`make.rs`): the time to its first
//! byte, and to the last. Nothing is kept.
//!
//! `cargo run --release -p sinephile-player --example make -- film.mkv [hdr] [seconds to begin at]`

use std::time::Instant;

use sinephile_player::dll_path;
use sinephile_player::make::{make, Recipe, Wrapping};
use tokio::io::AsyncReadExt;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(film) = args.first() else {
        eprintln!("which film?");
        return Ok(());
    };
    for wrapping in [Wrapping::Mp4, Wrapping::Ts] {
        let recipe = Recipe {
            source: film.clone(),
            from: args.iter().find_map(|a| a.parse().ok()).unwrap_or(0.0),
            wrapping,
            audio: None,
            subtitles: None,
            subtitle_delay: 0.0,
            height: 1080,
            hdr: args.iter().any(|a| a == "hdr"),
        };
        let began = Instant::now();
        let mut made = make(&dll_path(), &recipe).await?;
        let mut bytes = vec![0; 1 << 16];
        let (mut first, mut all) = (None, 0);
        loop {
            let n = made.read(&mut bytes).await?;
            if n == 0 {
                break;
            }
            first.get_or_insert_with(|| began.elapsed());
            all += n;
        }
        println!(
            "{wrapping:?}: first byte {:.2} s, the end {:.2} s, {:.1} MB",
            first.unwrap_or_default().as_secs_f64(),
            began.elapsed().as_secs_f64(),
            all as f64 / 1e6
        );
    }
    Ok(())
}
