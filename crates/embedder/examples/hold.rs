//! Phase 22: what the query model costs in memory on its own. Loads it, embeds one query, waits, so
//! `python tools/perf/tree_memory.py <pid>` can read the process: `hold <model.onnx> <tokenizer.json> [seconds]`.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let wait = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(15u64);
    println!("pid {} before the model", std::process::id());
    std::thread::sleep(std::time::Duration::from_secs(3));
    let mut model =
        sinephile_embedder::Embedder::pinned(args[1].as_ref(), args[2].as_ref()).expect("model");
    let v = model
        .embed_query("slow science fiction about memory")
        .expect("embed");
    let mut ms: Vec<f64> = (0..50)
        .map(|i| {
            let t = std::time::Instant::now();
            model
                .embed_query(&format!("a film about memory and loss number {i}"))
                .expect("embed");
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    println!(
        "loaded; {} dimensions; query p50 {:.1} ms, p95 {:.1} ms; waiting {wait} s",
        v.len(),
        ms[25],
        ms[47]
    );
    std::thread::sleep(std::time::Duration::from_secs(wait));
}
