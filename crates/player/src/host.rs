//! The native window libmpv draws into — ADR-0020 and ADR-0021, from Spike A.
//!
//! A child window of the app's main window, above the WebView. Windows cannot composite
//! HTML over a native child, so the player's chrome is shown through **holes**: the
//! child's window region is its full rectangle minus each chrome panel's silhouette, so
//! the page beneath shows (and receives clicks) exactly where a panel is.
//!
//! The rules Spike A measured, kept here:
//!
//! - **The hole and the panel are the same shape.** A rounded panel needs a rounded
//!   hole (`CreateRoundRectRgn`); any part of a hole the panel does not paint shows the
//!   desktop through the transparent window.
//! - **No flicker** needs both a NULL class background brush and swallowing
//!   `WM_ERASEBKGND`, plus `SetWindowRgn(redraw = false)`. Without them Windows erases
//!   newly exposed area before mpv repaints it.
//! - On pause the window is **hidden**, and the page shows a still frame instead, so the
//!   pause overlay can dim and blur with ordinary HTML (ADR-0021).
//! - **The mouse over the picture reaches this window, not mpv's.** Measured in the real
//!   app on 2026-11-17: `WindowFromPoint` over the playing picture is `SinephileVideoHost`,
//!   and a real click logged nothing from mpv's input section (the headless test had only
//!   injected the key into mpv). So this window reports presses and movement itself
//!   (`on_pointer`), which is how a click on the film pauses it.

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, HRGN, RGN_DIFF,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowThreadProcessId,
    IsChild, LoadCursorW, PostMessageW, RegisterClassW, SetCursor, SetWindowPos, ShowWindow,
    WindowFromPoint, HTCLIENT, HWND_TOP, IDC_ARROW, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNA,
    WINDOW_EX_STYLE, WM_APP, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_SETCURSOR, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Who hears about the mouse over the picture: `"click"` for each press of the left button
/// (the page decides what two in quick succession mean), `"move"` at most every
/// [`MOVE_EVERY`], `"wheel-up"` and `"wheel-down"` for each notch of the wheel (Appendix F,
/// I14: the wheel is volume). One player at a time, so one listener for the process.
pub type PointerListener = Arc<dyn Fn(&str) + Send + Sync>;

static POINTER: Mutex<Option<PointerListener>> = Mutex::new(None);
static MOVES: Mutex<MoveFilter> = Mutex::new(MoveFilter::new());
/// The pointer is hidden over the picture while the player's bars are (Phase 16).
static CURSOR_HIDDEN: AtomicBool = AtomicBool::new(false);
/// Posted to the host when the pointer is hidden or shown, so a still pointer changes at once.
const WM_CURSOR_CHANGED: u32 = WM_APP + 1;

/// Movement is reported this often at most: it only wakes the controls, and a report per
/// `WM_MOUSEMOVE` would be a hundred events a second across the IPC bridge.
pub const MOVE_EVERY: Duration = Duration::from_millis(100);

/// Listen to the mouse over the picture (replacing any earlier listener).
pub fn on_pointer(listener: PointerListener) {
    *POINTER.lock().expect("pointer") = Some(listener);
}

fn tell(what: &str) {
    // Cloned out first: the listener may take a while, and must not hold the lock.
    let listener = POINTER.lock().expect("pointer").clone();
    if let Some(l) = listener {
        l(what);
    }
}

/// What one `WM_MOUSEWHEEL` says, a report per notch: its `wParam`'s high word is the
/// distance turned, signed, 120 a notch (a precision wheel sends less, which still counts as one).
pub fn wheel(wparam: usize) -> Vec<&'static str> {
    let delta = i32::from((wparam >> 16) as u16 as i16);
    let notches = (delta.unsigned_abs() as usize).div_ceil(120).clamp(1, 5);
    match delta.signum() {
        1 => vec!["wheel-up"; notches],
        -1 => vec!["wheel-down"; notches],
        _ => Vec::new(),
    }
}

/// Which mouse reports are movements worth telling the page about.
///
/// Windows sends `WM_MOUSEMOVE` when the pointer moves, and also when the window under a
/// **still** pointer changes shape or place. Hiding the player's bars changes this window's
/// shape (its cutouts), so each hide brought a report that woke the bars again: in full
/// screen, with the pointer over the picture, they never hid (Phase 16, the author's
/// report, reproduced in the real window). So a report counts only if the pointer is
/// somewhere new on the screen, and at most every [`MOVE_EVERY`].
#[derive(Debug)]
pub struct MoveFilter {
    /// Where the pointer was last seen, in screen pixels.
    at: Option<(i32, i32)>,
    /// When a movement was last told.
    told: Option<Instant>,
}

impl MoveFilter {
    pub const fn new() -> Self {
        Self {
            at: None,
            told: None,
        }
    }

    /// A report of the pointer at `at` (screen pixels; `None` when it cannot be read) at `now`.
    pub fn moved(&mut self, at: Option<(i32, i32)>, now: Instant) -> bool {
        if let Some(at) = at {
            if self.at == Some(at) {
                return false;
            }
            // Remembered even when not told, so a later report from the same place is not.
            self.at = Some(at);
        }
        let due = self
            .told
            .is_none_or(|t| now.saturating_duration_since(t) >= MOVE_EVERY);
        if due {
            self.told = Some(now);
        }
        due
    }
}

impl Default for MoveFilter {
    fn default() -> Self {
        Self::new()
    }
}

fn cursor_at() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok().map(|()| (p.x, p.y))
}

/// Whether the pointer has really moved since the last report (see [`MoveFilter`]). Also
/// for mpv's own reports, which carry no position.
pub fn pointer_moved() -> bool {
    MOVES
        .lock()
        .expect("moves")
        .moved(cursor_at(), Instant::now())
}

/// The pointer is over this window or a window inside it (mpv's).
fn pointer_over(hwnd: HWND) -> bool {
    let Some((x, y)) = cursor_at() else {
        return false;
    };
    let under = unsafe { WindowFromPoint(POINT { x, y }) };
    under == hwnd || unsafe { IsChild(hwnd, under) }.as_bool()
}

fn apply_cursor() {
    unsafe {
        if CURSOR_HIDDEN.load(Ordering::SeqCst) {
            SetCursor(None);
        } else if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
            SetCursor(Some(arrow));
        }
    }
}

/// A chrome panel's silhouette, in physical pixels relative to the host's top-left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Cutout {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Corner radius; 0 is square. Must match the panel's CSS radius (ADR-0020).
    pub radius: i32,
}

pub struct VideoHost {
    hwnd: HWND,
    width: i32,
    height: i32,
}

// SAFETY: the HWND is only an identifier here. SetWindowPos, SetWindowRgn and ShowWindow
// may be called from any thread: Windows forwards them to the thread that owns the
// window, which `new` guarantees is the UI thread, so they are answered. DestroyWindow
// only works from the owning thread; from any other it fails harmlessly, and the window
// goes when its parent does.
unsafe impl Send for VideoHost {}
unsafe impl Sync for VideoHost {}

const CLASS: windows::core::PCWSTR = w!("SinephileVideoHost");

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // Claim it was erased; mpv paints every pixel itself.
        WM_ERASEBKGND => return LRESULT(1),
        WM_LBUTTONDOWN => {
            tell("click");
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if pointer_moved() {
                tell("move");
            }
            return LRESULT(0);
        }
        // Windows sends the wheel to the window under the pointer (its default since Windows 10).
        WM_MOUSEWHEEL => {
            for what in wheel(wp.0) {
                tell(what);
            }
            return LRESULT(0);
        }
        // Windows asks which pointer to show whenever it moves over the window.
        WM_SETCURSOR if (lp.0 & 0xFFFF) as u32 == HTCLIENT => {
            apply_cursor();
            return LRESULT(1);
        }
        WM_CURSOR_CHANGED => {
            if pointer_over(hwnd) {
                apply_cursor();
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

impl VideoHost {
    /// Create the host as a child of `parent` (the app window's HWND as an integer),
    /// hidden until `show`.
    ///
    /// **Must run on the thread that owns `parent`** — the UI thread. A window belongs
    /// to the thread that creates it, and Windows sends a child synchronous messages
    /// whenever its parent moves, paints or is printed. Created on a thread that never
    /// pumps messages (an async command's worker), nothing answers them and the whole
    /// app window hangs, grey. So any other thread gets an error, not a window.
    pub fn new(parent: isize) -> Result<Self, String> {
        unsafe {
            let owner = GetWindowThreadProcessId(HWND(parent as *mut _), None);
            if owner == 0 {
                return Err("the parent is not a window".into());
            }
            if owner != GetCurrentThreadId() {
                return Err(
                    "the video window must be created on the thread that owns the app window"
                        .into(),
                );
            }
            let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: CLASS,
                // hbrBackground left NULL on purpose (see the module note).
                ..Default::default()
            };
            // Registering twice fails harmlessly with "class already exists".
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                CLASS,
                w!(""),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                Some(HWND(parent as *mut _)),
                None,
                Some(instance.into()),
                None,
            )
            .map_err(|e| format!("could not create the video window: {e}"))?;
            Ok(Self {
                hwnd,
                width: 1,
                height: 1,
            })
        }
    }

    /// The value libmpv's `wid` option takes.
    pub fn wid(&self) -> i64 {
        self.hwnd.0 as i64
    }

    /// Place the host, in physical pixels within the parent's client area, on top of
    /// the WebView.
    pub fn set_bounds(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.width = width.max(1);
        self.height = height.max(1);
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOP),
                x,
                y,
                self.width,
                self.height,
                SWP_NOACTIVATE,
            );
        }
    }

    /// Cut the chrome's silhouettes out of the video, so the page shows through them.
    /// An empty list restores the full rectangle.
    pub fn set_cutouts(&self, cutouts: &[Cutout]) -> Result<(), String> {
        unsafe {
            let region = region(self.width, self.height, cutouts)?;
            // The system owns the region after this call, success or not.
            if SetWindowRgn(self.hwnd, Some(region), false) == 0 {
                return Err("SetWindowRgn failed".into());
            }
        }
        Ok(())
    }

    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNA);
        }
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    /// Hide the pointer over the picture, or show it again: with the player's bars, after
    /// three seconds without movement (Phase 16). Windows only asks for the pointer when it
    /// moves, so a still pointer is changed now, on the window's own thread.
    pub fn set_cursor_hidden(&self, hidden: bool) {
        CURSOR_HIDDEN.store(hidden, Ordering::SeqCst);
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_CURSOR_CHANGED, WPARAM(0), LPARAM(0));
        }
    }

    /// The raw handle, for tests and diagnostics.
    pub fn hwnd(&self) -> isize {
        self.hwnd.0 as isize
    }
}

impl Drop for VideoHost {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Where the page wants the video, in CSS pixels within the window's client area, with
/// `scale` the page's `devicePixelRatio`. Cutouts are in the same space as the stage.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    /// `(x, y, width, height, radius)` of each chrome panel, in CSS pixels.
    pub cutouts: Vec<(f64, f64, f64, f64, f64)>,
}

impl Placement {
    /// The host's bounds `(x, y, width, height)` in physical pixels, and the holes
    /// relative to the host's own top-left.
    ///
    /// Each EDGE is rounded, and a size is the difference of its two edges (Phase 21, E5): at
    /// a fractional scale (125, 150, 175 %) rounding a position and a size apart can leave a
    /// one-pixel seam between the video and the page, or a hole a pixel off its panel.
    pub fn physical(&self) -> ((i32, i32, i32, i32), Vec<Cutout>) {
        let px = |v: f64| (v * self.scale).round() as i32;
        let (left, top) = (px(self.x), px(self.y));
        let (right, bottom) = (px(self.x + self.width), px(self.y + self.height));
        let bounds = (left, top, right - left, bottom - top);
        let holes = self
            .cutouts
            .iter()
            .map(|&(x, y, width, height, radius)| Cutout {
                x: px(x) - left,
                y: px(y) - top,
                width: px(x + width) - px(x),
                height: px(y + height) - px(y),
                radius: px(radius),
            })
            .collect();
        (bounds, holes)
    }
}

impl VideoHost {
    /// Size and place the host and cut its holes, from the page's request.
    pub fn place(&mut self, p: &Placement) -> Result<(), String> {
        let ((x, y, w, h), holes) = p.physical();
        self.set_bounds(x, y, w, h);
        self.set_cutouts(&holes)
    }
}

/// The window's region: its rectangle minus each cutout. Pure geometry over GDI, kept
/// separate so a test can check it without a window.
pub(crate) unsafe fn region(width: i32, height: i32, cutouts: &[Cutout]) -> Result<HRGN, String> {
    let full = CreateRectRgn(0, 0, width, height);
    for c in cutouts {
        let hole = if c.radius > 0 {
            // CreateRoundRectRgn takes the ellipse's width and height, so 2 × radius.
            CreateRoundRectRgn(
                c.x,
                c.y,
                c.x + c.width + 1,
                c.y + c.height + 1,
                c.radius * 2,
                c.radius * 2,
            )
        } else {
            CreateRectRgn(c.x, c.y, c.x + c.width, c.y + c.height)
        };
        CombineRgn(Some(full), Some(full), Some(hole), RGN_DIFF);
        let _ = DeleteObject(hole.into());
    }
    Ok(full)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_notch_of_the_wheel_is_one_report_up_or_down() {
        // Appendix F, I14. The distance is the high word of wParam, signed; 120 a notch.
        let turned = |delta: i16| (delta as u16 as usize) << 16;
        assert_eq!(wheel(turned(120)), ["wheel-up"]);
        assert_eq!(wheel(turned(-240)), ["wheel-down", "wheel-down"]);
        // A precision wheel's small turn still counts once; a flung one at most five.
        assert_eq!(wheel(turned(30)), ["wheel-up"]);
        assert_eq!(wheel(turned(i16::MIN)).len(), 5);
        assert!(wheel(0).is_empty());
    }
    use windows::Win32::Graphics::Gdi::PtInRegion;
    use windows::Win32::UI::WindowsAndMessaging::WS_OVERLAPPEDWINDOW;

    #[test]
    fn a_cutout_removes_exactly_its_shape() {
        unsafe {
            let r = region(
                800,
                450,
                &[Cutout {
                    x: 100,
                    y: 350,
                    width: 600,
                    height: 60,
                    radius: 0,
                }],
            )
            .unwrap();
            assert!(PtInRegion(r, 50, 50).as_bool(), "video outside the panel");
            assert!(!PtInRegion(r, 400, 380).as_bool(), "the panel is a hole");
            assert!(
                PtInRegion(r, 99, 380).as_bool(),
                "one pixel left of the panel is video"
            );
            assert!(
                !PtInRegion(r, 100, 380).as_bool(),
                "the panel's first pixel is the hole"
            );
            let _ = DeleteObject(r.into());
        }
    }

    /// A top-level window owned by the calling thread, standing in for the app window.
    fn parent_window() -> HWND {
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!(""),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                200,
                200,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        }
    }

    #[test]
    fn a_placement_becomes_physical_pixels_relative_to_the_host() {
        // 150 % scaling: the stage starts 10 CSS px in; a bottom bar 20 px from the stage edge.
        let p = Placement {
            x: 10.0,
            y: 0.0,
            width: 800.0,
            height: 450.0,
            scale: 1.5,
            cutouts: vec![(30.0, 400.0, 760.0, 40.0, 2.0)],
        };
        let (bounds, holes) = p.physical();
        assert_eq!(bounds, (15, 0, 1200, 675));
        assert_eq!(
            holes,
            vec![Cutout {
                x: 30,
                y: 600,
                width: 1140,
                height: 60,
                radius: 3
            }]
        );
    }

    #[test]
    fn at_every_scale_edges_meet_with_no_seam() {
        // Phase 21, E5: 100, 125, 150, 175 and 200 %, with CSS positions that fall between pixels.
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let p = Placement {
                x: 10.3,
                y: 7.7,
                width: 801.5,
                height: 450.25,
                scale,
                cutouts: vec![
                    (30.6, 400.2, 760.4, 40.3, 4.0),
                    (10.3, 7.7, 801.5, 20.1, 0.0),
                ],
            };
            let ((x, y, w, h), holes) = p.physical();
            let edge = |v: f64| (v * scale).round() as i32;
            assert_eq!(
                (x, x + w),
                (edge(10.3), edge(10.3 + 801.5)),
                "{scale}: the host's left and right"
            );
            assert_eq!(
                (y, y + h),
                (edge(7.7), edge(7.7 + 450.25)),
                "{scale}: its top and bottom"
            );
            // A panel's hole sits exactly on the panel's own pixels.
            assert_eq!(x + holes[0].x, edge(30.6), "{scale}");
            assert_eq!(
                x + holes[0].x + holes[0].width,
                edge(30.6 + 760.4),
                "{scale}"
            );
            // A panel along the stage's edge starts at the host's own edge, not a pixel in.
            assert_eq!((holes[1].x, holes[1].y), (0, 0), "{scale}");
            assert_eq!(holes[1].width, w, "{scale}: the full width, no seam");
        }
    }

    #[test]
    fn the_host_is_created_only_on_the_parents_thread() {
        // Created from a worker thread, the host hung the whole app window (Phase 8).
        let parent = parent_window();
        let raw = parent.0 as isize;
        let elsewhere = std::thread::spawn(move || VideoHost::new(raw).err())
            .join()
            .unwrap();
        assert!(
            elsewhere.is_some_and(|e| e.contains("thread that owns")),
            "a worker thread must be refused"
        );
        let here = VideoHost::new(raw).expect("the owning thread may create it");
        drop(here);
        assert!(VideoHost::new(0).is_err(), "no parent, no window");
        unsafe {
            let _ = DestroyWindow(parent);
        }
    }

    #[test]
    fn a_press_on_the_picture_is_reported_and_movement_is_thinned() {
        // Phase 16, measured in the real app: the click lands on this window, not mpv's.
        use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
        let parent = parent_window();
        let host = VideoHost::new(parent.0 as isize).unwrap();
        let heard = Arc::new(Mutex::new(Vec::<String>::new()));
        let h = heard.clone();
        on_pointer(Arc::new(move |what| {
            h.lock().unwrap().push(what.to_string())
        }));
        let send = |msg: u32| unsafe {
            SendMessageW(host.hwnd, msg, Some(WPARAM(0)), Some(LPARAM(0)));
        };
        let still = cursor_at();
        send(WM_LBUTTONDOWN);
        send(WM_MOUSEMOVE);
        send(WM_LBUTTONDOWN); // a second press: the page decides it is a double click
                              // Reports with the pointer where it was: what hiding the bars sends (MoveFilter).
        std::thread::sleep(MOVE_EVERY);
        send(WM_MOUSEMOVE);
        std::thread::sleep(MOVE_EVERY);
        send(WM_MOUSEMOVE);
        let heard = heard.lock().unwrap().clone();
        assert_eq!(heard.iter().filter(|w| *w == "click").count(), 2);
        // Unless the person running the tests moved the mouse meanwhile, a still pointer is
        // told once at most, however often Windows reports it.
        if still.is_some() && cursor_at() == still {
            assert!(
                heard.iter().filter(|w| *w == "move").count() <= 1,
                "{heard:?}"
            );
        }
        drop(host);
        unsafe {
            let _ = DestroyWindow(parent);
        }
    }

    #[test]
    fn a_still_pointer_is_not_a_movement() {
        // Phase 16: hiding the bars made Windows report the pointer where it already was,
        // which woke the bars again; in full screen they never hid.
        let t = Instant::now();
        let mut f = MoveFilter::new();
        assert!(
            f.moved(Some((100, 100)), t),
            "the first report is a movement"
        );
        assert!(
            !f.moved(Some((100, 100)), t + MOVE_EVERY * 3),
            "the same place again is not"
        );
        assert!(
            !f.moved(Some((140, 90)), t + MOVE_EVERY / 2),
            "a real move, too soon after the last"
        );
        assert!(
            !f.moved(Some((140, 90)), t + MOVE_EVERY * 4),
            "where that move ended is not new"
        );
        assert!(
            f.moved(Some((150, 90)), t + MOVE_EVERY * 5),
            "a real move, in time"
        );
        // When the position cannot be read, only time decides.
        assert!(f.moved(None, t + MOVE_EVERY * 7));
        assert!(!f.moved(None, t + MOVE_EVERY * 7));
    }

    #[test]
    fn a_rounded_panel_leaves_its_corners_as_video() {
        // ADR-0020: a square hole under a rounded panel shows the desktop at the corners.
        unsafe {
            let r = region(
                800,
                450,
                &[Cutout {
                    x: 100,
                    y: 300,
                    width: 600,
                    height: 100,
                    radius: 12,
                }],
            )
            .unwrap();
            assert!(
                PtInRegion(r, 101, 301).as_bool(),
                "the very corner is outside the rounded hole"
            );
            assert!(
                !PtInRegion(r, 112, 312).as_bool(),
                "inside the curve is the hole"
            );
            assert!(
                !PtInRegion(r, 400, 301).as_bool(),
                "the straight top edge is the hole"
            );
            let _ = DeleteObject(r.into());
        }
    }
}
