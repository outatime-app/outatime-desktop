//! System tray icon (with the time to the next event), its menu, and the event wiring.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use slint::ComponentHandle;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, Rect, TrayIcon, TrayIconBuilder, TrayIconEvent};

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
const MUTE_SECS: i64 = 3600;
/// How far ahead the tray looks for the next event.
const LOOKAHEAD_SECS: i64 = 7 * 86_400;
/// How far back to look for a joined meeting that is still running.
const JOINED_LOOKBACK_SECS: i64 = 12 * 3600;

/// Last known position of the tray icon on screen (x, y, width, height), in physical pixels.
/// Used to place the popover when it is opened from the menu.
static LAST_RECT: Mutex<Option<(f64, f64, f64, f64)>> = Mutex::new(None);

fn rect_tuple(r: Rect) -> (f64, f64, f64, f64) {
    (r.position.x, r.position.y, r.size.width as f64, r.size.height as f64)
}

fn remember(r: Rect) {
    if let Ok(mut last) = LAST_RECT.lock() {
        *last = Some(rect_tuple(r));
    }
}

pub fn last_rect() -> Option<(f64, f64, f64, f64)> {
    LAST_RECT.lock().ok().and_then(|l| *l)
}

/// The tray icon and the menu item that mutes alerts. Keep both alive for as long as the app runs.
pub struct Tray {
    pub icon: Rc<TrayIcon>,
    pub mute: CheckMenuItem,
    pub privacy: CheckMenuItem,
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
    Ok(Tray { icon: Rc::new(icon), mute, privacy, relabel })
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

/// 3x5 pixel font; each row holds 3 bits, leftmost pixel is the highest bit.
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        'h' => [0b100, 0b100, 0b111, 0b101, 0b101],
        'm' => [0b101, 0b111, 0b111, 0b101, 0b101],
        'd' => [0b001, 0b001, 0b111, 0b101, 0b111],
        '<' => [0b001, 0b010, 0b100, 0b010, 0b001],
        '!' => [0b010, 0b010, 0b010, 0b000, 0b010],
        _ => [0; 5],
    }
}

const CREAM: [u8; 3] = [0xfb, 0xfa, 0xf7];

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
tray_art!("base-normal", "base-soon", "base-urgent", "now", "joined", "quiet", "muted", "privacy-normal", "privacy-urgent", "idle");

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

/// Privacy mode: the crossed-out eye, red when the event is urgent and blue otherwise.
pub fn privacy_icon(n: usize, urgency: Urgency) -> (Vec<u8>, usize) {
    art(if urgency == Urgency::Urgent { "privacy-urgent" } else { "privacy-normal" }, n)
}

/// The app icon, drawn for the tray: shown when there is no upcoming event.
pub fn idle_icon(n: usize) -> (Vec<u8>, usize) {
    art("idle", n)
}

/// Where the text goes on the base icons: `(x0, y0, x1, y1)`, inclusive, flat color.
fn text_box(size: usize) -> (usize, usize, usize, usize) {
    match size {
        16 => (1, 6, 14, 14),
        20 => (1, 7, 18, 18),
        24 => (1, 8, 22, 22),
        _ => (2, 11, 29, 29),
    }
}

/// Write `text` in cream, centered in the text box, with the largest whole-pixel font that fits.
fn draw_text(px: &mut [u8], size: usize, text: &str) {
    let (x0, y0, x1, y1) = text_box(size);
    // Three wide letters need one more pixel at 32 px; the body is flat there up to the edges.
    let wide = usize::from(size >= 32);
    let (bx, bw, bh) = (x0 - wide, x1 - x0 + 1 + 2 * wide, y1 - y0 + 1);
    let glyphs: Vec<[u8; 5]> = text.chars().map(glyph).collect();
    let width = |sc: usize| glyphs.len() * 3 * sc + glyphs.len().saturating_sub(1);
    let scale = (1..=4).rev().find(|&sc| width(sc) <= bw && 5 * sc <= bh).unwrap_or(1);
    let (left, top) = (bx + bw.saturating_sub(width(scale)) / 2, y0 + bh.saturating_sub(5 * scale) / 2);
    for (gi, g) in glyphs.iter().enumerate() {
        for (row, bits) in g.iter().enumerate() {
            for col in 0..3 {
                if bits & (0b100 >> col) == 0 {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let (x, y) = (left + gi * (3 * scale + 1) + col * scale + sx, top + row * scale + sy);
                        let i = (y * size + x) * 4;
                        px[i..i + 3].copy_from_slice(&CREAM);
                        px[i + 3] = 255;
                    }
                }
            }
        }
    }
}

/// The icon for a countdown: the exclamation mark once the event has started, else the blue,
/// amber or red base with the time left written on it.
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
    draw_text(&mut px, size, &c.text);
    (px, size)
}

/// The next event for the tray: a countdown to the next start, or "!" for five minutes after
/// a start, unless the user already closed, dismissed or joined it. A meeting the user joined
/// shows as in progress until it ends, but a countdown that is close (10 minutes or less) comes
/// first. Returns the countdown and a tooltip.
pub fn next_countdown(store: &Mutex<Store>, now: i64, privacy: bool, cfg: &Config) -> Option<(Countdown, String)> {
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
    let countdown_of = |e: &crate::model::StoredEvent| {
        let secs = e.event.start - now;
        let tip = if secs <= 0 { format!("OUTATIME\n{}", t!("{} started", title_of(e))) } else { format!("OUTATIME\n{}", t!("{} in {}", title_of(e), fmt_span(secs))) };
        (countdown(secs), tip)
    };
    match (upcoming, running) {
        (Some(u), Some(_)) if countdown(u.event.start - now).urgency != Urgency::Normal => Some(countdown_of(u)),
        (_, Some(r)) => Some((Countdown { text: String::new(), urgency: Urgency::Joined }, format!("OUTATIME\n{}", t!("{} in progress", title_of(r))))),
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
    let (icon, mute, privacy_item) = (tray.icon.clone(), tray.mute.clone(), tray.privacy.clone());
    // What the icon shows now: countdown, mode, privacy, size.
    type Shown = (Option<Countdown>, u8, bool, usize);
    let shown: RefCell<Option<Shown>> = RefCell::new(None);
    let last_tip = RefCell::new(String::new());
    let update = move || {
        // Ask where the icon is (it moves with the taskbar), so a shortcut can open the popover
        // next to it before the pointer has ever touched the icon.
        if let Some(r) = icon.rect() {
            remember(r);
        }
        let now = jiff::Timestamp::now().as_second();
        let muted = alerts.muted_until() > now;
        if mute.is_checked() != muted {
            mute.set_checked(muted);
        }
        let cfg = config.borrow();
        let privacy = cfg.privacy_mode;
        if privacy_item.is_checked() != privacy {
            privacy_item.set_checked(privacy);
        }
        let next = if cfg.tray_countdown { next_countdown(&store, now, privacy, &cfg) } else { None };
        let (cd, tip) = match next {
            Some((c, t)) => (Some(c), t),
            None => (None, "OUTATIME".to_string()),
        };
        let mut tail = String::new();
        // Quiet hours (or a quiet day) silence the alerts without the user muting anything.
        let quiet_now = crate::alerts::params(&cfg).quiet.is_muted(jiff::ZonedDateTime::now().datetime());
        if muted {
            tail.push_str(&format!("\n{}", t!("Alerts muted")));
        } else if quiet_now {
            tail.push_str(&format!("\n{}", t!("Quiet hours until {}", cfg.quiet_to)));
        }
        let accounts = store.lock().ok().and_then(|s| s.accounts().ok()).unwrap_or_default();
        if let Some(hint) = sync_hint(&accounts, now) {
            tail.push_str(&format!("\n{hint}"));
        }
        // Setting the tooltip is a shell call; skip it when the text has not changed.
        let tip = fit_tooltip(&tip, &tail);
        if *last_tip.borrow() != tip {
            let _ = icon.set_tooltip(Some(tip.clone()));
            *last_tip.borrow_mut() = tip;
        }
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
        if REFRESH.swap(false, std::sync::atomic::Ordering::Relaxed) || ticks.get() >= 15 {
            ticks.set(0);
            update();
        }
    });
    timer
}
/// Route tray and menu events to the windows. Tray icon events come from a handler on another
/// thread, so they hop back to the UI thread through weak handles.
pub fn connect(popover: &TrayPopover, settings: &SettingsWindow, alerts: Rc<Alerts>, mute: CheckMenuItem, privacy: CheckMenuItem, on_privacy: Rc<dyn Fn(bool)>) -> slint::Timer {
    let popover_weak = popover.as_weak();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| match event {
        TrayIconEvent::Click { rect, button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => {
            remember(rect);
            let icon = rect_tuple(rect);
            let _ = popover_weak.upgrade_in_event_loop(move |p| platform::toggle_popover(&p, Some(icon)));
        }
        TrayIconEvent::Enter { rect, .. } | TrayIconEvent::Move { rect, .. } | TrayIconEvent::Click { rect, .. } => {
            remember(rect);
        }
        _ => {}
    }));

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
        next_countdown(&Mutex::new(s), now, false, &Config::default())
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
        for state in ["base-normal", "base-soon", "base-urgent", "now", "joined", "quiet", "muted", "privacy-normal", "privacy-urgent", "idle"] {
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

    #[test]
    fn text_stays_on_the_flat_color_of_the_base_icons() {
        for urgency_secs in [30, 5 * 60, 30 * 60] {
            for size in SIZES {
                let c = countdown(urgency_secs);
                let (before, _) = art(match c.urgency { Urgency::Joined | Urgency::Normal => "base-normal", Urgency::Soon => "base-soon", Urgency::Urgent => "base-urgent" }, size);
                for text in ["<1m", "12m", "23h", "5m", "3d"] {
                    let mut px = before.clone();
                    draw_text(&mut px, size, text);
                    let (x0, y0, x1, y1) = text_box(size);
                    let flat = &before[((y0 + (y1 - y0) / 2) * size + size / 2) * 4..][..4];
                    let mut drawn = 0;
                    for i in 0..size * size {
                        if px[i * 4..i * 4 + 4] != before[i * 4..i * 4 + 4] {
                            drawn += 1;
                            assert_eq!(&before[i * 4..i * 4 + 4], flat, "{text} at {size}: pixel {i} was not the flat color");
                            let (x, y) = (i % size, i / size);
                            assert!((x0 - usize::from(size >= 32)..=x1 + usize::from(size >= 32)).contains(&x) && (y0..=y1).contains(&y), "{text} at {size}: pixel ({x},{y}) outside the text box");
                        }
                    }
                    assert!(drawn > 8, "{text} at {size} is drawn");
                }
            }
        }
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
        let cream = px.chunks(4).filter(|p| p[..3] == [0xfb, 0xfa, 0xf7] && p[3] == 255).count();
        assert!(cream > 40, "text is drawn ({cream} pixels)");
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
    fn every_countdown_text_fits_in_the_icon() {
        for secs in [-1, 10, 59, 600, 3600, 36_000, 5 * 86_400] {
            let (px, _) = countdown_icon(&countdown(secs), 32);
            assert!(px.chunks(4).any(|p| p[..3] == [0xfb, 0xfa, 0xf7]), "text for {secs}s");
        }
    }
}
