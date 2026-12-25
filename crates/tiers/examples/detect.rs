//! Prints what this process may use and the tier it comes to, as the app would see it at launch: run it plain and
//! inside `tools/tier0/launch.py` to see the constrained test configuration take hold (ADR-0061).

fn main() {
    let p = sinephile_tiers::detect();
    println!(
        "memory {} MB, {} physical / {} logical cores, hardware decode {}, tier {:?}",
        p.total_memory_mb, p.physical_cores, p.logical_cores, p.hardware_decode, p.detected_tier
    );
}
