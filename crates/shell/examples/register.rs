//! Register every switch for the app at the given path and leave it registered, as the person would from Settings:
//! the installer round trip (Phase 21 E1) then checks that the uninstaller's `--unregister-shell` takes it all back.
//!
//! `cargo run -p sinephile-shell --example register -- "<path to sin-e-phile.exe>"`

use sinephile_shell::{
    current_thumbnailer, register, thumbnail_manifest, user_manifest, Choices, Root, VIDEO_TYPES,
};

fn main() {
    let Some(exe) = std::env::args().nth(1) else {
        eprintln!("register: give the path of the installed sin-e-phile.exe");
        std::process::exit(2);
    };
    let all = Choices {
        menu: true,
        open_with: true,
        links: true,
        start_with_windows: true,
        thumbnails: true,
    };
    // The extension beside the installed exe, its index in the install's data folder, and the providers there now.
    let dir = std::path::Path::new(&exe)
        .parent()
        .expect("the exe's folder");
    let dll = dir
        .join("sinephile_shell_ext.dll")
        .to_string_lossy()
        .into_owned();
    let index = dir
        .join("data")
        .join("shell")
        .join("thumbnails.tsv")
        .to_string_lossy()
        .into_owned();
    let chain: Vec<(String, String)> = VIDEO_TYPES
        .iter()
        .filter_map(|ext| current_thumbnailer(ext).map(|c| (ext.to_string(), c)))
        .collect();
    let mut manifest = user_manifest(&exe, all);
    manifest.extend(thumbnail_manifest(&dll, &index, &chain));
    let report = register(&Root::user(), &manifest, &exe).expect("register");
    println!(
        "registered for {exe}: {} values written, kept {:?}",
        report.written, report.kept
    );
}
