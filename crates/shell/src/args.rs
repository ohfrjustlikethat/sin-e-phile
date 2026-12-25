//! What a launch asks for: the arguments Explorer's verbs, a clicked link or Windows' Run key give the exe (ADR-0060).
//! A second launch forwards these to the running window; the first acts on them itself.

use std::path::PathBuf;

use crate::VIDEO_TYPES;

/// One launch's request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    /// "Play in sin-e-phile", or a video file opened with the app.
    Play(PathBuf),
    /// "Add to library" on a video file.
    AddToLibrary(PathBuf),
    /// A `magnet:` link clicked anywhere (Phase 21 E3).
    OpenLink(String),
    /// A jump list entry in Continue watching: that title's page, to resume it (Phase 21, 21.2).
    Resume(i64),
    /// The jump list's quick actions.
    Search,
    Surprise,
    Downloads,
    /// Started with Windows: open minimised.
    Minimized,
    /// The uninstaller's request: take back every registration, then exit.
    UnregisterShell,
    /// An ordinary start.
    Normal,
}

/// Whether the launch asks to start in TV mode (`--tv`, Appendix F, I63), whatever else it asks.
pub fn wants_tv(args: &[String]) -> bool {
    args.iter().any(|a| a == "--tv")
}

fn is_video(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    VIDEO_TYPES.iter().any(|ext| lower.ends_with(ext))
}

/// What `args` (without the program's own path) ask for. Anything not understood is an ordinary start: a crafted
/// link or argument never reaches further than that.
pub fn parse(args: &[String]) -> Launch {
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .filter(|v| !v.trim().is_empty())
    };
    if let Some(path) = value("--play") {
        return Launch::Play(PathBuf::from(path));
    }
    if let Some(path) = value("--add-to-library") {
        return Launch::AddToLibrary(PathBuf::from(path));
    }
    if let Some(link) = value("--open-link") {
        return if link
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("magnet:?"))
        {
            Launch::OpenLink(link.clone())
        } else {
            Launch::Normal
        };
    }
    if let Some(id) = value("--resume")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|id| *id > 0)
    {
        return Launch::Resume(id);
    }
    for (flag, launch) in [
        ("--search", Launch::Search),
        ("--surprise", Launch::Surprise),
        ("--downloads", Launch::Downloads),
    ] {
        if args.iter().any(|a| a == flag) {
            return launch;
        }
    }
    if args.iter().any(|a| a == "--unregister-shell") {
        return Launch::UnregisterShell;
    }
    if args.iter().any(|a| a == "--minimized") {
        return Launch::Minimized;
    }
    match args {
        [only] if is_video(only) => Launch::Play(PathBuf::from(only)),
        _ => Launch::Normal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Launch {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn each_verb_and_link_is_understood() {
        assert_eq!(
            p(&["--play", r"D:\Films\Ordet (1955).mkv"]),
            Launch::Play(r"D:\Films\Ordet (1955).mkv".into())
        );
        assert_eq!(
            p(&["--add-to-library", r"D:\Films\Tabu.mp4"]),
            Launch::AddToLibrary(r"D:\Films\Tabu.mp4".into())
        );
        assert_eq!(
            p(&["--open-link", "magnet:?dn=a-test-download"]),
            Launch::OpenLink("magnet:?dn=a-test-download".into())
        );
        assert_eq!(
            p(&["--open-link", "MAGNET:?dn=x"]),
            Launch::OpenLink("MAGNET:?dn=x".into())
        );
        assert_eq!(p(&["--resume", "42"]), Launch::Resume(42));
        assert_eq!(p(&["--search"]), Launch::Search);
        assert_eq!(p(&["--surprise"]), Launch::Surprise);
        assert_eq!(p(&["--downloads"]), Launch::Downloads);
        assert_eq!(p(&["--minimized"]), Launch::Minimized);
        assert_eq!(p(&["--unregister-shell"]), Launch::UnregisterShell);
        assert_eq!(
            p(&[r"D:\Films\Vampyr.WEBM"]),
            Launch::Play(r"D:\Films\Vampyr.WEBM".into())
        );
        assert_eq!(p(&[]), Launch::Normal);
    }

    #[test]
    fn tv_mode_is_asked_for_beside_anything_else() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(wants_tv(&a(&["--tv"])));
        assert!(wants_tv(&a(&["--minimized", "--tv"])));
        assert!(!wants_tv(&a(&["--play", "D:/tv.mkv"])));
        assert_eq!(
            parse(&a(&["--tv"])),
            Launch::Normal,
            "TV mode is not a request for the window to act on"
        );
    }

    #[test]
    fn anything_else_is_an_ordinary_start() {
        assert_eq!(p(&["--open-link", "https://example.com/x"]), Launch::Normal);
        assert_eq!(p(&["--open-link", "magnet"]), Launch::Normal);
        assert_eq!(p(&["--play"]), Launch::Normal);
        assert_eq!(p(&["--play", "  "]), Launch::Normal);
        assert_eq!(p(&[r"C:\Windows\notepad.exe"]), Launch::Normal);
        assert_eq!(p(&["--unknown", "value"]), Launch::Normal);
        assert_eq!(p(&["--resume", "abc"]), Launch::Normal);
        assert_eq!(p(&["--resume", "-3"]), Launch::Normal);
    }
}
