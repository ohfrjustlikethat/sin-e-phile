//! The Windows desktop around the player (Phase 21, 21.2): what decides the display stays awake (I18), what the media
//! keys' flyout shows, the taskbar's one progress bar for downloads, and the jump list's entries. Each decision is a
//! pure function here, tested; the Windows calls that carry it out are in [`win`].

pub mod awake;
pub mod glyphs;
pub mod held;
pub mod jump;
pub mod media;
pub mod progress;
pub mod toast;
#[cfg(windows)]
pub mod win;
