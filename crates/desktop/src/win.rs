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
    PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired,
    PowerSetRequest, POWER_REQUEST_TYPE,
};
use windows::Win32::System::Threading::{
    CancelWaitableTimer, CreateWaitableTimerW, SetWaitableTimer,
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

use crate::media::Display;

/// winnt.h's POWER_REQUEST_CONTEXT_VERSION (the windows crate keeps it in SystemServices, not worth a feature).
const POWER_REQUEST_CONTEXT_VERSION: u32 = 0;

/// A power request, set or not: what `powercfg /requests` lists, under DISPLAY or SYSTEM.
pub struct KeepAwake {
    handle: HANDLE,
    what: POWER_REQUEST_TYPE,
    set: bool,
}

// SAFETY: a power request handle may be set and cleared from any thread.
unsafe impl Send for KeepAwake {}

impl KeepAwake {
    /// Keeps the display on while set.
    pub fn display() -> Result<KeepAwake> {
        Self::new("Playing a film", PowerRequestDisplayRequired)
    }

    /// Keeps the PC from going to sleep while set, with the display off if it is.
    pub fn system() -> Result<KeepAwake> {
        Self::new("Recording a channel", PowerRequestSystemRequired)
    }

    fn new(why: &str, what: POWER_REQUEST_TYPE) -> Result<KeepAwake> {
        let mut reason: Vec<u16> = why.encode_utf16().chain(Some(0)).collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(reason.as_mut_ptr()),
            },
        };
        // SAFETY: `context` and the string it points at live through the call; Windows copies the reason.
        let handle = unsafe { PowerCreateRequest(&context) }?;
        Ok(KeepAwake {
            handle,
            what,
            set: false,
        })
    }

    /// Set (`true`), or left to Windows' own timeout (`false`); repeated calls are free.
    pub fn keep_awake(&mut self, awake: bool) -> Result<()> {
        if awake == self.set {
            return Ok(());
        }
        // SAFETY: the handle came from PowerCreateRequest and is still open.
        unsafe {
            if awake {
                PowerSetRequest(self.handle, self.what)?;
            } else {
                PowerClearRequest(self.handle, self.what)?;
            }
        }
        self.set = awake;
        Ok(())
    }

    pub fn is_set(&self) -> bool {
        self.set
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        let _ = self.keep_awake(false);
        // SAFETY: closed once.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

/// Wakes a sleeping PC at a moment (`powercfg /waketimers` lists it), where its power plan allows that.
pub struct Alarm(HANDLE);

// SAFETY: a timer's handle may be set and cancelled from any thread.
unsafe impl Send for Alarm {}

impl Alarm {
    pub fn new() -> Result<Alarm> {
        // SAFETY: no attributes and no name: the timer is this process's own.
        Ok(Alarm(unsafe { CreateWaitableTimerW(None, false, None) }?))
    }

    /// At `at`, in seconds since 1970, in place of what was set before; none for no moment.
    pub fn set(&self, at: Option<i64>) -> Result<()> {
        // SAFETY: the handle came from CreateWaitableTimerW and is still open, and `due` lives through the call.
        unsafe {
            let Some(at) = at else {
                return CancelWaitableTimer(self.0);
            };
            // Windows counts in tenths of a microsecond since 1601.
            let due = (at + 11_644_473_600) * 10_000_000;
            SetWaitableTimer(self.0, &due, 0, None, None, true)
        }
    }
}

impl Drop for Alarm {
    fn drop(&mut self) {
        // SAFETY: closed once.
        let _ = unsafe { CloseHandle(self.0) };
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

/// The taskbar button: its progress bar for downloads and its thumbnail toolbar (back ten seconds, play or pause,
/// forward ten seconds). ITaskbarList3 belongs to the window's thread, so everything here runs on the main thread:
/// [`taskbar::install`] subclasses the window, the buttons are added when Windows says the taskbar button exists
/// (`TaskbarButtonCreated`, again after Explorer restarts), and [`taskbar::progress`] and [`taskbar::playing`] are
/// called through the main thread's queue.
pub mod taskbar {
    use std::cell::RefCell;
    use std::sync::OnceLock;

    use windows::core::{w, Result};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, TBPF_ERROR,
        TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, THBF_ENABLED, THBF_HIDDEN,
        THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, RegisterWindowMessageW, HICON, ICONINFO, WM_COMMAND,
    };

    use super::Status;
    use crate::glyphs::{pixels, Glyph};
    use crate::progress::Bar;

    /// The toolbar's buttons, as `on_click` receives them.
    pub const BACK: u32 = 1;
    pub const PLAY_PAUSE: u32 = 2;
    pub const FORWARD: u32 = 3;
    const SIZE: u32 = 32;

    struct Taskbar {
        list: ITaskbarList3,
        hwnd: HWND,
        play: HICON,
        pause: HICON,
        back: HICON,
        forward: HICON,
    }

    thread_local! {
        static TASKBAR: RefCell<Option<Taskbar>> = const { RefCell::new(None) };
        /// What was asked before the taskbar button existed, applied once it does.
        static WANTED: RefCell<(Option<Bar>, Option<Status>)> = const { RefCell::new((None, None)) };
    }
    static ON_CLICK: OnceLock<Box<dyn Fn(u32) + Send + Sync>> = OnceLock::new();
    static CREATED: OnceLock<u32> = OnceLock::new();

    fn icon(glyph: Glyph) -> Result<HICON> {
        let px = pixels(glyph, SIZE);
        let mask = vec![0u8; (SIZE * SIZE / 8) as usize];
        // SAFETY: both buffers hold SIZE x SIZE pixels at their depth; the bitmaps are copied into the icon and freed.
        unsafe {
            let colour = CreateBitmap(SIZE as i32, SIZE as i32, 1, 32, Some(px.as_ptr().cast()));
            let mono = CreateBitmap(SIZE as i32, SIZE as i32, 1, 1, Some(mask.as_ptr().cast()));
            let info = ICONINFO {
                fIcon: true.into(),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mono,
                hbmColor: colour,
            };
            let icon = CreateIconIndirect(&info);
            let _ = DeleteObject(colour.into());
            let _ = DeleteObject(mono.into());
            icon
        }
    }

    fn button(id: u32, icon: HICON, tip: &str, hidden: bool) -> THUMBBUTTON {
        let mut b = THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: id,
            hIcon: icon,
            dwFlags: if hidden {
                THBF_ENABLED | THBF_HIDDEN
            } else {
                THBF_ENABLED
            },
            ..Default::default()
        };
        for (i, c) in tip.encode_utf16().take(259).enumerate() {
            b.szTip[i] = c;
        }
        b
    }

    fn buttons(t: &Taskbar, status: Status) -> [THUMBBUTTON; 3] {
        let hidden = status == Status::Closed;
        let (middle, tip) = match status {
            Status::Playing => (t.pause, "Pause"),
            _ => (t.play, "Play"),
        };
        [
            button(BACK, t.back, "Back 10 seconds", hidden),
            button(PLAY_PAUSE, middle, tip, hidden),
            button(FORWARD, t.forward, "Forward 10 seconds", hidden),
        ]
    }

    /// Subclasses the window `hwnd` (on its own thread), with `on_click` called for each toolbar press.
    pub fn install(hwnd: isize, on_click: impl Fn(u32) + Send + Sync + 'static) -> Result<()> {
        let _ = ON_CLICK.set(Box::new(on_click));
        // SAFETY: a constant string; the message number is the same for every process.
        let _ = CREATED.set(unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) });
        // SAFETY: `hwnd` is the app's own window, on this thread; the subclass lives as long as it does.
        unsafe { SetWindowSubclass(HWND(hwnd as *mut _), Some(subclass), 0x5e1e, 0) }.ok()
    }

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        if CREATED.get() == Some(&msg) {
            let _ = created(hwnd);
        } else if msg == WM_COMMAND && ((wparam.0 >> 16) & 0xffff) as u32 == THBN_CLICKED {
            if let Some(f) = ON_CLICK.get() {
                f((wparam.0 & 0xffff) as u32);
            }
        }
        // SAFETY: every message goes on to the window's own procedure.
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    fn created(hwnd: HWND) -> Result<()> {
        // SAFETY: on the window's thread, where COM is initialised.
        let list: ITaskbarList3 =
            unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }?;
        unsafe { list.HrInit() }?;
        let t = Taskbar {
            list,
            hwnd,
            play: icon(Glyph::Play)?,
            pause: icon(Glyph::Pause)?,
            back: icon(Glyph::Back)?,
            forward: icon(Glyph::Forward)?,
        };
        unsafe {
            t.list
                .ThumbBarAddButtons(hwnd, &buttons(&t, Status::Closed))
        }?;
        TASKBAR.with(|c| *c.borrow_mut() = Some(t));
        let (bar, status) = WANTED.with(|w| *w.borrow());
        if let Some(bar) = bar {
            progress(bar);
        }
        if let Some(status) = status {
            playing(status);
        }
        Ok(())
    }

    /// The downloads' bar (main thread only).
    pub fn progress(bar: Bar) {
        WANTED.with(|w| w.borrow_mut().0 = Some(bar));
        TASKBAR.with(|c| {
            let Some(t) = c.borrow().as_ref().map(|t| (t.list.clone(), t.hwnd)) else {
                return;
            };
            let (list, hwnd) = t;
            const SCALE: u64 = 10_000;
            let value = |f: f64| (f.clamp(0.0, 1.0) * SCALE as f64) as u64;
            // SAFETY: on the window's thread.
            let _ = unsafe {
                match bar {
                    Bar::None => list.SetProgressState(hwnd, TBPF_NOPROGRESS),
                    Bar::Indeterminate => list.SetProgressState(hwnd, TBPF_INDETERMINATE),
                    Bar::Normal(f) | Bar::Paused(f) | Bar::Error(f) => {
                        let state = match bar {
                            Bar::Paused(_) => TBPF_PAUSED,
                            Bar::Error(_) => TBPF_ERROR,
                            _ => TBPF_NORMAL,
                        };
                        list.SetProgressState(hwnd, state)
                            .and_then(|()| list.SetProgressValue(hwnd, value(f), SCALE))
                    }
                }
            };
        });
    }

    /// The toolbar for what plays: shown with play or pause while a film is open, hidden otherwise (main thread only).
    pub fn playing(status: Status) {
        WANTED.with(|w| w.borrow_mut().1 = Some(status));
        TASKBAR.with(|c| {
            if let Some(t) = c.borrow().as_ref() {
                // SAFETY: on the window's thread.
                let _ = unsafe { t.list.ThumbBarUpdateButtons(t.hwnd, &buttons(t, status)) };
            }
        });
    }
}

/// Gives the process the installer's AppUserModelID (`toast::APP_ID`), before any window exists: Windows then shows
/// its notifications and keeps its jump list with a pinned shortcut.
pub fn set_app_id(id: &str) -> Result<()> {
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    // SAFETY: a NUL-terminated string, copied by Windows.
    unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id)) }
}

/// Shows a toast (`toast::xml`) as the app `id`.
pub fn notify(id: &str, xml: &str) -> Result<()> {
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(id))?.Show(&toast)
}

/// A string PROPVARIANT (VT_LPWSTR), its string allocated by COM; freed by `PropVariantClear`.
fn string_value(s: &str) -> Result<windows::Win32::System::Com::StructuredStorage::PROPVARIANT> {
    use windows::Win32::System::Com::CoTaskMemAlloc;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Variant::VT_LPWSTR;
    let wide: Vec<u16> = s.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the allocation holds `wide`, copied in whole; PropVariantClear frees it with CoTaskMemFree.
    unsafe {
        let p = CoTaskMemAlloc(wide.len() * 2) as *mut u16;
        if p.is_null() {
            return Err(windows::core::Error::from(
                windows::Win32::Foundation::E_OUTOFMEMORY,
            ));
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
        let mut value = PROPVARIANT::default();
        (*value.Anonymous.Anonymous).vt = VT_LPWSTR;
        (*value.Anonymous.Anonymous).Anonymous.pwszVal = PWSTR(p);
        Ok(value)
    }
}

fn link(exe: &str, entry: &crate::jump::Entry) -> Result<windows::Win32::UI::Shell::IShellLinkW> {
    use windows::core::Interface;
    use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
    use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let args = entry
        .args
        .iter()
        .map(|a| {
            if a.contains(' ') {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    // SAFETY: COM objects created and used on this thread; strings are copied by the callee.
    unsafe {
        let shell_link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell_link.SetPath(&HSTRING::from(exe))?;
        shell_link.SetArguments(&HSTRING::from(args.as_str()))?;
        shell_link.SetIconLocation(&HSTRING::from(exe), 0)?;
        let store: IPropertyStore = shell_link.cast()?;
        let mut title = string_value(&entry.title)?;
        let set = store.SetValue(&PKEY_Title, &title);
        PropVariantClear(&mut title)?;
        set?;
        store.Commit()?;
        Ok(shell_link)
    }
}

/// The taskbar button's jump list: a "Continue watching" category, then the quick actions as tasks.
pub fn set_jump_list(
    exe: &str,
    watching: &[crate::jump::Entry],
    tasks: &[crate::jump::Entry],
) -> Result<()> {
    use windows::core::Interface;
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::{
        DestinationList, EnumerableObjectCollection, ICustomDestinationList,
    };
    // SAFETY: COM objects created and used on this thread.
    unsafe {
        let list: ICustomDestinationList =
            CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        let mut slots = 0u32;
        let _removed: IObjectArray = list.BeginList(&mut slots)?;
        if !watching.is_empty() {
            let items: IObjectCollection =
                CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
            for entry in watching {
                items.AddObject(&link(exe, entry)?)?;
            }
            list.AppendCategory(
                &HSTRING::from("Continue watching"),
                &items.cast::<IObjectArray>()?,
            )?;
        }
        let actions: IObjectCollection =
            CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
        for entry in tasks {
            actions.AddObject(&link(exe, entry)?)?;
        }
        list.AddUserTasks(&actions.cast::<IObjectArray>()?)?;
        list.CommitList()
    }
}

/// Whether an Xbox controller (any XInput pad) is connected now (Appendix F, I63: start in TV mode). Asked here
/// rather than in the page, which sees a pad only after one of its buttons is pressed.
pub fn controller_connected() -> bool {
    use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    (0..4).any(|slot| {
        let mut state = XINPUT_STATE::default();
        // SAFETY: `state` is a valid out-parameter; ERROR_SUCCESS (0) means a pad is in this slot.
        unsafe { XInputGetState(slot, &mut state) == 0 }
    })
}

/// The person's Pictures folder (Appendix F, I16's screenshots go in a folder inside it).
pub fn pictures_dir() -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    // SAFETY: the path is allocated by the shell and freed here.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok()?;
        let path = p.to_string().ok().map(std::path::PathBuf::from);
        CoTaskMemFree(Some(p.0 as *const _));
        path
    }
}

/// The sound outputs Windows has active now, as (endpoint id, the name Windows shows), Appendix F, I17.
pub fn audio_outputs() -> Result<Vec<(String, String)>> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };
    // SAFETY: COM objects created and released on this thread; strings are copied out and freed.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut out = Vec::new();
        for i in 0..all.GetCount()? {
            let device = all.Item(i)?;
            let id = device.GetId()?;
            let id_text = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0 as *const _));
            let store = device.OpenPropertyStore(STGM_READ)?;
            let mut name = store.GetValue(&PKEY_Device_FriendlyName)?;
            let text = (*name.Anonymous.Anonymous)
                .Anonymous
                .pwszVal
                .to_string()
                .unwrap_or_default();
            let _ = PropVariantClear(&mut name);
            out.push((id_text, text));
        }
        Ok(out)
    }
}

/// Appendix F, I20 (D64): whether another app holds a sound output for itself (exclusive mode). mpv would retry such a
/// device for about 1.3 s before the first frame, then play silently anyway. `endpoint` is a Windows endpoint id, or
/// None for Windows' default output. Asked by opening the device as mpv would, in shared mode, and letting it go: a few
/// milliseconds. `None` when there is no such device to ask (no sound output at all, as on a CI runner).
pub fn audio_busy(endpoint: Option<&str>) -> Option<bool> {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_SHAREMODE_SHARED,
    };
    use windows::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    let busy = |e: &windows::core::Error| e.code() == AUDCLNT_E_DEVICE_IN_USE;
    // SAFETY: COM objects made and released on this thread; the mix format Windows allocates is freed after use.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = match endpoint.map(str::trim).filter(|e| !e.is_empty()) {
            Some(id) => devices.GetDevice(&HSTRING::from(id)).ok()?,
            None => devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?,
        };
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
        let format = match client.GetMixFormat() {
            Ok(f) => f,
            Err(e) if busy(&e) => return Some(true),
            Err(_) => return None,
        };
        // 100 ms, never started: released when `client` drops.
        let opened = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, format, None);
        CoTaskMemFree(Some(format as *const _));
        match opened {
            Ok(()) => Some(false),
            Err(e) if busy(&e) => Some(true),
            Err(_) => None,
        }
    }
}

/// Appendix F, I27: a file the user chose to delete goes to the Recycle Bin, with no dialog, so it can be restored.
/// Where a drive has no Recycle Bin (a network share), Windows asks before deleting for good rather than doing it
/// quietly (`FOF_WANTNUKEWARNING`).
pub fn recycle(path: &std::path::Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
        FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW,
    };
    // A list of paths, each ending in a nul, and the list in a second.
    let mut from: Vec<u16> = path.as_os_str().encode_wide().collect();
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO
            | FOF_NOCONFIRMATION
            | FOF_SILENT
            | FOF_NOERRORUI
            | FOF_WANTNUKEWARNING)
            .0 as u16,
        ..Default::default()
    };
    // SAFETY: `from` outlives the call, double-nul terminated as SHFileOperationW requires.
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 {
        return Err(windows::core::Error::new(
            windows::Win32::Foundation::E_FAIL,
            format!("Windows could not move it to the Recycle Bin (code {code})"),
        ));
    }
    if op.fAnyOperationsAborted.as_bool() {
        return Err(windows::core::Error::new(
            windows::Win32::Foundation::E_ABORT,
            "kept: deleting it for good was declined",
        ));
    }
    Ok(())
}

/// Appendix F, I64: switch on this process's shutdown privilege, which every Windows account holds and a process must
/// enable before asking Windows to sleep or shut down. An error when the account does not hold it.
pub fn enable_privilege(name: windows::core::PCWSTR) -> Result<()> {
    use windows::Win32::Foundation::{GetLastError, ERROR_NOT_ALL_ASSIGNED, E_ACCESSDENIED, LUID};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    // SAFETY: the token is this process's own, opened and closed here; the structures live across the calls.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )?;
        let mut luid = LUID::default();
        let adjusted = LookupPrivilegeValueW(None, name, &mut luid).and_then(|()| {
            let wanted = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            AdjustTokenPrivileges(token, false, Some(&wanted), 0, None, None)
        });
        // AdjustTokenPrivileges succeeds even when it enabled nothing; the last error says so.
        let not_held = GetLastError() == ERROR_NOT_ALL_ASSIGNED;
        let _ = CloseHandle(token);
        adjusted?;
        if not_held {
            return Err(windows::core::Error::new(
                E_ACCESSDENIED,
                "this Windows account may not do that",
            ));
        }
        Ok(())
    }
}

/// Appendix F, I64: put the PC to sleep (not hibernate), as the pad's system menu asks.
pub fn sleep() -> Result<()> {
    enable_privilege(windows::Win32::Security::SE_SHUTDOWN_NAME)?;
    // SAFETY: no arguments but flags; Windows suspends, and this returns when the PC wakes.
    let slept = unsafe { windows::Win32::System::Power::SetSuspendState(false, false, false) };
    if slept {
        Ok(())
    } else {
        Err(windows::core::Error::from_win32())
    }
}

/// Appendix F, I64: shut the PC down and power it off, as the pad's system menu asks after a confirmation. Other
/// programs are asked to close as for any shutdown.
pub fn shut_down() -> Result<()> {
    use windows::Win32::System::Shutdown::{
        ExitWindowsEx, EWX_POWEROFF, EWX_SHUTDOWN, SHTDN_REASON_FLAG_PLANNED,
        SHTDN_REASON_MAJOR_OTHER,
    };
    enable_privilege(windows::Win32::Security::SE_SHUTDOWN_NAME)?;
    // SAFETY: flags only.
    unsafe {
        ExitWindowsEx(
            EWX_SHUTDOWN | EWX_POWEROFF,
            SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
        )
    }
}

/// Phase 24 (E3): the calling thread's work goes behind everything else on this PC, the player's above all.
pub fn behind_everything() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST,
    };
    // SAFETY: the calling thread's own handle; a refusal leaves it as it was.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
}

/// Phase 22: this process's private working set in MB (Task Manager's "Memory"), for the log's profile of where
/// memory goes as the app starts.
pub fn private_mb() -> f64 {
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS_EX2 {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
        ..Default::default()
    };
    // SAFETY: this process's own counters, into a structure sized for them.
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut c as *mut PROCESS_MEMORY_COUNTERS_EX2).cast::<PROCESS_MEMORY_COUNTERS>(),
            c.cb,
        )
    };
    if ok.is_ok() {
        c.PrivateWorkingSetSize as f64 / 1_048_576.0
    } else {
        0.0
    }
}
