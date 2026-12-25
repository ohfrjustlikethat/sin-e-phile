//! The Windows calls that carry out this crate's decisions: a power request that keeps the display on (I18), the
//! System Media Transport Controls (the media keys, the volume flyout, Bluetooth remotes; Phase 21 E2), and the
//! taskbar button's progress bar.

use windows::core::{factory, Result, HSTRING, PWSTR};
use windows::Foundation::TypedEventHandler;
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows::Storage::Streams::{
    DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Power::{
    PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired, PowerSetRequest,
};
use windows::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::Win32::UI::Shell::{
    ITaskbarList3, TaskbarList, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL,
    TBPF_PAUSED,
};

use crate::media::Display;
use crate::progress::Bar;

/// winnt.h's POWER_REQUEST_CONTEXT_VERSION (the windows crate keeps it in SystemServices, not worth a feature).
const POWER_REQUEST_CONTEXT_VERSION: u32 = 0;

/// A power request that keeps the display on while set (what `powercfg /requests` lists under DISPLAY).
pub struct DisplayRequest {
    handle: HANDLE,
    set: bool,
}

// SAFETY: a power request handle may be set and cleared from any thread.
unsafe impl Send for DisplayRequest {}

impl DisplayRequest {
    pub fn new() -> Result<DisplayRequest> {
        let mut reason: Vec<u16> = "Playing a film".encode_utf16().chain(Some(0)).collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(reason.as_mut_ptr()),
            },
        };
        // SAFETY: `context` and the string it points at live through the call; Windows copies the reason.
        let handle = unsafe { PowerCreateRequest(&context) }?;
        Ok(DisplayRequest { handle, set: false })
    }

    /// Keeps the display on (`true`) or lets it follow Windows' own timeout (`false`); repeated calls are free.
    pub fn keep_awake(&mut self, awake: bool) -> Result<()> {
        if awake == self.set {
            return Ok(());
        }
        // SAFETY: the handle came from PowerCreateRequest and is still open.
        unsafe {
            if awake {
                PowerSetRequest(self.handle, PowerRequestDisplayRequired)?;
            } else {
                PowerClearRequest(self.handle, PowerRequestDisplayRequired)?;
            }
        }
        self.set = awake;
        Ok(())
    }

    pub fn is_set(&self) -> bool {
        self.set
    }
}

impl Drop for DisplayRequest {
    fn drop(&mut self) {
        let _ = self.keep_awake(false);
        // SAFETY: closed once.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

/// A media key or flyout button, as the player understands it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    FastForward,
    Rewind,
}

fn button(b: SystemMediaTransportControlsButton) -> Option<Button> {
    Some(match b {
        SystemMediaTransportControlsButton::Play => Button::Play,
        SystemMediaTransportControlsButton::Pause => Button::Pause,
        SystemMediaTransportControlsButton::Stop => Button::Stop,
        SystemMediaTransportControlsButton::Next => Button::Next,
        SystemMediaTransportControlsButton::Previous => Button::Previous,
        SystemMediaTransportControlsButton::FastForward => Button::FastForward,
        SystemMediaTransportControlsButton::Rewind => Button::Rewind,
        _ => return None,
    })
}

/// Playing, paused, or nothing open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Playing,
    Paused,
    Closed,
}

/// The window's System Media Transport Controls.
pub struct MediaControls {
    controls: SystemMediaTransportControls,
}

// SAFETY: SystemMediaTransportControls is an agile WinRT object.
unsafe impl Send for MediaControls {}
unsafe impl Sync for MediaControls {}

impl MediaControls {
    /// The controls for the window `hwnd`, with `on_button` called (on a Windows thread) for each press.
    pub fn for_window(
        hwnd: isize,
        on_button: impl Fn(Button) + Send + Sync + 'static,
    ) -> Result<MediaControls> {
        let interop =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        // SAFETY: `hwnd` is the app's own top-level window, alive for the process.
        let controls: SystemMediaTransportControls =
            unsafe { interop.GetForWindow(HWND(hwnd as *mut _)) }?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsStopEnabled(true)?;
        controls.SetIsFastForwardEnabled(true)?;
        controls.SetIsRewindEnabled(true)?;
        controls.SetIsNextEnabled(false)?;
        controls.SetIsPreviousEnabled(false)?;
        controls.ButtonPressed(
            &TypedEventHandler::new(
                move |_,
                      args: windows::core::Ref<
                    SystemMediaTransportControlsButtonPressedEventArgs,
                >| {
                    if let Some(args) = args.as_ref() {
                        if let Some(b) = button(args.Button()?) {
                            on_button(b);
                        }
                    }
                    Ok(())
                },
            ),
        )?;
        controls.SetIsEnabled(false)?;
        Ok(MediaControls { controls })
    }

    /// What the flyout shows, and the poster beside it when there is one (its image bytes).
    pub fn show(
        &self,
        display: &Display,
        artwork: Option<&[u8]>,
        next_episode: bool,
    ) -> Result<()> {
        let updater = self.controls.DisplayUpdater()?;
        updater.ClearAll()?;
        updater.SetType(MediaPlaybackType::Video)?;
        let video = updater.VideoProperties()?;
        video.SetTitle(&HSTRING::from(display.title.as_str()))?;
        video.SetSubtitle(&HSTRING::from(display.subtitle.as_str()))?;
        if let Some(bytes) = artwork.filter(|b| !b.is_empty()) {
            let stream = InMemoryRandomAccessStream::new()?;
            let writer = DataWriter::CreateDataWriter(&stream)?;
            writer.WriteBytes(bytes)?;
            writer.StoreAsync()?.get()?;
            writer.FlushAsync()?.get()?;
            writer.DetachStream()?;
            stream.Seek(0)?;
            updater.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
        }
        updater.Update()?;
        self.controls.SetIsNextEnabled(next_episode)?;
        self.controls.SetIsEnabled(true)?;
        Ok(())
    }

    pub fn status(&self, status: Status) -> Result<()> {
        match status {
            Status::Playing => self
                .controls
                .SetPlaybackStatus(MediaPlaybackStatus::Playing),
            Status::Paused => self.controls.SetPlaybackStatus(MediaPlaybackStatus::Paused),
            Status::Closed => {
                self.controls
                    .SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
                self.controls.DisplayUpdater()?.ClearAll()?;
                self.controls.SetIsEnabled(false)
            }
        }
    }
}

/// The taskbar button's progress bar for the window `hwnd`.
pub struct TaskbarProgress {
    list: ITaskbarList3,
    hwnd: HWND,
}

// SAFETY: ITaskbarList3 is used from one thread at a time behind the caller's lock.
unsafe impl Send for TaskbarProgress {}

impl TaskbarProgress {
    pub fn for_window(hwnd: isize) -> Result<TaskbarProgress> {
        // SAFETY: COM is initialised on the calling thread by the caller (Tauri's main thread is).
        let list: ITaskbarList3 =
            unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }?;
        unsafe { list.HrInit() }?;
        Ok(TaskbarProgress {
            list,
            hwnd: HWND(hwnd as *mut _),
        })
    }

    pub fn show(&self, bar: Bar) -> Result<()> {
        const SCALE: u64 = 10_000;
        let value = |f: f64| (f.clamp(0.0, 1.0) * SCALE as f64) as u64;
        // SAFETY: `hwnd` is the app's own window.
        unsafe {
            match bar {
                Bar::None => self.list.SetProgressState(self.hwnd, TBPF_NOPROGRESS),
                Bar::Indeterminate => self.list.SetProgressState(self.hwnd, TBPF_INDETERMINATE),
                Bar::Normal(f) | Bar::Paused(f) | Bar::Error(f) => {
                    let state = match bar {
                        Bar::Paused(_) => TBPF_PAUSED,
                        Bar::Error(_) => TBPF_ERROR,
                        _ => TBPF_NORMAL,
                    };
                    self.list.SetProgressState(self.hwnd, state)?;
                    self.list.SetProgressValue(self.hwnd, value(f), SCALE)
                }
            }
        }
    }
}
