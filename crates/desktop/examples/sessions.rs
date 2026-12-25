//! Phase 21 E2 from outside the app: what Windows' media sessions report (what the volume flyout and Bluetooth remotes
//! read), and with `--toggle`, play or pause sent to sin-e-phile's session the way a media key reaches it. Nothing is
//! typed or clicked on the desktop.
//!
//! `cargo run -p sinephile-desktop --example sessions [-- --toggle]`

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
    let toggle = std::env::args().any(|a| a == "--toggle");
    let sessions = Manager::RequestAsync()?.get()?.GetSessions()?;
    println!("{} media session(s)", sessions.Size()?);
    for i in 0..sessions.Size()? {
        let s = sessions.GetAt(i)?;
        let app = s.SourceAppUserModelId()?.to_string();
        let props = s.TryGetMediaPropertiesAsync()?.get()?;
        let status = s.GetPlaybackInfo()?.PlaybackStatus()?;
        println!(
            "{app}: title {:?}, subtitle {:?}, artwork {}, status {}",
            props.Title()?.to_string(),
            props.Subtitle()?.to_string(),
            props.Thumbnail().is_ok(),
            status.0
        );
        if toggle && app.to_ascii_lowercase().contains("sinephile") {
            println!("  play/pause sent: {}", s.TryTogglePlayPauseAsync()?.get()?);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
