//! The menu and the hover card of the tray icon, drawn by the app instead of by Windows.
//!
//! Screen readers only read the native menu and tooltip, so those take over while one is running,
//! and also when one of the two windows cannot be created. The two kinds never show together.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, Timer, TimerMode};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconEvent};

use crate::alerts::Alerts;
use crate::config::Config;
use crate::platform;
use crate::shortcut::Combo;
use crate::store::Store;
use crate::t;
use crate::ui::live::{fmt_countdown, fmt_time};
use crate::ui::renderer::{create_as, Kind};
use crate::ui::tray::{self, Status, Urgency, MUTE_SECS};
use crate::ui::{Motion, SettingsWindow, StatusItem, Theme, TrayCard, TrayMenu, TrayPopover};

/// How long the pointer rests on the icon before the card appears.
const REST_MS: u64 = 400;
/// How long the card stays after the pointer has left.
const LEAVE_MS: u64 = 100;
/// A switch in the menu shows its new position for this long before the menu closes.
const SWITCH_MS: u64 = 400;
/// Logical size of the menu, and the width of the card.
const MENU_SIZE: (f32, f32) = (296.0, 308.0);
const CARD_WIDTH: f32 = 296.0;

/// What the card shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Card {
    /// The time left, as on the icon; or `symbol`; or neither for the logo.
    pub badge: String,
    pub symbol: &'static str,
    /// 0 plenty of time, 1 soon, 2 now, 3 joined, 4 silent.
    pub tone: i32,
    /// Empty: the name of the app.
    pub title: String,
    pub when: String,
    /// Icon, text, and whether it is a problem: at most two.
    pub statuses: Vec<(&'static str, String, bool)>,
}

/// The same facts as the tooltip, in separate pieces.
pub fn card(s: &Status, now: i64) -> Card {
    let mut c = Card::default();
    match &s.next {
        Some(n) => {
            let secs = n.start - now;
            c.title.clone_from(&n.title);
            c.when = match n.countdown.urgency {
                Urgency::Joined => t!("in progress"),
                // The last minute counts down in seconds.
                _ if (1..60).contains(&secs) => t!("in {}", t!("{} s", secs)),
                _ => fmt_countdown(n.start, now),
            };
            (c.tone, c.symbol) = match n.countdown.urgency {
                Urgency::Joined => (3, "check"),
                Urgency::Normal => (0, ""),
                Urgency::Soon => (1, ""),
                Urgency::Urgent => (2, ""),
            };
            if s.privacy {
                // Like the icon: blue, or orange when there is no time left.
                c.symbol = "eyeoff";
                c.tone = if c.tone == 2 { 2 } else { 0 };
            }
        }
        // Without the time on the icon the card does not talk about events, not even to say there are none.
        None if s.counting => c.when = t!("Nothing scheduled."),
        None => {}
    }
    if s.muted {
        (c.tone, c.symbol) = (4, "pause");
        c.statuses.push(("pause", t!("Alerts muted"), false));
    } else if let Some(until) = &s.quiet_until {
        (c.tone, c.symbol) = (4, "moon");
        c.statuses.push(("moon", t!("Quiet hours until {}", until), false));
    }
    if let Some(hint) = &s.hint {
        c.statuses.push(("alert", hint.clone(), true));
    }
    if c.symbol.is_empty() {
        c.badge = s.next.as_ref().map(|n| n.countdown.text.clone()).unwrap_or_default();
    }
    c
}

/// Fill the card window. Also used by the preview.
pub fn fill_card(w: &TrayCard, c: &Card) {
    w.set_badge(c.badge.as_str().into());
    w.set_symbol(c.symbol.into());
    w.set_tone(c.tone);
    w.set_event_title(c.title.as_str().into());
    w.set_when(c.when.as_str().into());
    let mut rows = c.statuses.iter().map(|(icon, text, problem)| StatusItem { icon: (*icon).into(), text: text.as_str().into(), problem: *problem });
    w.set_first_status(rows.next().unwrap_or_default());
    w.set_second_status(rows.next().unwrap_or_default());
}

/// A shortcut as the menu writes it, or nothing when it is not set or cannot work.
fn keys(saved: &str) -> String {
    Combo::parse(saved).filter(|c| c.check().is_ok()).map(|c| c.shown()).unwrap_or_default()
}

/// Milliseconds since the app started when the pointer last moved over the icon.
static LAST_MOVE: AtomicU64 = AtomicU64::new(0);

/// What the panel works with.
pub struct Links {
    pub icon: Rc<TrayIcon>,
    pub store: Arc<Mutex<Store>>,
    pub config: Rc<RefCell<Config>>,
    pub alerts: Rc<Alerts>,
    pub popover: slint::Weak<TrayPopover>,
    pub settings: slint::Weak<SettingsWindow>,
    pub on_privacy: Rc<dyn Fn(bool)>,
    /// Whether the native menu and tooltip are in use; the tray updates the tooltip by it.
    pub native: Rc<Cell<bool>>,
}

struct Panel {
    links: Links,
    /// One of the windows could not be created: native for good.
    broken: Cell<bool>,
    menu: RefCell<Option<TrayMenu>>,
    card: RefCell<Option<TrayCard>>,
    /// Whether the card is on the screen.
    card_on: Cell<bool>,
    /// The menu was open when the button went down: this click only closes it.
    was_open: Cell<bool>,
    /// When the menu last closed because it lost the focus.
    closed_at: Cell<u64>,
    appear: Timer,
    leave: Timer,
    watch: Timer,
    vanish: Timer,
    closing: Timer,
}

thread_local! {
    static PANEL: RefCell<Option<Rc<Panel>>> = const { RefCell::new(None) };
}

fn with_panel(f: impl FnOnce(&Rc<Panel>)) {
    if let Some(p) = PANEL.with(|p| p.borrow().clone()) {
        f(&p);
    }
}

/// Run `f` on the panel once the current event is over.
fn post(f: impl FnOnce(&Rc<Panel>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || with_panel(f));
}

/// Take the events of the tray icon.
pub fn attach(links: Links) {
    let panel = Rc::new(Panel {
        links,
        broken: Cell::new(false),
        menu: RefCell::new(None),
        card: RefCell::new(None),
        card_on: Cell::new(false),
        was_open: Cell::new(false),
        closed_at: Cell::new(0),
        appear: Timer::default(),
        leave: Timer::default(),
        watch: Timer::default(),
        vanish: Timer::default(),
        closing: Timer::default(),
    });
    panel.choose_kind();
    PANEL.with(|p| *p.borrow_mut() = Some(panel));
    TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| match event {
        TrayIconEvent::Enter { rect, .. } => {
            tray::remember(rect);
            LAST_MOVE.store(platform::now_ms(), Ordering::Relaxed);
            post(Panel::entered);
        }
        TrayIconEvent::Move { rect, .. } => {
            tray::remember(rect);
            LAST_MOVE.store(platform::now_ms(), Ordering::Relaxed);
        }
        TrayIconEvent::Leave { .. } => post(Panel::left),
        TrayIconEvent::Click { rect, position, button, button_state, .. } => {
            tray::remember(rect);
            // The menu key of the keyboard sends the same clicks, wherever the pointer is.
            let (x, y, w, h) = tray::rect_tuple(rect);
            let by_keyboard = !(x..x + w).contains(&position.x) || !(y..y + h).contains(&position.y);
            post(move |p| p.clicked(button, button_state, by_keyboard));
        }
        _ => {}
    }));
}

/// Let go of the windows before the event loop is gone.
pub fn detach() {
    PANEL.with(|p| p.borrow_mut().take());
}

/// The native ones or ours? Asked often, so that starting a screen reader needs no restart.
pub fn choose_kind() {
    with_panel(|p| {
        p.choose_kind();
    });
}

impl Panel {
    /// Returns whether the native menu and tooltip are to be used now.
    fn choose_kind(self: &Rc<Self>) -> bool {
        let native = self.broken.get() || platform::screen_reader_running();
        if self.links.native.replace(native) != native {
            tracing::info!("tray menu and tooltip: {}", if native { "native" } else { "drawn by the app" });
            tray::request_refresh(); // the tooltip
            if native {
                self.hide_card();
                self.hide_menu();
            }
        }
        // Set every time: it costs a message to our own window.
        self.links.icon.set_show_menu_on_right_click(native);
        native
    }

    fn give_up(self: &Rc<Self>, what: &str, err: &dyn std::fmt::Display) {
        tracing::error!("cannot create the {what}, using the native one: {err}");
        self.broken.set(true);
        self.choose_kind();
    }

    // ---- card ----

    fn entered(self: &Rc<Self>) {
        self.leave.stop();
        if !self.choose_kind() && !self.card_visible() {
            self.arm_card(REST_MS);
        }
    }

    fn arm_card(self: &Rc<Self>, ms: u64) {
        let me = Rc::downgrade(self);
        self.appear.start(TimerMode::SingleShot, Duration::from_millis(ms), move || {
            let Some(p) = me.upgrade() else { return };
            let still = platform::now_ms().saturating_sub(LAST_MOVE.load(Ordering::Relaxed));
            if still < REST_MS {
                p.arm_card(REST_MS - still);
            } else {
                p.show_card();
            }
        });
    }

    fn left(self: &Rc<Self>) {
        self.appear.stop();
        if self.card_visible() {
            let me = Rc::downgrade(self);
            self.leave.start(TimerMode::SingleShot, Duration::from_millis(LEAVE_MS), move || {
                if let Some(p) = me.upgrade() {
                    p.hide_card();
                }
            });
        }
    }

    fn card_visible(&self) -> bool {
        self.card.borrow().as_ref().is_some_and(|c| c.window().is_visible() && c.get_shown() && self.card_on.get())
    }

    fn menu_visible(&self) -> bool {
        self.menu.borrow().as_ref().is_some_and(|m| m.window().is_visible())
    }

    fn status(&self) -> Status {
        tray::status(&self.links.store, &self.links.config.borrow(), &self.links.alerts, jiff::Timestamp::now().as_second())
    }

    fn show_card(self: &Rc<Self>) {
        let popover_open = self.links.popover.upgrade().is_some_and(|p| p.window().is_visible());
        if self.links.native.get() || self.menu_visible() || popover_open || !tray::pointer_on_icon() {
            return;
        }
        if self.card.borrow().is_none() {
            match create_as(Kind::Passive, TrayCard::new) {
                Ok(c) => *self.card.borrow_mut() = Some(c),
                Err(err) => return self.give_up("hover card", &err),
            }
        }
        // A new window exists for Windows only after a turn of the event loop.
        if self.card.borrow().as_ref().is_some_and(|c| !c.window().has_winit_window()) {
            return self.arm_card(1);
        }
        self.vanish.stop();
        self.fill();
        if let Some(c) = self.card.borrow().as_ref() {
            self.dress(c);
            c.set_shown(false);
            platform::show_passive(c.window());
            self.card_on.set(true);
            // From 0 to 1, so it fades in.
            c.set_shown(true);
        }
        let me = Rc::downgrade(self);
        let turn = Cell::new(0u32);
        self.watch.start(TimerMode::Repeated, Duration::from_millis(250), move || {
            let Some(p) = me.upgrade() else { return };
            turn.set(turn.get() + 1);
            if !tray::pointer_on_icon() {
                // `Leave` can get lost, when the taskbar hides or the icon moves.
                p.hide_card();
            } else if turn.get().is_multiple_of(4) {
                p.fill();
            }
        });
    }

    /// Bring the text of the card up to date, and its place, which depends on the height.
    fn fill(&self) {
        let c = card(&self.status(), jiff::Timestamp::now().as_second());
        if let (Some(w), Some(icon)) = (self.card.borrow().as_ref(), tray::last_rect()) {
            fill_card(w, &c);
            platform::place_by_icon(w.window(), (CARD_WIDTH, w.get_tall()), icon);
        }
    }

    fn hide_card(self: &Rc<Self>) {
        self.appear.stop();
        self.leave.stop();
        self.watch.stop();
        let Some(c) = self.card.borrow().as_ref().map(|c| c.clone_strong()) else { return };
        if !self.card_on.replace(false) {
            return;
        }
        // Drawn empty first: Windows would show the last picture for a moment the next time.
        c.set_shown(false);
        let me = Rc::downgrade(self);
        self.vanish.start(TimerMode::SingleShot, Duration::from_millis(30), move || {
            if let Some(c) = me.upgrade().and_then(|p| p.card.borrow().as_ref().map(|c| c.clone_strong())) {
                platform::hide_passive(c.window());
            }
        });
    }

    // ---- menu ----

    fn clicked(self: &Rc<Self>, button: MouseButton, state: MouseButtonState, by_keyboard: bool) {
        self.hide_card();
        match (button, state) {
            (MouseButton::Right, MouseButtonState::Down) => {
                self.choose_kind();
                // The click itself takes the focus away from the menu, before or after this.
                self.was_open.set(self.menu_visible() || self.just_closed());
                self.hide_menu();
            }
            (MouseButton::Right, MouseButtonState::Up) => {
                let was_native = self.links.native.get();
                if self.choose_kind() {
                    if !was_native {
                        // A screen reader started since the last look: the icon did not open its menu.
                        self.links.icon.show_menu();
                    }
                } else if !self.was_open.replace(false) {
                    if let Some(p) = self.links.popover.upgrade() {
                        let _ = p.hide();
                    }
                    self.show_menu(by_keyboard);
                }
            }
            (MouseButton::Left, MouseButtonState::Up) => {
                self.hide_menu();
                if let Some(p) = self.links.popover.upgrade() {
                    platform::toggle_popover(&p, tray::last_rect());
                }
            }
            _ => {}
        }
    }

    fn just_closed(&self) -> bool {
        let at = self.closed_at.get();
        at != 0 && platform::now_ms().saturating_sub(at) < 200
    }

    fn show_menu(self: &Rc<Self>, by_keyboard: bool) {
        if self.menu.borrow().is_none() {
            let menu = match create_as(Kind::Panel, TrayMenu::new) {
                Ok(m) => m,
                Err(err) => {
                    self.give_up("tray menu", &err);
                    return self.links.icon.show_menu();
                }
            };
            let me = Rc::downgrade(self);
            menu.on_chosen(move |row| {
                if let Some(p) = me.upgrade() {
                    p.chosen(row);
                }
            });
            let me = Rc::downgrade(self);
            menu.on_close_menu(move || {
                if let Some(p) = me.upgrade() {
                    p.hide_menu();
                }
            });
            let me = Rc::downgrade(self);
            menu.window().on_winit_window_event(move |win, event| {
                if let (WindowEvent::Focused(false), Some(p)) = (event, me.upgrade()) {
                    if win.is_visible() {
                        p.closed_at.set(platform::now_ms());
                        let _ = win.hide();
                    }
                }
                EventResult::Propagate
            });
            *self.menu.borrow_mut() = Some(menu);
        }
        if self.menu.borrow().as_ref().is_some_and(|m| !m.window().has_winit_window()) {
            let me = Rc::downgrade(self);
            return self.closing.start(TimerMode::SingleShot, Duration::from_millis(1), move || {
                if let Some(p) = me.upgrade() {
                    p.show_menu(by_keyboard);
                }
            });
        }
        self.closing.stop();
        self.closed_at.set(0);
        let status = self.status();
        if let (Some(m), Some(icon)) = (self.menu.borrow().as_ref(), tray::last_rect()) {
            self.dress(m);
            {
                let c = self.links.config.borrow();
                m.set_keys_show(keys(&c.popover_key).into());
                m.set_keys_settings(keys(&c.settings_key).into());
            }
            self.show_switches(m, &status);
            m.set_current(if by_keyboard { 0 } else { -1 });
            platform::place_by_icon(m.window(), MENU_SIZE, icon);
            platform::show_panel(m.window());
            m.invoke_take_keys();
        }
    }

    fn show_switches(&self, m: &TrayMenu, s: &Status) {
        m.set_muted(s.muted);
        m.set_muted_until(t!("until {}", fmt_time(self.links.alerts.muted_until())).into());
        m.set_privacy(s.privacy);
    }

    fn hide_menu(&self) {
        self.closing.stop();
        if let Some(m) = self.menu.borrow().as_ref().filter(|m| m.window().is_visible()) {
            let _ = m.hide();
        }
    }

    fn chosen(self: &Rc<Self>, row: i32) {
        tracing::info!("tray menu: {row}");
        match row {
            0 => {
                self.hide_menu();
                if let Some(p) = self.links.popover.upgrade() {
                    // The right click that opened the menu may have just hidden it.
                    platform::forget_focus_loss();
                    platform::toggle_popover(&p, tray::last_rect());
                }
            }
            1 => {
                self.hide_menu();
                if let Some(s) = self.links.settings.upgrade() {
                    platform::show_and_focus(s.window());
                }
            }
            2 | 3 => {
                if row == 2 {
                    let now = jiff::Timestamp::now().as_second();
                    let muted = self.links.alerts.muted_until() > now;
                    self.links.alerts.set_muted_until(if muted { 0 } else { now + MUTE_SECS });
                } else {
                    let on = self.links.config.borrow().privacy_mode;
                    (self.links.on_privacy)(!on);
                }
                tray::request_refresh();
                let status = self.status();
                if let Some(m) = self.menu.borrow().as_ref() {
                    self.show_switches(m, &status);
                }
                let me = Rc::downgrade(self);
                self.closing.start(TimerMode::SingleShot, Duration::from_millis(SWITCH_MS), move || {
                    if let Some(p) = me.upgrade() {
                        p.hide_menu();
                    }
                });
            }
            _ => {
                self.hide_menu();
                let _ = slint::quit_event_loop();
            }
        }
    }

    /// Theme and animations as chosen in the settings.
    fn dress<'a, T: ComponentHandle>(&self, w: &'a T)
    where
        Theme<'a>: slint::Global<'a, T>,
        Motion<'a>: slint::Global<'a, T>,
    {
        let c = self.links.config.borrow();
        w.global::<Theme>().set_mode(c.appearance.to_mode());
        w.global::<Motion>().set_reduced(c.reduce_motion || platform::system_reduces_motion());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tray::{countdown, Countdown, NextEvent};

    const NOW: i64 = 1_000_000;

    fn status(secs: i64) -> Status {
        Status { next: Some(NextEvent { countdown: countdown(secs), title: "Product sync".into(), start: NOW + secs }), counting: true, ..Default::default() }
    }

    fn shown(s: &Status) -> (String, &'static str, i32, String) {
        let c = card(s, NOW);
        (c.badge, c.symbol, c.tone, c.when)
    }

    #[test]
    fn the_square_and_the_time_follow_the_urgency() {
        assert_eq!(shown(&status(7800)), ("2h".into(), "", 0, "in 2h 10m".into()));
        assert_eq!(shown(&status(540)), ("9m".into(), "", 1, "in 9m".into()));
        assert_eq!(shown(&status(45)), ("<1m".into(), "", 2, "in 45 s".into()));
        assert_eq!(shown(&status(-180)), ("!".into(), "", 2, "started 3m ago".into()));
    }

    #[test]
    fn a_joined_meeting_is_in_progress() {
        let mut s = status(-600);
        s.next.as_mut().unwrap().countdown = Countdown { text: String::new(), urgency: Urgency::Joined };
        assert_eq!(shown(&s), (String::new(), "check", 3, "in progress".into()));
    }

    #[test]
    fn silence_comes_first_and_is_said() {
        let mut s = status(2700);
        s.quiet_until = Some("08:00".into());
        assert_eq!(card(&s, NOW).statuses, [("moon", "Quiet hours until 08:00".to_string(), false)]);
        s.muted = true;
        s.hint = Some("Last sync 2h ago".into());
        let c = card(&s, NOW);
        assert_eq!((c.symbol, c.tone, c.badge.as_str(), c.title.as_str()), ("pause", 4, "", "Product sync"));
        assert_eq!(c.statuses, [("pause", "Alerts muted".to_string(), false), ("alert", "Last sync 2h ago".to_string(), true)]);
    }

    #[test]
    fn privacy_mode_shows_the_eye_blue_or_orange() {
        for (secs, tone) in [(2700, 0), (540, 0), (45, 2)] {
            let s = Status { privacy: true, ..status(secs) };
            assert_eq!((card(&s, NOW).symbol, card(&s, NOW).tone), ("eyeoff", tone));
        }
    }

    #[test]
    fn no_event_and_no_countdown_are_not_the_same() {
        let mut s = Status { counting: true, ..Default::default() };
        assert_eq!(card(&s, NOW).when, "Nothing scheduled.");
        s.counting = false;
        assert_eq!(card(&s, NOW), Card::default(), "only the name");
    }

    #[test]
    fn keys_that_cannot_work_are_not_shown() {
        assert_eq!(keys("ctrl+alt+o"), "Ctrl + Alt + O");
        assert_eq!(keys(""), "");
        assert_eq!(keys("o"), "");
    }
}
