//! System tray icon (with the time to the next event), its menu, and the event wiring.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use slint::ComponentHandle;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, Rect, TrayIcon, TrayIconBuilder};

use crate::t;
use crate::alerts::Alerts;
use crate::config::Config;
use crate::ui::live::fmt_span;
use crate::platform;
use crate::alerts::scheduler::CATCHUP_SECS;
use crate::store::Store;
use crate::ui::{SettingsWindow, TrayPopover};

const ID_SHOW: &str = "show";
const ID_SETTINGS: &str = "settings";
const ID_MUTE: &str = "mute";
const ID_PRIVACY: &str = "privacy";
const ID_QUIT: &str = "quit";
/// "Mute alerts" from the tray menu lasts this long.
pub const MUTE_SECS: i64 = 3600;
/// How far ahead the tray looks for the next event.
const LOOKAHEAD_SECS: i64 = 7 * 86_400;
/// How far back to look for a joined meeting that is still running.
const JOINED_LOOKBACK_SECS: i64 = 12 * 3600;

/// Last known position of the tray icon on screen (x, y, width, height), in physical pixels.
/// Used to place the popover when it is opened from the menu.
static LAST_RECT: Mutex<Option<(f64, f64, f64, f64)>> = Mutex::new(None);

pub fn rect_tuple(r: Rect) -> (f64, f64, f64, f64) {
    (r.position.x, r.position.y, r.size.width as f64, r.size.height as f64)
}

pub fn remember(r: Rect) {
    if let Ok(mut last) = LAST_RECT.lock() {
        *last = Some(rect_tuple(r));
    }
}

pub fn last_rect() -> Option<(f64, f64, f64, f64)> {
    LAST_RECT.lock().ok().and_then(|l| *l)
}

/// Is the mouse pointer on the icon, as far as we know where it is?
pub fn pointer_on_icon() -> bool {
    match (last_rect(), platform::pointer()) {
        (Some((x, y, w, h)), Some((px, py))) => (x..x + w).contains(&px) && (y..y + h).contains(&py),
        _ => false,
    }
}

/// The tray icon and the menu item that mutes alerts. Keep both alive for as long as the app runs.
pub struct Tray {
    pub icon: Rc<TrayIcon>,
    pub mute: CheckMenuItem,
    pub privacy: CheckMenuItem,
    /// Whether the native menu and tooltip are in use, instead of the ones the app draws.
    pub native: Rc<std::cell::Cell<bool>>,
    /// Sets the menu texts again, after a language change.
    pub relabel: Rc<dyn Fn()>,
}

pub fn create() -> Result<Tray, String> {
    let menu = Menu::new();
    let show = MenuItem::with_id(ID_SHOW, t!("Show schedule"), true, None);
    let settings = MenuItem::with_id(ID_SETTINGS, t!("Settings"), true, None);
    let mute = CheckMenuItem::with_id(ID_MUTE, t!("Mute alerts for 1 hour"), true, false, None);
    let privacy = CheckMenuItem::with_id(ID_PRIVACY, t!("Privacy mode"), true, false, None);
    let quit = MenuItem::with_id(ID_QUIT, t!("Quit OUTATIME"), true, None);
    menu.append_items(&[&show, &settings, &PredefinedMenuItem::separator(), &mute, &privacy, &PredefinedMenuItem::separator(), &quit])
        .map_err(|e| e.to_string())?;

    let relabel: Rc<dyn Fn()> = {
        let (show, settings, mute, privacy, quit) = (show.clone(), settings.clone(), mute.clone(), privacy.clone(), quit.clone());
        Rc::new(move || {
            show.set_text(t!("Show schedule"));
            settings.set_text(t!("Settings"));
            mute.set_text(t!("Mute alerts for 1 hour"));
            privacy.set_text(t!("Privacy mode"));
            quit.set_text(t!("Quit OUTATIME"));
        })
    };
    let (rgba, size) = idle_icon(tray_size());
    let icon = Icon::from_rgba(rgba, size as u32, size as u32).map_err(|e| e.to_string())?;
    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("OUTATIME")
        .with_icon(icon)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(Tray { icon: Rc::new(icon), mute, privacy, native: Rc::new(std::cell::Cell::new(true)), relabel })
}

// ---- countdown icon ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    /// A meeting the user joined is running (no countdown, nothing to hurry for).
    Joined,
    Normal,
    Soon,
    Urgent,
}

/// What the icon says: up to three glyphs, readable at 16 px.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Countdown {
    pub text: String,
    pub urgency: Urgency,
}

/// Text for an event starting in `secs` ("<1m", "45m", "2h", "3d"). Negative means it just began.
pub fn countdown(secs: i64) -> Countdown {
    let text = if secs <= 0 {
        "!".to_string()
    } else if secs < 60 {
        "<1m".to_string()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    };
    let urgency = if secs <= 120 {
        Urgency::Urgent
    } else if secs <= 600 {
        Urgency::Soon
    } else {
        Urgency::Normal
    };
    Countdown { text, urgency }
}

const CREAM: [u8; 3] = [0xfb, 0xfa, 0xf7];
/// On the yellow icon cream could not be read.
const INK: [u8; 3] = [0x0f, 0x1b, 0x2d];

/// Side in pixels of the icons Windows draws in the tray at the current display scaling: 16 at
/// 100%, 20 at 125%, 24 at 150%, 32 at 200%. The artwork has one drawing per size, so every
/// pixel lands on a screen pixel.
pub fn tray_size() -> usize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
    // SAFETY: plain query with no pointers.
    let n = unsafe { GetSystemMetrics(SM_CXSMICON) };
    usize::try_from(n).unwrap_or(16).clamp(16, 48)
}

/// Sizes of the drawings in assets/tray, smallest first.
const SIZES: [usize; 4] = [16, 20, 24, 32];

/// The PNG of one state at one size: `state` is the file name without `_<size>.png`.
macro_rules! tray_art {
    ($($state:literal),+ $(,)?) => {
        fn art_bytes(state: &str, size: usize) -> Option<&'static [u8]> {
            match (state, size) {
                $(
                    ($state, 16) => Some(include_bytes!(concat!("../../assets/tray/", $state, "_16.png")).as_slice()),
                    ($state, 20) => Some(include_bytes!(concat!("../../assets/tray/", $state, "_20.png")).as_slice()),
                    ($state, 24) => Some(include_bytes!(concat!("../../assets/tray/", $state, "_24.png")).as_slice()),
                    ($state, 32) => Some(include_bytes!(concat!("../../assets/tray/", $state, "_32.png")).as_slice()),
                )+
                _ => None,
            }
        }
    };
}
tray_art!("base-normal", "base-soon", "base-urgent", "now", "joined", "quiet", "muted", "privacy-normal", "privacy-urgent", "idle", "idle-on-blue");

/// RGBA pixels and side of the drawing of `state` that suits a tray of `n` pixels (the next size
/// up when there is no exact one, 32 at most; Windows scales the rest).
fn art(state: &str, n: usize) -> (Vec<u8>, usize) {
    let size = SIZES.iter().copied().find(|&s| s >= n).unwrap_or(32);
    let bytes = art_bytes(state, size).expect("every tray state has a drawing at every size");
    (image::load_from_memory(bytes).expect("embedded tray art is a valid PNG").to_rgba8().into_raw(), size)
}

/// Quiet hours: the grey icon with a moon.
pub fn silenced_icon(n: usize) -> (Vec<u8>, usize) {
    art("quiet", n)
}

/// Alerts muted for a while: the grey icon with a pause sign.
pub fn muted_icon(n: usize) -> (Vec<u8>, usize) {
    art("muted", n)
}

/// Privacy mode: the crossed-out eye, orange when the event is urgent and blue otherwise.
pub fn privacy_icon(n: usize, urgency: Urgency) -> (Vec<u8>, usize) {
    art(if urgency == Urgency::Urgent { "privacy-urgent" } else { "privacy-normal" }, n)
}

/// The app icon, drawn for the tray: shown when there is no upcoming event.
pub fn idle_icon(n: usize) -> (Vec<u8>, usize) {
    art("idle", n)
}

/// The app icon for a title bar. On a blue bar its square is dark, or it could not be told from the
/// bar.
pub fn title_icon(on_blue: bool) -> (Vec<u8>, usize) {
    art(if on_blue { "idle-on-blue" } else { "idle" }, tray_size())
}

/// The app icon for the taskbar, whose icons are 24 px at a scale of 100 %.
pub fn taskbar_icon(scale: f32) -> (Vec<u8>, usize) {
    const DRAWN: [(usize, &[u8]); 6] = [
        (24, include_bytes!("../../assets/icon/icon-24.png")),
        (32, include_bytes!("../../assets/icon/icon-32.png")),
        (40, include_bytes!("../../assets/icon/icon-40.png")),
        (48, include_bytes!("../../assets/icon/icon-48.png")),
        (64, include_bytes!("../../assets/icon/icon-64.png")),
        (128, include_bytes!("../../assets/icon/icon-128.png")),
    ];
    let (size, bytes) = DRAWN.into_iter().find(|&(s, _)| s as f32 >= 24.0 * scale).unwrap_or(DRAWN[5]);
    (image::load_from_memory(bytes).expect("embedded icon is a valid PNG").to_rgba8().into_raw(), size)
}

/// The strokes of a character, like on a calculator: a top, b/c right, d bottom, e/f left, g middle.
fn strokes(c: char) -> &'static str {
    match c {
        '0' => "abcdef",
        '2' => "abged",
        '3' => "abgcd",
        '4' => "fgbc",
        '5' => "afgcd",
        '6' => "afgedc",
        '7' => "abc",
        '8' => "abcdefg",
        '9' => "abcdfg",
        'h' => "fegc",
        'd' => "bcdeg",
        _ => "",
    }
}

/// How the characters are drawn: width, height and stroke in pixels.
#[derive(Clone, Copy)]
struct Pen {
    w: usize,
    h: usize,
    stroke: usize,
    /// Thickness of the horizontal strokes.
    flat: usize,
}

/// The pixels of a character and its width. `plain_one` draws a 1 without the flag.
fn glyph(c: char, pen: Pen, plain_one: bool) -> (Vec<(usize, usize)>, usize) {
    let Pen { w, h, stroke: s, flat } = pen;
    let mut px = Vec::new();
    let mut bar = |x: usize, y: usize, bw: usize, bh: usize| px.extend((0..bh).flat_map(|j| (0..bw).map(move |i| (x + i, y + j))));
    if c == '<' {
        let n = h * 36 / 100;
        for k in 0..=2 * n {
            let x = (k.abs_diff(n) * (w - s) + n / 2) / n;
            bar(x, h / 2 + k - n, s, 1);
        }
        return (px, w);
    }
    if c == '1' {
        let flag = if plain_one { 0 } else { s.min(2) };
        bar(flag, 0, s, h);
        bar(0, s.div_ceil(2), flag, s);
        return (px, s + flag);
    }
    let middle = (h - flat) / 2;
    let on = strokes(c);
    for q in on.chars() {
        match q {
            'a' => bar(0, 0, w, flat),
            'b' => bar(w - s, 0, s, middle + s),
            'c' => bar(w - s, middle, s, h - middle),
            'd' => bar(0, h - flat, w, flat),
            'e' => bar(0, middle, s, h - middle),
            'f' => bar(0, 0, s, middle + s),
            _ => bar(0, middle, w, flat),
        }
    }
    // Corners softened where two strokes meet, so 0, 8 and d do not look like boxes.
    if s > 1 {
        for (x, y, a, b) in [(0, 0, 'a', 'f'), (w - 1, 0, 'a', 'b'), (0, h - 1, 'd', 'e'), (w - 1, h - 1, 'c', 'd')] {
            if on.contains(a) && on.contains(b) {
                px.retain(|&p| p != (x, y));
            }
        }
    }
    (px, w)
}

/// Write `text` over the whole icon, centered. Minutes lose their letter here: a bare number is
/// minutes, hours and days keep "h" and "d".
fn draw_text(px: &mut [u8], size: usize, text: &str, color: [u8; 3]) {
    let chars: Vec<char> = text.strip_suffix('m').unwrap_or(text).chars().collect();
    let long = chars.len() > 2;
    let pen = |w, h, stroke| Pen { w, h, stroke, flat: stroke };
    let (mut pen, gap) = match (size, long) {
        (16, false) => (pen(6, 10, 2), 1),
        (16, true) => (pen(4, 10, 1), 1),
        (20, false) => (pen(7, 12, 2), 2),
        (20, true) => (pen(5, 12, 2), 1),
        (24, false) => (pen(9, 14, 3), 2),
        (24, true) => (pen(6, 14, 2), 1),
        (_, false) => (pen(12, 20, 4), 2),
        (_, true) => (pen(8, 18, 3), 2),
    };
    // Three characters at 16 px: thin upright strokes, unless the first is a 1 and leaves room.
    let tiny = size == 16 && long;
    let one_first = tiny && chars[0] == '1';
    if one_first {
        pen = Pen { w: 5, h: 10, stroke: 2, flat: 2 };
    } else if tiny {
        pen.flat = 2;
    }
    let glyphs: Vec<_> = chars.iter().enumerate().map(|(i, &c)| glyph(c, pen, one_first && i == 0)).collect();
    let width = glyphs.iter().map(|g| g.1).sum::<usize>() + gap * glyphs.len().saturating_sub(1);
    let (mut left, top) = (size.saturating_sub(width).div_ceil(2), (size - pen.h).div_ceil(2));
    for (pixels, w) in glyphs {
        for (x, y) in pixels {
            let i = ((top + y) * size + left + x) * 4;
            px[i..i + 3].copy_from_slice(&color);
            px[i + 3] = 255;
        }
        left += w + gap;
    }
}

/// The icon for a countdown: the exclamation mark once the event has started, else the blue,
/// yellow or orange base with the time left written on it.
pub fn countdown_icon(c: &Countdown, n: usize) -> (Vec<u8>, usize) {
    if c.urgency == Urgency::Joined {
        return art("joined", n);
    }
    if c.text == "!" {
        return art("now", n);
    }
    let base = match c.urgency {
        Urgency::Joined | Urgency::Normal => "base-normal",
        Urgency::Soon => "base-soon",
        Urgency::Urgent => "base-urgent",
    };
    let (mut px, size) = art(base, n);
    draw_text(&mut px, size, &c.text, if c.urgency == Urgency::Soon { INK } else { CREAM });
    (px, size)
}

/// The event the tray talks about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextEvent {
    pub countdown: Countdown,
    pub title: String,
    pub start: i64,
}

/// Everything the icon, the tooltip and the hover card say.
#[derive(Debug, Clone, Default)]
pub struct Status {
    pub next: Option<NextEvent>,
    /// The time left is shown on the icon; without it nothing is said about events.
    pub counting: bool,
    pub muted: bool,
    /// Quiet hours (or a quiet day) silence the alerts without the user muting anything.
    pub quiet_until: Option<String>,
    pub privacy: bool,
    /// The calendar data may be stale, or sign-in is needed.
    pub hint: Option<String>,
}

pub fn status(store: &Mutex<Store>, cfg: &Config, alerts: &Alerts, now: i64) -> Status {
    let accounts = store.lock().ok().and_then(|s| s.accounts().ok()).unwrap_or_default();
    let quiet = crate::alerts::params(cfg).quiet.is_muted(jiff::ZonedDateTime::now().datetime());
    Status {
        next: if cfg.tray_countdown { next_event(store, now, cfg.privacy_mode, cfg) } else { None },
        counting: cfg.tray_countdown,
        muted: alerts.muted_until() > now,
        quiet_until: quiet.then(|| cfg.quiet_to.to_string()),
        privacy: cfg.privacy_mode,
        hint: sync_hint(&accounts, now),
    }
}

/// The tooltip about an event.
fn tip(n: &NextEvent, now: i64) -> String {
    let text = match n.start - now {
        _ if n.countdown.urgency == Urgency::Joined => t!("{} in progress", n.title),
        secs if secs <= 0 => t!("{} started", n.title),
        secs => t!("{} in {}", n.title, fmt_span(secs)),
    };
    format!("OUTATIME\n{text}")
}

/// The next event for the tray: a countdown to the next start, or "!" for five minutes after
/// a start, unless the user already closed, dismissed or joined it. A meeting the user joined
/// shows as in progress until it ends, but a countdown that is close (10 minutes or less) comes
/// first.
pub fn next_event(store: &Mutex<Store>, now: i64, privacy: bool, cfg: &Config) -> Option<NextEvent> {
    use crate::alerts::handled::{self, Outcome};
    let events = store.lock().ok()?.events_between(now - JOINED_LOOKBACK_SECS, now + LOOKAHEAD_SECS).ok()?;
    // Same filters as the alerts: no countdown for an event that will never alert.
    let params = crate::alerts::params(cfg);
    let usable: Vec<_> = events.into_iter().filter(|e| !e.event.all_day && e.event.end > now && !crate::alerts::scheduler::is_filtered(&e.event, &params)).collect();
    let title_of = |e: &crate::model::StoredEvent| if privacy { t!("Next event") } else { e.event.title.clone() };
    let upcoming = usable.iter().find(|e| {
        e.event.start >= now - CATCHUP_SECS && (e.event.start > now || handled::outcome(e).is_none())
    });
    let running = usable.iter().find(|e| e.event.start <= now && handled::outcome(e) == Some(Outcome::Joined));
    let countdown_of = |e: &crate::model::StoredEvent| NextEvent { countdown: countdown(e.event.start - now), title: title_of(e), start: e.event.start };
    match (upcoming, running) {
        (Some(u), Some(_)) if countdown(u.event.start - now).urgency != Urgency::Normal => Some(countdown_of(u)),
        (_, Some(r)) => Some(NextEvent { countdown: Countdown { text: String::new(), urgency: Urgency::Joined }, title: title_of(r), start: r.event.start }),
        (Some(u), None) => Some(countdown_of(u)),
        (None, None) => None,
    }
}

/// A short note for the tooltip when the calendar data may be stale or sign-in is needed.
pub fn sync_hint(accounts: &[crate::model::Account], now: i64) -> Option<String> {
    if accounts.is_empty() {
        return Some(t!("No account connected"));
    }
    if accounts.iter().any(|a| a.health() == crate::model::Health::Reauth) {
        return Some(t!("Sign-in needed: open Settings"));
    }
    let oldest = accounts.iter().filter_map(|a| a.last_sync).min()?;
    (now - oldest > 3600).then(|| t!("Last sync {} ago", fmt_span(now - oldest)))
}

/// Windows cuts tray tooltips at 127 characters.
const TOOLTIP_MAX: usize = 127;

/// `head` followed by `tail`, shortening `head` (with an ellipsis) so the status lines in `tail`
/// are never cut off.
pub fn fit_tooltip(head: &str, tail: &str) -> String {
    let budget = TOOLTIP_MAX.saturating_sub(tail.chars().count());
    if head.chars().count() <= budget {
        return format!("{head}{tail}");
    }
    let keep: String = head.chars().take(budget.saturating_sub(1)).collect();
    format!("{keep}…{tail}").chars().take(TOOLTIP_MAX).collect()
}

static REFRESH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Ask the tray icon to redraw within a second (after a sync, for example). Callable from any thread.
pub fn request_refresh() {
    REFRESH.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Keeps the tray icon and tooltip in step with the clock. Keep the returned timer alive.
pub fn start_countdown(tray: &Tray, store: Arc<Mutex<Store>>, config: Rc<RefCell<Config>>, alerts: Rc<Alerts>) -> slint::Timer {
    let (icon, mute, privacy_item, native) = (tray.icon.clone(), tray.mute.clone(), tray.privacy.clone(), tray.native.clone());
    // What the icon shows now: countdown, mode, privacy, size.
    type Shown = (Option<Countdown>, u8, bool, usize);
    let shown: RefCell<Option<Shown>> = RefCell::new(None);
    let last_tip = RefCell::new(Some("OUTATIME".to_string()));
    let update = move || {
        // Ask where the icon is (it moves with the taskbar), so a shortcut can open the popover
        // next to it before the pointer has ever touched the icon.
        if let Some(r) = icon.rect() {
            remember(r);
        }
        let now = jiff::Timestamp::now().as_second();
        let cfg = config.borrow();
        let Status { next, muted, quiet_until, privacy, hint, .. } = status(&store, &cfg, &alerts, now);
        if mute.is_checked() != muted {
            mute.set_checked(muted);
        }
        if privacy_item.is_checked() != privacy {
            privacy_item.set_checked(privacy);
        }
        let quiet_now = quiet_until.is_some();
        // The hover card replaces the tooltip: never both.
        let text = native.get().then(|| {
            let head = next.as_ref().map_or_else(|| "OUTATIME".to_string(), |n| tip(n, now));
            let mut tail = String::new();
            if muted {
                tail.push_str(&format!("\n{}", t!("Alerts muted")));
            } else if let Some(until) = &quiet_until {
                tail.push_str(&format!("\n{}", t!("Quiet hours until {}", until)));
            }
            if let Some(hint) = &hint {
                tail.push_str(&format!("\n{hint}"));
            }
            fit_tooltip(&head, &tail)
        });
        // Setting the tooltip is a shell call; skip it when the text has not changed.
        if *last_tip.borrow() != text {
            let _ = icon.set_tooltip(text.as_deref());
            *last_tip.borrow_mut() = text;
        }
        let cd = next.map(|n| n.countdown);
        // What the icon shows, most important first: muted for a while, quiet hours, privacy mode.
        let mode = if muted { 2 } else if quiet_now { 1 } else { 0 };
        let hide = privacy && cd.is_some();
        // Redrawn at the size Windows uses now, so a change of display scaling is picked up too.
        let n = tray_size();
        if *shown.borrow() == Some((cd.clone(), mode, hide, n)) {
            return;
        }
        let (rgba, size) = match (mode, &cd) {
            (2, _) => muted_icon(n),
            (1, _) => silenced_icon(n),
            (_, Some(c)) if hide => privacy_icon(n, c.urgency),
            (_, Some(c)) => countdown_icon(c, n),
            _ => idle_icon(n),
        };
        match Icon::from_rgba(rgba, size as u32, size as u32) {
            Ok(i) => {
                let _ = icon.set_icon(Some(i));
                *shown.borrow_mut() = Some((cd, mode, hide, n));
            }
            Err(e) => tracing::warn!("cannot build tray icon: {e}"),
        }
    };
    update();
    let timer = slint::Timer::default();
    // Every second look for a refresh request; otherwise redraw every 15 s.
    let ticks = std::cell::Cell::new(0u32);
    timer.start(slint::TimerMode::Repeated, Duration::from_secs(1), move || {
        ticks.set(ticks.get() + 1);
        crate::ui::tray_panel::choose_kind();
        if REFRESH.swap(false, std::sync::atomic::Ordering::Relaxed) || ticks.get() >= 15 {
            ticks.set(0);
            update();
        }
    });
    timer
}

/// Carry out the choices made in the native menu, which stands in for the drawn one while a screen
/// reader is running.
pub fn connect(popover: &TrayPopover, settings: &SettingsWindow, alerts: Rc<Alerts>, mute: CheckMenuItem, privacy: CheckMenuItem, on_privacy: Rc<dyn Fn(bool)>) -> slint::Timer {
    // Menu clicks arrive on a channel; poll it on the UI thread. Keep the returned timer alive.
    let popover_weak = popover.as_weak();
    let settings_weak = settings.as_weak();
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(50), move || {
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            tracing::info!("tray menu: {}", event.id.0);
            match event.id.0.as_str() {
                ID_SHOW => {
                    if let Some(p) = popover_weak.upgrade() {
                        platform::toggle_popover(&p, last_rect());
                    }
                }
                ID_SETTINGS => {
                    if let Some(s) = settings_weak.upgrade() {
                        platform::show_and_focus(s.window());
                    }
                }
                ID_MUTE => {
                    // The menu already flipped the check mark.
                    let until = if mute.is_checked() { jiff::Timestamp::now().as_second() + MUTE_SECS } else { 0 };
                    alerts.set_muted_until(until);
                }
                ID_PRIVACY => on_privacy(privacy.is_checked()),
                ID_QUIT => {
                    let _ = slint::quit_event_loop();
                }
                _ => {}
            }
        }
    });
    timer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::handled::{self, Outcome};
    use crate::model::{EventRec, MeetingLink, RemoteCalendar};

    /// The tray's pick with event A started a minute ago and event B starting in `b_in` seconds,
    /// after `done` was done about A. `tag` keeps the shared log apart between tests.
    fn pick(tag: &str, done: Option<Outcome>, b_in: i64) -> Option<(Countdown, String)> {
        let now = jiff::Timestamp::now().as_second();
        let mut s = Store::open_memory().unwrap();
        let acc = s.upsert_account("google", "me@x.com").unwrap();
        let cal = RemoteCalendar { remote_id: "main".into(), name: "Main".into(), color: "#000000".into(), primary: true, selected: true, access_role: "owner".into(), time_zone: "UTC".into() };
        s.sync_calendars(acc, &[cal]).unwrap();
        let cal = s.calendars().unwrap()[0].id;
        let link = vec![MeetingLink { kind: "Meet".into(), url: "https://meet.google.com/x".into(), code: None }];
        let ev = |id: &str, start: i64| EventRec { remote_id: format!("{tag}-{id}"), title: id.into(), start, end: start + 3600, status: "confirmed".into(), links: link.clone(), ..Default::default() };
        s.apply_events(cal, true, &[ev("A", now - 60), ev("B", now + b_in)], &[], None).unwrap();
        if let Some(d) = done {
            let a = s.events_between(now - 3600, now + 7200).unwrap().into_iter().find(|e| e.event.title == "A").unwrap();
            handled::record(&a, d);
        }
        next_event(&Mutex::new(s), now, false, &Config::default()).map(|n| (n.countdown.clone(), tip(&n, now)))
    }

    #[test]
    fn an_event_that_started_unhandled_shows_the_exclamation_mark() {
        let (c, _) = pick("t1", None, 1800).unwrap();
        assert_eq!(c.text, "!");
    }

    #[test]
    fn close_and_dismiss_move_the_tray_on_to_the_next_event() {
        let (c, tip) = pick("t2", Some(Outcome::Handled), 1800).unwrap();
        assert_eq!(c.text, "30m");
        assert!(tip.contains('B'));
    }

    #[test]
    fn joining_shows_the_meeting_as_in_progress() {
        let (c, tip) = pick("t3", Some(Outcome::Joined), 1800).unwrap();
        assert_eq!((c.urgency, c.text.as_str()), (Urgency::Joined, ""));
        assert!(tip.contains('A'));
    }

    #[test]
    fn a_close_next_event_wins_over_the_meeting_in_progress() {
        let (c, _) = pick("t4", Some(Outcome::Joined), 300).unwrap();
        assert_eq!(c.text, "5m");
    }


    #[test]
    fn every_state_has_art_at_every_size() {
        for state in ["base-normal", "base-soon", "base-urgent", "now", "joined", "quiet", "muted", "privacy-normal", "privacy-urgent", "idle", "idle-on-blue"] {
            for size in SIZES {
                let bytes = art_bytes(state, size).unwrap_or_else(|| panic!("{state} at {size}"));
                let img = image::load_from_memory(bytes).unwrap().to_rgba8();
                assert_eq!((img.width() as usize, img.height() as usize), (size, size), "{state} {size}");
                assert_eq!(img.get_pixel(0, 0)[3], 0, "{state} {size}: corners are transparent");
            }
        }
        // Between two sizes the next one up is used; above 32 the biggest.
        assert_eq!(art("idle", 17).1, 20);
        assert_eq!(art("idle", 48).1, 32);
    }

    /// Every text at every size, pixel by pixel, against the drawings of the design.
    #[test]
    fn every_text_matches_the_design() {
        let sheet = include_str!("../../assets/tray/countdown.txt");
        let mut lines = sheet.lines().skip(1);
        let mut compared = 0;
        while let Some(head) = lines.next() {
            let (size, text) = head.split_once(' ').unwrap();
            let size: usize = size.parse().unwrap();
            let rows: Vec<&str> = lines.by_ref().take(size).collect();
            for (urgency, base) in [(Urgency::Normal, "base-normal"), (Urgency::Soon, "base-soon"), (Urgency::Urgent, "base-urgent")] {
                let color = if urgency == Urgency::Soon { INK } else { CREAM };
                let (before, _) = art(base, size);
                let (px, _) = countdown_icon(&Countdown { text: text.to_string(), urgency }, size);
                for (y, row) in rows.iter().enumerate() {
                    assert_eq!(row.len(), size, "{text} at {size}: row {y}");
                    for (x, cell) in row.bytes().enumerate() {
                        let i = (y * size + x) * 4;
                        let what = format!("{text} at {size} on {base}: pixel ({x},{y})");
                        match cell {
                            b'#' => assert_eq!((&px[i..i + 3], px[i + 3]), (&color[..], 255), "{what}"),
                            b'.' => assert_eq!((&px[i..i + 4], px[i + 3]), (&before[i..i + 4], 255), "{what}"),
                            _ => assert_eq!(px[i + 3], 0, "{what}"),
                        }
                    }
                }
            }
            compared += 1;
        }
        assert_eq!(compared, 4 * 90, "90 texts at the four sizes");
    }

    fn account(status: &str, last_sync: Option<i64>) -> crate::model::Account {
        crate::model::Account { id: 1, provider: "google".into(), email: "a@b.c".into(), label: None, status: status.into(), last_sync, last_error: None }
    }

    #[test]
    fn sync_hint_for_each_state() {
        let now = 100_000;
        assert_eq!(sync_hint(&[], now).as_deref(), Some("No account connected"));
        assert_eq!(sync_hint(&[account("ok", Some(now - 60))], now), None);
        assert_eq!(sync_hint(&[account("ok", None)], now), None, "first sync still pending");
        assert_eq!(sync_hint(&[account("ok", Some(now - 7200))], now).as_deref(), Some("Last sync 2h ago"));
        assert!(sync_hint(&[account("ok", Some(now - 60)), account("reauth", Some(now))], now).unwrap().starts_with("Sign-in needed"));
        // The stalest account decides.
        assert!(sync_hint(&[account("ok", Some(now)), account("ok", Some(now - 5000))], now).unwrap().starts_with("Last sync"));
    }
    #[test]
    fn tooltip_keeps_status_lines() {
        assert_eq!(fit_tooltip("OUTATIME\nShort in 5m", "\nAlerts muted"), "OUTATIME\nShort in 5m\nAlerts muted");
        let long = format!("OUTATIME\n{} in 5m", "x".repeat(300));
        let out = fit_tooltip(&long, "\nAlerts muted");
        assert!(out.chars().count() <= 127 && out.ends_with("…\nAlerts muted"));
    }

    #[test]
    fn countdown_text_and_urgency() {
        let c = |s| countdown(s);
        assert_eq!(c(-5).text, "!");
        assert_eq!(c(30).text, "<1m");
        assert_eq!(c(60).text, "1m");
        assert_eq!(c(45 * 60 + 59).text, "45m");
        assert_eq!(c(3600).text, "1h");
        assert_eq!(c(23 * 3600 + 3599).text, "23h");
        assert_eq!(c(2 * 86_400).text, "2d");
        assert_eq!((c(120).urgency, c(121).urgency, c(600).urgency, c(601).urgency), (Urgency::Urgent, Urgency::Soon, Urgency::Soon, Urgency::Normal));
    }

    #[test]
    fn countdown_icon_has_text_pixels_and_transparent_corners() {
        let (px, size) = countdown_icon(&countdown(45 * 60), 32);
        assert_eq!((px.len(), size), (32 * 32 * 4, 32));
        assert_eq!(px[3], 0, "top-left corner is transparent");
        let cream = px.chunks(4).filter(|p| p[..3] == CREAM && p[3] == 255).count();
        assert!(cream > 40, "text is drawn ({cream} pixels)");
        // Dark on the yellow icon, and no cream at all there.
        let (px, _) = countdown_icon(&countdown(5 * 60), 32);
        let count = |color: [u8; 3]| px.chunks(4).filter(|p| p[..3] == color && p[3] == 255).count();
        assert!(count(INK) > 40 && count(CREAM) == 0, "dark text on yellow");
    }

    /// Writes a contact sheet when OUTATIME_DUMP_ICONS names a file: one row per tray size, on a
    /// light and on a dark taskbar color, at real size and enlarged 6x (manual check).
    #[test]
    fn dump_icons_for_review() {
        let Some(path) = std::env::var_os("OUTATIME_DUMP_ICONS") else { return };
        let secs = [-1, 30, 5 * 60, 12 * 60, 45 * 60, 2 * 3600, 23 * 3600, 3 * 86_400];
        let sizes = [16usize, 20, 24, 32];
        let cols = secs.len() + 4 + 1;
        let cell = 36u32;
        let mut sheet = image::RgbaImage::new(cols as u32 * cell, sizes.len() as u32 * cell * 2);
        for (half, bg) in [[0xf3u8, 0xf3, 0xf3], [0x20, 0x20, 0x20]].into_iter().enumerate() {
            for (r, &n) in sizes.iter().enumerate() {
                let y0 = (half * sizes.len() + r) as u32 * cell;
                for y in y0..y0 + cell {
                    for x in 0..sheet.width() {
                        sheet.put_pixel(x, y, image::Rgba([bg[0], bg[1], bg[2], 255]));
                    }
                }
                let mut icons: Vec<(Vec<u8>, usize)> = secs.iter().map(|&s| countdown_icon(&countdown(s), n)).collect();
                icons.extend([silenced_icon(n), muted_icon(n), privacy_icon(n, Urgency::Normal), privacy_icon(n, Urgency::Urgent), idle_icon(n)]);
                for (c, (rgba, size)) in icons.into_iter().enumerate() {
                    let icon = image::RgbaImage::from_raw(size as u32, size as u32, rgba).unwrap();
                    image::imageops::overlay(&mut sheet, &icon, i64::from(c as u32 * cell) + 2, i64::from(y0) + 2);
                }
            }
        }
        let big = image::imageops::resize(&sheet, sheet.width() * 3, sheet.height() * 3, image::imageops::FilterType::Nearest);
        big.save(path).unwrap();
    }
    #[test]
    fn the_title_icon_has_no_blue_on_a_blue_bar() {
        let has = |on_blue: bool, c: [u8; 3]| title_icon(on_blue).0.chunks(4).any(|p| p[..3] == c && p[3] == 255);
        assert!(has(false, [0x3d, 0x4f, 0xc4]) && !has(true, [0x3d, 0x4f, 0xc4]));
        assert!(has(true, INK) && has(true, [0xff, 0xff, 0xff]));
    }

    /// The arrows of the app icon stand in the middle: same margin left and right (to a pixel: a tip and an end
    /// round differently), top and bottom.
    #[test]
    fn the_icon_is_centred() {
        let icons = SIZES.iter().map(|&n| idle_icon(n)).chain([1.0, 1.5, 2.0, 3.0].map(taskbar_icon));
        for (px, n) in icons {
            // A pixel is arrow when more than half covered: red is 0x3d in the square, 0xff in both arrows.
            let arrow: Vec<(usize, usize)> =
                (0..n * n).filter(|i| px[i * 4] > 158 && px[i * 4 + 3] == 255).map(|i| (i % n, i / n)).collect();
            let margins = |at: fn(&(usize, usize)) -> usize| {
                (arrow.iter().map(at).min().unwrap(), n - 1 - arrow.iter().map(at).max().unwrap())
            };
            let (across, down) = (margins(|p| p.0), margins(|p| p.1));
            assert!(across.0.abs_diff(across.1) <= 1 && down.0 == down.1, "{n} px: {across:?} {down:?}");
        }
    }

    #[test]
    fn the_taskbar_icon_follows_the_scale() {
        let sizes = [1.0, 1.25, 1.5, 2.0, 2.5, 4.0].map(|s| taskbar_icon(s).1);
        assert_eq!(sizes, [24, 32, 40, 48, 64, 128]);
    }

    #[test]
    fn every_countdown_text_fits_in_the_icon() {
        for secs in [-1, 10, 59, 600, 3600, 36_000, 5 * 86_400] {
            let (px, _) = countdown_icon(&countdown(secs), 32);
            let color = if countdown(secs).urgency == Urgency::Soon { INK } else { CREAM };
            assert!(px.chunks(4).any(|p| p[..3] == color), "text for {secs}s");
        }
    }
}
