//! Windows-specific window behavior, through the winit window behind Slint.

pub mod autostart;
pub mod links;
pub mod logging;
pub mod cleanup;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use slint::ComponentHandle;
use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::winit::platform::windows::WindowExtWindows;
use slint::winit_030::winit::window::{ResizeDirection, WindowLevel};
use slint::winit_030::{EventResult, WinitWindowAccessor};

use crate::config::{AlertPosition, AlertScreen};
use crate::ui::{AlertPopup, TrayPopover};

fn clock() -> &'static Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now)
}

/// Milliseconds since start (plus one, so 0 means "never") when the popover was last hidden
/// because it lost focus.
static LAST_FOCUS_HIDE_MS: AtomicU64 = AtomicU64::new(0);

pub fn now_ms() -> u64 {
    clock().elapsed().as_millis() as u64 + 1
}

/// A tray click moves focus away from the popover first, which hides it. Without this guard the
/// following double click would immediately reopen it instead of closing it.
fn just_hidden_by_focus_loss() -> bool {
    let last = LAST_FOCUS_HIDE_MS.load(Ordering::Relaxed);
    last != 0 && now_ms().saturating_sub(last) < Duration::from_millis(500).as_millis() as u64
}

/// The next toggle of the popover shows it, even right after it was hidden.
pub fn forget_focus_loss() {
    LAST_FOCUS_HIDE_MS.store(0, Ordering::Relaxed);
}

/// Bring the window to the front and give it the focus. Works when it is hidden, minimized or
/// behind other windows: `show` alone does nothing for a window that is already visible.
pub fn show_and_focus(window: &slint::Window) {
    if let Some(f) = ON_WINDOW_SHOWN.with(|h| h.borrow().clone()) {
        f();
    }
    if let Err(err) = window.show() {
        tracing::error!("cannot show window: {err}");
        return;
    }
    window.with_winit_window(|w| {
        if w.is_minimized() == Some(true) {
            w.set_minimized(false);
        }
        // Windows may refuse to move a window to the front for a process that is not in the
        // foreground; a short stay on top raises it anyway. `focus_window` then takes the focus.
        w.set_window_level(WindowLevel::AlwaysOnTop);
        w.set_window_level(WindowLevel::Normal);
        w.focus_window();
    });
}

/// Always on top, no taskbar button, hides when it loses focus.
pub fn setup_popover(popover: &TrayPopover) {
    let window = popover.window();
    window.on_winit_window_event(|win, event| {
        if let WindowEvent::Focused(false) = event {
            LAST_FOCUS_HIDE_MS.store(now_ms(), Ordering::Relaxed);
            let _ = win.hide();
        }
        EventResult::Propagate
    });
}

/// The Settings window keeps the system title bar (so Windows draws the buttons, the snap-layouts
/// flyout and the rounded corners) and tints it to match the app. Needs Windows 11; on older
/// versions the bar keeps the system colors.
pub fn setup_frame_theme(s: &crate::ui::SettingsWindow) {
    // The real window exists once the first event arrives.
    let weak = s.as_weak();
    s.window().on_winit_window_event(move |win, event| {
        if let (WindowEvent::Focused(_) | WindowEvent::Resized(_), Some(s)) = (event, weak.upgrade()) {
            frame_theme::apply(win, s.get_dark_now());
        }
        EventResult::Propagate
    });
    let weak = s.as_weak();
    s.on_dark_changed(move |dark| {
        if let Some(s) = weak.upgrade() {
            frame_theme::apply(s.window(), dark);
        }
    });
}

mod frame_theme {
    use slint::winit_030::winit::platform::windows::WindowExtWindows;
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::winit_030::WinitWindowAccessor;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;

    thread_local! {
        /// The icons on the window now: window, dark, size in the title bar, scale.
        static ICON: std::cell::Cell<Option<(usize, bool, usize, u32)>> = const { std::cell::Cell::new(None) };
    }

    /// COLORREF (0x00BBGGRR) from "#rrggbb" digits.
    const fn rgb(r: u32, g: u32, b: u32) -> u32 {
        r | (g << 8) | (b << 16)
    }

    /// Title bar colors of the app: (background, text, border).
    const fn colors(dark: bool) -> (u32, u32, u32) {
        if dark {
            (rgb(0x0c, 0x11, 0x1d), rgb(0xee, 0xf1, 0xf7), rgb(0x2e, 0x38, 0x4c))
        } else {
            (rgb(0x3d, 0x4f, 0xc4), rgb(0xff, 0xff, 0xff), rgb(0xff, 0xff, 0xff))
        }
    }

    pub fn apply(win: &slint::Window, dark: bool) {
        let Some(hwnd) = win
            .with_winit_window(|w| match w.window_handle().ok()?.as_raw() {
                RawWindowHandle::Win32(h) => Some(h.hwnd.get() as HWND),
                _ => None,
            })
            .flatten()
        else {
            return;
        };
        let (bg, text, border) = colors(dark);
        let set = |attr: u32, value: u32| {
            // SAFETY: `hwnd` is the live window of this thread and `value` outlives the call.
            unsafe { DwmSetWindowAttribute(hwnd, attr, std::ptr::from_ref(&value).cast(), 4) };
        };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark));
        set(DWMWA_CAPTION_COLOR, bg);
        set(DWMWA_TEXT_COLOR, text);
        set(DWMWA_BORDER_COLOR, border);
        // This runs at every step of a resize: draw the icon again only when it changes.
        let drawn = (hwnd as usize, dark, crate::ui::tray::tray_size(), win.scale_factor().to_bits());
        if ICON.replace(Some(drawn)) == Some(drawn) {
            return;
        }
        let (px, size) = crate::ui::tray::title_icon(!dark);
        if let Ok(icon) = slint::winit_030::winit::window::Icon::from_rgba(px, size as u32, size as u32) {
            win.with_winit_window(|w| w.set_window_icon(Some(icon)));
        }
        // Without its own icon the taskbar stretches the small one of the title bar.
        let (px, size) = crate::ui::tray::taskbar_icon(win.scale_factor());
        if let Ok(icon) = slint::winit_030::winit::window::Icon::from_rgba(px, size as u32, size as u32) {
            win.with_winit_window(|w| w.set_taskbar_icon(Some(icon)));
        }
    }
}

/// Start a native resize drag from an edge or corner of the popover (0 N, 1 S, 2 E, 3 W, 4 NE,
/// 5 NW, 6 SE, 7 SW). The mouse button must be down, which it is when the zone reports a press.
pub fn start_resize(window: &slint::Window, dir: i32) {
    let direction = match dir {
        0 => ResizeDirection::North,
        1 => ResizeDirection::South,
        2 => ResizeDirection::East,
        3 => ResizeDirection::West,
        4 => ResizeDirection::NorthEast,
        5 => ResizeDirection::NorthWest,
        6 => ResizeDirection::SouthEast,
        _ => ResizeDirection::SouthWest,
    };
    window.with_winit_window(|w| {
        if let Err(err) = w.drag_resize_window(direction) {
            tracing::warn!("cannot start resizing: {err}");
        }
    });
}

/// Is the user in a full-screen app, a presentation, or otherwise marked as busy?
pub fn fullscreen_busy() -> bool {
    use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
    let mut state = 0;
    // SAFETY: `state` is a valid out pointer for the duration of the call.
    let hr = unsafe { SHQueryUserNotificationState(&mut state) };
    hr >= 0 && is_busy_state(state)
}

/// Is the PC locked (Win+L, or the lock screen after a pause)? False when Windows cannot tell.
pub fn session_locked() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::{WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION};
    let mut buffer: *mut u16 = std::ptr::null_mut();
    let mut bytes = 0u32;
    // SAFETY: both out pointers are valid for the duration of the call.
    let ok = unsafe { WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buffer, &mut bytes) };
    if ok == 0 || buffer.is_null() {
        return false;
    }
    let mut locked = false;
    if bytes as usize >= std::mem::size_of::<WTSINFOEXW>() {
        // SAFETY: Windows filled the buffer with a WTSINFOEXW (the size was checked above).
        let info = unsafe { buffer.cast::<WTSINFOEXW>().read_unaligned() };
        if info.Level == 1 {
            // SAFETY: level 1 says that this is the union's valid (and only) member.
            locked = is_locked_flag(unsafe { info.Data.WTSInfoExLevel1.SessionFlags });
        }
    }
    // SAFETY: the buffer came from WTSQuerySessionInformationW and is not used after this.
    unsafe { WTSFreeMemory(buffer.cast()) };
    locked
}

/// WTS_SESSIONSTATE_LOCK is 0, unlocked is 1 and unknown is -1.
fn is_locked_flag(flags: i32) -> bool {
    flags as u32 == windows_sys::Win32::System::RemoteDesktop::WTS_SESSIONSTATE_LOCK
}

/// Has Windows animations turned off (Settings > Accessibility > Visual effects)? Then Outatime starts
/// with "Reduce animations" on; false when the setting cannot be read.
pub fn system_reduces_motion() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
    let mut on: i32 = 1;
    // SAFETY: `on` is a BOOL-sized out value that lives through the call.
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
    ok != 0 && on == 0
}

/// QUNS_BUSY (2), QUNS_RUNNING_D3D_FULL_SCREEN (3) and QUNS_PRESENTATION_MODE (4).
fn is_busy_state(state: i32) -> bool {
    matches!(state, 2..=4)
}

/// One monitor, in physical pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorInfo {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// The part of the monitor not covered by the taskbar: x, y, width, height.
    pub work: (i32, i32, u32, u32),
    pub primary: bool,
    /// Display scale in percent (100, 125, 150 ...).
    pub scale_pct: u32,
}

impl MonitorInfo {
    /// "1 · 3440x1440", with "primary" appended for the main one. `n` counts from 1.
    pub fn label(&self, n: usize) -> String {
        format!("{n} · {}x{}{}", self.width, self.height, if self.primary { crate::t!(" · primary") } else { String::new() })
    }
}

/// All monitors, primary first, then left to right. Empty until the window exists.
pub fn monitors(window: &slint::Window) -> Vec<MonitorInfo> {
    window
        .with_winit_window(|w| {
            let primary = w.primary_monitor().map(|m| m.name());
            let mut list: Vec<MonitorInfo> = w
                .available_monitors()
                .map(|m| {
                    let (p, s) = (m.position(), m.size());
                    let name = m.name().unwrap_or_default();
                    MonitorInfo { work: work_area(p.x, p.y, s.width, s.height), primary: primary.as_ref().is_some_and(|pn| pn.as_deref() == Some(name.as_str())), name, x: p.x, y: p.y, width: s.width, height: s.height, scale_pct: (m.scale_factor() * 100.0).round() as u32 }
                })
                .collect();
            list.sort_by_key(|m| (!m.primary, m.x, m.y));
            list
        })
        .unwrap_or_default()
}

/// The monitor's work area (without the taskbar); the whole monitor when Windows does not say.
fn work_area(x: i32, y: i32, w: u32, h: u32) -> (i32, i32, u32, u32) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    // SAFETY: plain Win32 queries on a stack struct whose size field is set.
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: x + (w / 2) as i32, y: y + (h / 2) as i32 }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut info) != 0 {
            let r = info.rcWork;
            if r.right > r.left && r.bottom > r.top {
                return (r.left, r.top, (r.right - r.left) as u32, (r.bottom - r.top) as u32);
            }
        }
    }
    (x, y, w, h)
}

/// Which monitors get a popup; a chosen monitor that is
/// not plugged in falls back to the primary one. The list is primary first, so index 0 is it.
pub fn targets(mode: AlertScreen, chosen: &str, monitors: &[MonitorInfo]) -> Vec<usize> {
    if monitors.is_empty() {
        return Vec::new();
    }
    match mode {
        AlertScreen::All => (0..monitors.len()).collect(),
        AlertScreen::Choose => vec![monitors.iter().position(|m| m.name == chosen).unwrap_or(0)],
        AlertScreen::Primary => vec![0],
    }
}

/// Gap between a corner popup and the edges of the work area, in logical pixels.
const CORNER_MARGIN: f64 = 24.0;

/// Top-left corner of a `width` x `height` (physical pixels) window placed at `pos` in the work
/// area of `m`. `scale` converts the corner margin to physical pixels.
pub fn position_in(m: &MonitorInfo, pos: AlertPosition, width: u32, height: u32, scale: f64) -> (i32, i32) {
    let (wx, wy, ww, wh) = m.work;
    let margin = (CORNER_MARGIN * scale).round() as i32;
    let (w, h) = (width as i32, height as i32);
    let (left, right) = (wx + margin, wx + ww as i32 - w - margin);
    let (top, bottom) = (wy + margin, wy + wh as i32 - h - margin);
    match pos {
        AlertPosition::Center => (wx + (ww as i32 - w) / 2, wy + (wh as i32 - h) / 2),
        AlertPosition::TopLeft => (left, top),
        AlertPosition::TopRight => (right, top),
        AlertPosition::BottomLeft => (left, bottom),
        AlertPosition::BottomRight => (right, bottom),
    }
}

/// Size of the alert popup at scale `zoom`, in logical pixels.
pub const POPUP_SIZE: (f32, f32) = (470.0, 392.0);

/// Move the alert popup to `pos` on `m`, sized for `zoom`. The size is computed rather than read
/// from the window, which keeps its old size until Windows applies the new monitor's scale.
pub fn place_on(window: &slint::Window, m: &MonitorInfo, pos: AlertPosition, zoom: f32) {
    let scale = f64::from(m.scale_pct) / 100.0;
    let (w, h) = ((f64::from(POPUP_SIZE.0 * zoom) * scale).round() as u32, (f64::from(POPUP_SIZE.1 * zoom) * scale).round() as u32);
    let (x, y) = position_in(m, pos, w, h, scale);
    window.set_position(slint::PhysicalPosition::new(x, y));
}

/// Show the alert on top of everything and report the monitors. Placement is up to the caller,
/// because a popup that is already visible keeps its place.
pub fn show_alert(popup: &AlertPopup) -> Vec<MonitorInfo> {
    let window = popup.window();
    if let Err(err) = window.show() {
        tracing::error!("cannot show alert: {err}");
        return Vec::new();
    }
    window.with_winit_window(|w| {
        w.set_window_level(WindowLevel::AlwaysOnTop);
        w.set_skip_taskbar(true);
    });
    monitors(window)
}

/// Show the support note near the tray icon without taking focus from what the user is doing.
pub fn show_toast(window: &slint::Window, icon: Option<(f64, f64, f64, f64)>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};
    // SAFETY: plain queries of the foreground window handle.
    let before = unsafe { GetForegroundWindow() };
    if let Err(err) = window.show() {
        tracing::error!("cannot show the support note: {err}");
        return;
    }
    window.with_winit_window(|w| {
        w.set_window_level(WindowLevel::AlwaysOnTop);
        w.set_skip_taskbar(true);
        no_activate(w);
    });
    match icon {
        Some(_) => place_popover(window, icon, None),
        None => {
            // No tray position yet: the bottom right corner of the main screen.
            if let Some(m) = monitors(window).first() {
                let (wx, wy, ww, wh) = m.work;
                let size = window.size();
                let x = wx + ww as i32 - size.width as i32 - 16;
                let y = wy + wh as i32 - size.height as i32 - 16;
                window.set_position(slint::PhysicalPosition::new(x, y));
            }
        }
    }
    // Showing a window activates it; give the focus straight back.
    // SAFETY: `before` is a handle returned by the system a moment ago, or null (skipped).
    unsafe {
        if !before.is_null() && GetForegroundWindow() != before {
            SetForegroundWindow(before);
        }
    }
}

/// Mark the window as one that is never activated by a click and has no taskbar button.
fn no_activate(w: &slint::winit_030::winit::window::Window) {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW};
    let Ok(handle) = w.window_handle() else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    let hwnd = h.hwnd.get() as HWND;
    // SAFETY: `hwnd` is the live window of this thread; only its extended style bits change.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize);
    }
}

/// Is the mouse pointer over this window?
pub fn cursor_over(window: &slint::Window) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: `p` is a valid out pointer for the duration of the call.
    if unsafe { GetCursorPos(&mut p) } == 0 {
        return false;
    }
    let (pos, size) = (window.position(), window.size());
    p.x >= pos.x && p.x < pos.x + size.width as i32 && p.y >= pos.y && p.y < pos.y + size.height as i32
}

thread_local! {
    /// Redraws the popover from the data; run just before it is shown.
    static ON_POPOVER_SHOWN: std::cell::RefCell<Option<std::rc::Rc<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    static ON_WINDOW_SHOWN: std::cell::RefCell<Option<std::rc::Rc<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

/// Called right before a window is shown in front, to bring what it shows up to date.
pub fn on_window_shown(f: impl Fn() + 'static) {
    ON_WINDOW_SHOWN.with(|h| *h.borrow_mut() = Some(std::rc::Rc::new(f)));
}

/// While hidden the popover is not redrawn; `f` brings it up to date when it is about to appear.
pub fn on_popover_shown(f: impl Fn() + 'static) {
    ON_POPOVER_SHOWN.with(|h| *h.borrow_mut() = Some(std::rc::Rc::new(f)));
}

/// Show the popover next to the tray icon (above it for a bottom taskbar, below for a top one).
pub fn toggle_popover(popover: &TrayPopover, icon: Option<(f64, f64, f64, f64)>) {
    let window = popover.window();
    if window.is_visible() {
        let _ = window.hide();
        return;
    }
    if just_hidden_by_focus_loss() {
        return;
    }
    popover.set_revealed(false);
    let refresh = ON_POPOVER_SHOWN.with(|h| h.borrow().clone());
    if let Some(refresh) = refresh {
        refresh();
    }
    show_and_focus(window);
    window.with_winit_window(|w| {
        w.set_window_level(WindowLevel::AlwaysOnTop);
        w.set_skip_taskbar(true);
    });
    place_popover(window, icon, None);
}

/// Put the (visible) popover next to the tray icon, above it for a bottom taskbar. `size` is the
/// size in physical pixels the window is about to have, when it was just resized and the window
/// does not report it yet.
pub fn place_popover(window: &slint::Window, icon: Option<(f64, f64, f64, f64)>, size: Option<(f64, f64)>) {
    // Keep the popover on the monitor that holds the tray icon (the icon may sit near a corner,
    // or on a second screen), and never larger than that monitor.
    let probe = icon.map(|(ix, iy, iw, ih)| (ix + iw / 2.0, iy + ih / 2.0));
    let bounds = window
        .with_winit_window(|w| {
            let monitors: Vec<MonitorBounds> =
                w.available_monitors().map(|m| (m.position().x as f64, m.position().y as f64, m.size().width as f64, m.size().height as f64)).collect();
            let primary = w.primary_monitor().map(|m| (m.position().x as f64, m.position().y as f64, m.size().width as f64, m.size().height as f64));
            pick_monitor(&monitors, probe, primary)
        })
        .flatten();
    let (mut width, mut height) = size.unwrap_or_else(|| (window.size().width as f64, window.size().height as f64));
    if let Some((_, _, mw, mh)) = bounds {
        let (fit_w, fit_h) = (width.min(mw - 2.0 * EDGE_MARGIN).max(1.0), height.min(mh - 2.0 * EDGE_MARGIN).max(1.0));
        if (fit_w, fit_h) != (width, height) {
            window.set_size(slint::PhysicalSize::new(fit_w as u32, fit_h as u32));
            (width, height) = (fit_w, fit_h);
        }
    }
    let (x, y) = by_icon(icon, width, height, bounds);
    window.set_position(slint::PhysicalPosition::new(x as i32, y as i32));
}

/// Where a window of this size goes: above the icon, or below it when there is no room, and
/// always inside the monitor.
fn by_icon(icon: Option<(f64, f64, f64, f64)>, width: f64, height: f64, bounds: Option<MonitorBounds>) -> (f64, f64) {
    let (x, y) = match icon {
        Some((ix, iy, iw, ih)) => {
            let x = (ix + iw / 2.0 - width / 2.0).max(8.0);
            let above = iy - height - 12.0;
            let y = if above >= 0.0 { above } else { iy + ih + 12.0 };
            (x, y)
        }
        None => (100.0, 100.0),
    };
    bounds.map(|b| clamp_to(x, y, width, height, b)).unwrap_or((x, y))
}

/// Put a window of this logical size next to the tray icon before it is shown, so it never
/// appears in the wrong place first. The scale is the one of the monitor with the icon, which the
/// window itself only learns once it is there.
pub fn place_by_icon(window: &slint::Window, (width, height): (f32, f32), icon: (f64, f64, f64, f64)) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    let centre = POINT { x: (icon.0 + icon.2 / 2.0) as i32, y: (icon.1 + icon.3 / 2.0) as i32 };
    let (mut bounds, mut scale) = (None, f64::from(window.scale_factor()));
    // SAFETY: plain Win32 queries on stack values; the struct has its size field set.
    unsafe {
        let monitor = MonitorFromPoint(centre, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let r = info.rcMonitor;
            bounds = Some((f64::from(r.left), f64::from(r.top), f64::from(r.right - r.left), f64::from(r.bottom - r.top)));
        }
        let (mut dx, mut dy) = (0, 0);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) >= 0 && dx > 0 {
            scale = f64::from(dx) / 96.0;
        }
    }
    let (x, y) = by_icon(Some(icon), f64::from(width) * scale, f64::from(height) * scale, bounds);
    let to = slint::PhysicalPosition::new(x as i32, y as i32);
    if window.position() != to {
        window.set_position(to);
    }
}

/// Show a panel of the tray in front and give it the focus.
pub fn show_panel(window: &slint::Window) {
    if let Err(err) = window.show() {
        tracing::error!("cannot show the tray menu: {err}");
        return;
    }
    window.with_winit_window(|w| w.focus_window());
}

/// Show a window that must not take the focus or any click. Slint shows it only once: winit
/// activates a window every time it shows it again, so [`hide_passive`] and later calls go straight
/// to Windows.
pub fn show_passive(window: &slint::Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE;
    if window.is_visible() {
        set_shown(window, SW_SHOWNOACTIVATE);
        window.request_redraw();
        return;
    }
    window.with_winit_window(|w| {
        if let Err(err) = w.set_cursor_hittest(false) {
            tracing::warn!("the hover card may catch clicks: {err}");
        }
        no_activate(w);
    });
    if let Err(err) = window.show() {
        tracing::error!("cannot show the hover card: {err}");
    }
    window.with_winit_window(no_activate); // winit writes its own styles when it shows a window
}

/// Take a window of [`show_passive`] off the screen.
pub fn hide_passive(window: &slint::Window) {
    set_shown(window, windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE);
}

fn set_shown(window: &slint::Window, how: windows_sys::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD) {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    window.with_winit_window(|w| {
        let Ok(handle) = w.window_handle() else { return };
        let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
        // SAFETY: the live window of this thread.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(h.hwnd.get() as windows_sys::Win32::Foundation::HWND, how) };
    });
}

/// Is a screen reader running? It reads the native menu and tooltip, not the ones the app draws.
pub fn screen_reader_running() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETSCREENREADER};
    let mut on: i32 = 0;
    // SAFETY: `on` is a BOOL-sized out value that lives through the call.
    let ok = unsafe { SystemParametersInfoW(SPI_GETSCREENREADER, 0, (&mut on as *mut i32).cast(), 0) };
    ok != 0 && on != 0
}

/// Where the mouse pointer is, in physical pixels.
pub fn pointer() -> Option<(f64, f64)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: `p` is a valid out pointer for the duration of the call.
    (unsafe { GetCursorPos(&mut p) } != 0).then(|| (f64::from(p.x), f64::from(p.y)))
}

/// (x, y, width, height) of a monitor in physical pixels.
type MonitorBounds = (f64, f64, f64, f64);

/// The monitor that contains `point`, else the primary one, else the first.
fn pick_monitor(monitors: &[MonitorBounds], point: Option<(f64, f64)>, primary: Option<MonitorBounds>) -> Option<MonitorBounds> {
    point
        .and_then(|(px, py)| monitors.iter().copied().find(|&(mx, my, mw, mh)| px >= mx && px < mx + mw && py >= my && py < my + mh))
        .or(primary)
        .or_else(|| monitors.first().copied())
}

const EDGE_MARGIN: f64 = 8.0;

/// Move a `width` x `height` window at (x, y) so it lies inside the monitor, with a small margin.
fn clamp_to(x: f64, y: f64, width: f64, height: f64, (mx, my, mw, mh): MonitorBounds) -> (f64, f64) {
    let max_x = (mx + mw - width - EDGE_MARGIN).max(mx + EDGE_MARGIN);
    let max_y = (my + mh - height - EDGE_MARGIN).max(my + EDGE_MARGIN);
    (x.clamp(mx + EDGE_MARGIN, max_x), y.clamp(my + EDGE_MARGIN, max_y))
}

/// A 1920x1080 screen at `x`, for tests.
#[cfg(test)]
pub(crate) fn test_monitor(name: &str, x: i32, primary: bool) -> MonitorInfo {
    MonitorInfo { name: name.into(), x, y: 0, width: 1920, height: 1080, work: (x, 0, 1920, 1040), primary, scale_pct: 100 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::test_monitor as mon;

    #[test]
    fn the_tray_menu_stays_next_to_the_icon_and_on_its_monitor() {
        let screen = Some((0.0, 0.0, 1920.0, 1080.0));
        let place = |x: f64, y: f64| by_icon(Some((x, y, 24.0, 24.0)), 296.0, 308.0, screen);
        let inside = |(x, y): (f64, f64)| x >= 0.0 && y >= 0.0 && x + 296.0 <= 1920.0 && y + 308.0 <= 1080.0;
        // Taskbar at the bottom: above the icon and centred on it.
        assert_eq!(place(1600.0, 1044.0), (1464.0, 724.0));
        // At the top: below it.
        assert_eq!(place(1600.0, 12.0), (1464.0, 48.0));
        // Left, right, and the corner.
        assert!(inside(place(12.0, 900.0)) && inside(place(1884.0, 900.0)) && inside(place(1896.0, 1056.0)));
        // A second screen on the left has negative coordinates.
        let (x, y) = by_icon(Some((-200.0, 1044.0, 24.0, 24.0)), 296.0, 308.0, Some((-1920.0, 0.0, 1920.0, 1080.0)));
        assert!(x + 296.0 <= 0.0 && y == 724.0, "{x} {y}");
    }

    #[test]
    fn busy_states() {
        // 1 = not present, 5 = accepts notifications, 6 = quiet time, 7 = app
        assert_eq!([1, 2, 3, 4, 5, 6, 7].map(is_busy_state), [false, true, true, true, false, false, false]);
    }

    #[test]
    fn only_the_lock_flag_counts_as_locked() {
        // 0 = locked, 1 = unlocked, -1 = unknown
        assert_eq!([0, 1, -1].map(is_locked_flag), [true, false, false]);
    }

    #[test]
    fn target_monitors_by_mode() {
        let list = [mon("A", 0, true), mon("B", 1920, false), mon("C", -1920, false)];
        assert_eq!(targets(AlertScreen::Primary, "", &list), [0]);
        assert_eq!(targets(AlertScreen::All, "", &list), [0, 1, 2]);
        assert_eq!(targets(AlertScreen::Choose, "B", &list), [1]);
        assert_eq!(targets(AlertScreen::Choose, "gone", &list), [0], "unplugged monitor: primary");
        assert!(targets(AlertScreen::All, "", &[]).is_empty());
    }

    #[test]
    fn popup_goes_to_the_chosen_place_in_the_work_area() {
        let m = mon("B", 1920, false); // work area 1920..3840 x 0..1040
        assert_eq!(position_in(&m, AlertPosition::Center, 440, 336, 1.0), (1920 + 740, 352));
        assert_eq!(position_in(&m, AlertPosition::TopLeft, 440, 336, 1.0), (1920 + 24, 24));
        assert_eq!(position_in(&m, AlertPosition::BottomRight, 440, 336, 1.0), (3840 - 440 - 24, 1040 - 336 - 24));
        assert_eq!(position_in(&mon("C", -1920, false), AlertPosition::TopRight, 440, 336, 1.0), (-440 - 24, 24));
    }

    #[test]
    fn monitor_labels() {
        assert_eq!(mon("A", 0, true).label(1), "1 · 1920x1080 · primary");
        assert_eq!(mon("B", 0, false).label(2), "2 · 1920x1080");
    }

    const LEFT: MonitorBounds = (0.0, 0.0, 1920.0, 1080.0);
    const RIGHT: MonitorBounds = (1920.0, 0.0, 2560.0, 1440.0);

    #[test]
    fn stays_put_when_it_fits() {
        assert_eq!(clamp_to(1000.0, 400.0, 380.0, 600.0, LEFT), (1000.0, 400.0));
    }

    #[test]
    fn pulled_back_from_the_right_and_bottom_edges() {
        assert_eq!(clamp_to(1900.0, 900.0, 380.0, 600.0, LEFT), (1920.0 - 380.0 - 8.0, 1080.0 - 600.0 - 8.0));
    }

    #[test]
    fn pulled_in_from_the_left_and_top_edges() {
        assert_eq!(clamp_to(-50.0, -20.0, 380.0, 600.0, LEFT), (8.0, 8.0));
    }

    #[test]
    fn second_monitor_with_offset_origin() {
        assert_eq!(clamp_to(1900.0, 100.0, 380.0, 600.0, RIGHT), (1928.0, 100.0), "left edge of the right monitor");
    }

    #[test]
    fn picks_the_monitor_under_the_icon() {
        let all = [LEFT, RIGHT];
        assert_eq!(pick_monitor(&all, Some((2500.0, 1400.0)), Some(LEFT)), Some(RIGHT));
        assert_eq!(pick_monitor(&all, Some((9999.0, 5.0)), Some(LEFT)), Some(LEFT), "off screen: primary");
        assert_eq!(pick_monitor(&all, None, None), Some(LEFT));
    }
}

/// A second launch asks the running instance to show Settings through a named event.
#[cfg(windows)]
mod wake {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CreateEventW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE};

    /// Per user session, so another user's copy of the app is not disturbed.
    fn name() -> Vec<u16> {
        "Local\\Outatime.App.ShowSettings\0".encode_utf16().collect()
    }

    /// In the running instance: calls `on_wake` (on a helper thread) each time a second launch asks.
    pub fn listen(on_wake: impl Fn() + Send + 'static) {
        // SAFETY: plain Win32 calls; the handle lives as long as the thread and the process.
        let handle = unsafe { CreateEventW(std::ptr::null(), 0, 0, name().as_ptr()) } as usize;
        if handle == 0 {
            tracing::warn!("cannot create the wake-up event");
            return;
        }
        std::thread::spawn(move || loop {
            // SAFETY: `handle` is a valid event handle owned by this thread.
            if unsafe { WaitForSingleObject(handle as _, INFINITE) } != 0 {
                return;
            }
            on_wake();
        });
    }

    /// In the second launch: wake the running instance. False when there is none to wake.
    pub fn notify() -> bool {
        // SAFETY: the handle is closed before returning.
        unsafe {
            let handle = OpenEventW(EVENT_MODIFY_STATE, 0, name().as_ptr());
            if handle.is_null() {
                return false;
            }
            let ok = SetEvent(handle) != 0;
            CloseHandle(handle);
            ok
        }
    }
}

#[cfg(not(windows))]
mod wake {
    pub fn listen(_: impl Fn() + Send + 'static) {}
    pub fn notify() -> bool {
        false
    }
}

pub use wake::{listen as listen_for_second_launch, notify as wake_running_instance};
