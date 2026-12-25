//! Register every switch for the app at the given path and leave it registered, as the person would from Settings:
//! the installer round trip (Phase 21 E1) then checks that the uninstaller's `--unregister-shell` takes it all back.
//!
//! `cargo run -p sinephile-shell --example register -- "<path to sin-e-phile.exe>"`

use sinephile_shell::{register, user_manifest, Choices, Root};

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
    };
    let report = register(&Root::user(), &user_manifest(&exe, all), &exe).expect("register");
    println!(
        "registered for {exe}: {} values written, kept {:?}",
        report.written, report.kept
    );
}
