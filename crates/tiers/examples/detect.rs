//! Prints what this process may use and the tier it comes to, as the app would see it at launch: run it plain and
//! inside `tools/tier0/launch.py` to see the constrained test configuration take hold (ADR-0061).

fn main() {
    for _ in 0..2 {
        let t = std::time::Instant::now();
        let hdr = sinephile_tiers::probe_hdr_display();
        let hdr_ms = t.elapsed().as_millis();
        let t = std::time::Instant::now();
        let codecs = sinephile_tiers::probe_decoders();
        println!(
            "HDR display {hdr} in {hdr_ms} ms; decoders {codecs:?} in {} ms",
            t.elapsed().as_millis()
        );
    }
    let started = std::time::Instant::now();
    let p = sinephile_tiers::detect();
    let ms = started.elapsed().as_millis();
    println!(
        "memory {} MB, {} physical / {} logical cores, hardware decode {}, HDR display {}, tier {:?}; detected in {ms} ms",
        p.total_memory_mb,
        p.physical_cores,
        p.logical_cores,
        p.hardware_decode,
        p.hdr_display,
        p.detected_tier
    );
}
