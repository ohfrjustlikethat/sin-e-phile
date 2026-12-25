//! Phase 21 E1 on the real hive: snapshot every path the manifest touches in this account's HKCU, register everything,
//! take it back, snapshot again, and compare. Refuses to run when the app is registered here already, so a real
//! registration is never disturbed. Explorer is not notified: nothing visible changes for the second it takes.
//!
//! `cargo run -p sinephile-shell --example roundtrip`

use sinephile_shell::{
    reg, register, thumbnail_manifest, unregister, user_manifest, Choices, Hive, Root, RECORD_KEY,
    VIDEO_TYPES,
};

fn snapshot() -> Vec<String> {
    let mut paths: Vec<String> = vec![
        r"Software\Classes\sin-e-phile.video".into(),
        r"Software\Classes\sin-e-phile.magnet".into(),
        r"Software\Classes\magnet".into(),
        r"Software\RegisteredApplications".into(),
        r"Software\Microsoft\Windows\CurrentVersion\Run".into(),
        r"Software\sin-e-phile".into(),
        r"Software\Classes\SystemFileAssociations".into(),
        r"Software\Classes\CLSID\{3D48F63F-D5BD-4C28-B6AF-E2D07B51D7A9}".into(),
    ];
    for ext in VIDEO_TYPES {
        paths.push(format!(r"Software\Classes\{ext}"));
    }
    let mut out = Vec::new();
    for p in paths {
        out.push(format!(
            "== {p} (exists: {})",
            reg::exists(Hive::CurrentUser, &p).unwrap()
        ));
        out.extend(reg::subtree(Hive::CurrentUser, &p).unwrap());
    }
    out
}

fn main() {
    if reg::exists(Hive::CurrentUser, RECORD_KEY).unwrap() {
        eprintln!("roundtrip: sin-e-phile is registered on this account already; not touching it");
        std::process::exit(2);
    }
    let exe = r"C:\sin-e-phile-roundtrip\sin-e-phile.exe";
    let all = Choices {
        menu: true,
        open_with: true,
        links: true,
        start_with_windows: true,
        thumbnails: true,
    };
    let before = snapshot();
    let mut manifest = user_manifest(exe, all);
    manifest.extend(thumbnail_manifest(
        r"C:\sin-e-phile-roundtrip\sinephile_shell_ext.dll",
        r"C:\sin-e-phile-roundtrip\data\shell\thumbnails.tsv",
        &[],
    ));
    let report = register(&Root::user(), &manifest, exe).expect("register");
    let during = snapshot();
    let added = during.iter().filter(|l| !before.contains(l)).count();
    let removed = unregister(&Root::user()).expect("unregister");
    let after = snapshot();
    println!("before: {} lines over the touched paths", before.len());
    println!(
        "registered: {} values written, kept (another app's): {:?}",
        report.written, report.kept
    );
    println!("while registered: {added} lines more");
    println!("taken back: {removed} keys and values");
    if after == before {
        println!(
            "after removal: identical to before ({} lines). E1 holds on this hive.",
            after.len()
        );
    } else {
        for l in after.iter().filter(|l| !before.contains(l)) {
            println!("LEFT: {l}");
        }
        for l in before.iter().filter(|l| !after.contains(l)) {
            println!("LOST: {l}");
        }
        std::process::exit(1);
    }
}
