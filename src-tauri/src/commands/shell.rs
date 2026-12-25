//! Windows registration and what a launch asks for (ADR-0060). Wiring only: what is written and how it is taken back
//! is `crates/shell`, tested there.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sinephile_shell::args::{parse, Launch};
use sinephile_shell::{register, status, unregister, user_manifest, Choices, Root};
use specta::Type;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

/// The first launch's request, until the window asks for it; a later launch's comes as a `shell-launch` event.
static PENDING: Mutex<Option<LaunchView>> = Mutex::new(None);
/// Started with Windows: the window opens minimised.
static MINIMIZED: Mutex<bool> = Mutex::new(false);

/// What a launch asks the window to do.
#[derive(Debug, Clone, Serialize, Type)]
pub struct LaunchView {
    /// "play", "add", "link", or from the jump list "resume" (a title id), "search", "surprise", "downloads".
    pub kind: String,
    pub target: String,
}

fn view(launch: Launch) -> Option<LaunchView> {
    let (kind, target) = match launch {
        Launch::Play(p) => ("play", p.to_string_lossy().into_owned()),
        Launch::AddToLibrary(p) => ("add", p.to_string_lossy().into_owned()),
        Launch::OpenLink(l) => ("link", l),
        Launch::Resume(id) => ("resume", id.to_string()),
        Launch::Search => ("search", String::new()),
        Launch::Surprise => ("surprise", String::new()),
        Launch::Downloads => ("downloads", String::new()),
        Launch::Minimized | Launch::UnregisterShell | Launch::Normal => return None,
    };
    Some(LaunchView {
        kind: kind.into(),
        target,
    })
}

fn exe() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Before the app is built: the uninstaller's `--unregister-shell` is done here and the process ends (true); any other
/// request is kept for the window.
pub fn first_launch() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse(&args) {
        Launch::UnregisterShell => {
            match unregister(&Root::user()) {
                Ok(n) => tracing::info!(removed = n, "shell registration taken back"),
                Err(error) => tracing::error!(%error, "could not take back the shell registration"),
            }
            sinephile_shell::notify_explorer();
            true
        }
        Launch::Minimized => {
            *MINIMIZED.lock().expect("minimized") = true;
            false
        }
        other => {
            *PENDING.lock().expect("pending") = view(other);
            false
        }
    }
}

/// Whether the window should open minimised (started with Windows).
pub fn start_minimized() -> bool {
    *MINIMIZED.lock().expect("minimized")
}

/// A second launch (`tauri-plugin-single-instance`): bring the window forward and hand it the request.
pub fn forwarded(app: &AppHandle, argv: Vec<String>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
    if let Some(request) = view(parse(argv.get(1..).unwrap_or_default())) {
        let _ = app.emit("shell-launch", request);
    }
}

/// The first launch's request, once.
#[tauri::command]
#[specta::specta]
pub fn launch_request() -> Option<LaunchView> {
    PENDING.lock().expect("pending").take()
}

/// What the person turned on in Settings, About, Windows.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
pub struct ShellChoices {
    pub menu: bool,
    pub open_with: bool,
    pub links: bool,
    pub start_with_windows: bool,
}

/// What is registered, read back from Windows.
#[derive(Debug, Clone, Serialize, Type)]
pub struct ShellStatusView {
    pub choices: ShellChoices,
    /// The registration points at another copy of the app (a moved portable folder).
    pub other_copy: Option<String>,
    /// `magnet:` links already open another app; this one is a candidate in Windows' default apps.
    pub links_held_elsewhere: bool,
}

fn status_view() -> Result<ShellStatusView, String> {
    let s = status(&Root::user(), &exe()).map_err(|e| e.to_string())?;
    Ok(ShellStatusView {
        choices: ShellChoices {
            menu: s.choices.menu,
            open_with: s.choices.open_with,
            links: s.choices.links,
            start_with_windows: s.choices.start_with_windows,
        },
        other_copy: s.other_copy,
        links_held_elsewhere: s.links_held_elsewhere,
    })
}

#[tauri::command]
#[specta::specta]
pub fn shell_status() -> Result<ShellStatusView, String> {
    status_view()
}

/// Registers exactly `choices` (taking back anything else); all off is Remove from Windows.
#[tauri::command]
#[specta::specta]
pub fn set_shell(choices: ShellChoices) -> Result<ShellStatusView, String> {
    let choices = Choices {
        menu: choices.menu,
        open_with: choices.open_with,
        links: choices.links,
        start_with_windows: choices.start_with_windows,
    };
    let root = Root::user();
    if choices == Choices::default() {
        unregister(&root).map_err(|e| e.to_string())?;
    } else {
        let exe = exe();
        let report =
            register(&root, &user_manifest(&exe, choices), &exe).map_err(|e| e.to_string())?;
        tracing::info!(written = report.written, kept = ?report.kept, "registered with Windows");
    }
    sinephile_shell::notify_explorer();
    status_view()
}

/// Windows' own default-apps page for this app, where the person chooses what it opens (ADR-0060: never taken).
#[tauri::command]
#[specta::specta]
pub fn open_default_apps() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:defaultapps?registeredAppUser=sin-e-phile")
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// A link resolved to something the player opens.
#[derive(Debug, Clone, Serialize, Type)]
pub struct OpenedLinkView {
    pub url: String,
    pub title: String,
}

/// A clicked `magnet:` link (Phase 21 E3): the torrent engine resolves it, chooses the main video file and serves it
/// on the local stream server, as any stream (ADR-0057: only the watched file is fetched).
#[tauri::command]
#[specta::specta]
pub async fn open_link(state: State<'_, AppState>, link: String) -> Result<OpenedLinkView, String> {
    if !matches!(
        parse(&["--open-link".into(), link.clone()]),
        Launch::OpenLink(_)
    ) {
        return Err("that is not a magnet link".into());
    }
    let torrent = state.torrent().await?;
    let prepared = sinephile_torrent::play::prepare(
        &torrent.engine,
        &torrent.server,
        sinephile_torrent::Source::Magnet(link),
        None,
        sinephile_torrent::Wanted::default(),
        sinephile_torrent::AddOptions::default(),
    )
    .await
    .map_err(|e| e.to_string())?;
    let title = std::path::Path::new(&prepared.file.path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "A linked film".into());
    Ok(OpenedLinkView {
        url: prepared.url,
        title,
    })
}
