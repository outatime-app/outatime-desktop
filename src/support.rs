//! A small "buy me a coffee" note near the tray, shown now and then after many alerts.
//!
//! It never takes focus, waits for a quiet moment (no alert on screen, no quiet hours, no
//! full-screen app), closes by itself after 15 seconds and can be turned off for good.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};

use crate::alerts::Alerts;
use crate::config::Config;
use crate::quiet::Quiet;
use crate::ui::{SupportToast, Theme};
use crate::{links, platform, tray};

pub const URL: &str = "https://buymeacoffee.com/mattesf";
/// The note first appears after this many alerts, then again every `EVERY`.
pub const FIRST_AT: u32 = 50;
const EVERY: u32 = 100;
const SHOW_FOR: Duration = Duration::from_secs(15);
const STEP: Duration = Duration::from_millis(100);
const CHECK_EVERY: Duration = Duration::from_secs(20);

/// Counts one more alert.
pub fn count_alert(c: &mut Config) {
    c.alerts_total = c.alerts_total.saturating_add(1);
}

/// True when the note should be shown as soon as the moment is calm.
pub fn due(c: &Config) -> bool {
    c.support_reminders && c.alerts_total >= c.support_at
}

/// Schedules the next note after this one, whatever the user does with it.
pub fn schedule_next(c: &mut Config) {
    c.support_at = c.alerts_total.saturating_add(EVERY);
}

/// The two lines of the note.
pub fn fill(toast: &SupportToast, alerts_total: u32) {
    toast.set_heading(crate::t!("Outatime has alerted you {} times", alerts_total).into());
    toast.set_body(crate::t!("If it keeps you on time, you can buy me a coffee. This won't show up often.").into());
}

pub struct Support {
    toast: SupportToast,
    config: Rc<RefCell<Config>>,
    alerts: Rc<Alerts>,
    check: Timer,
    tick: Timer,
    /// Milliseconds the note has been on screen with the mouse away from it.
    shown_ms: Cell<u32>,
    me: Weak<Support>,
}

impl Support {
    pub fn new(config: Rc<RefCell<Config>>, alerts: Rc<Alerts>) -> Rc<Support> {
        let toast = SupportToast::new().expect("create support note");
        let s = Rc::new_cyclic(|me| Support { toast, config, alerts, check: Timer::default(), tick: Timer::default(), shown_ms: Cell::new(0), me: me.clone() });
        let on = |f: fn(&Support)| {
            let weak = s.me.clone();
            move || {
                if let Some(s) = weak.upgrade() {
                    f(&s);
                }
            }
        };
        s.toast.on_support(on(Support::open));
        s.toast.on_later(on(Support::hide));
        s.toast.on_never(on(Support::turn_off));
        let weak = s.me.clone();
        s.check.start(TimerMode::Repeated, CHECK_EVERY, move || {
            if let Some(s) = weak.upgrade() {
                s.maybe_show();
            }
        });
        s
    }

    fn calm(&self) -> bool {
        let c = self.config.borrow();
        self.alerts.is_calm() && !Quiet::from_config(&c).is_muted(jiff::ZonedDateTime::now().datetime()) && !platform::fullscreen_busy()
    }

    fn maybe_show(&self) {
        if self.toast.window().is_visible() || !due(&self.config.borrow()) || !self.calm() {
            return;
        }
        let total = {
            let mut c = self.config.borrow_mut();
            // Decided before it appears: a crash or a quick close must not bring it back at once.
            schedule_next(&mut c);
            c.save();
            c.alerts_total
        };
        fill(&self.toast, total);
        self.toast.global::<Theme>().set_mode(self.config.borrow().appearance.to_mode());
        self.toast.set_progress(1.0);
        self.shown_ms.set(0);
        platform::show_toast(self.toast.window(), tray::last_rect());
        let weak = self.me.clone();
        self.tick.start(TimerMode::Repeated, STEP, move || {
            if let Some(s) = weak.upgrade() {
                s.step();
            }
        });
    }

    /// Advance the countdown bar; it waits while the mouse is over the note.
    fn step(&self) {
        if !self.toast.window().is_visible() {
            self.tick.stop();
            return;
        }
        if !platform::cursor_over(self.toast.window()) {
            self.shown_ms.set(self.shown_ms.get() + STEP.as_millis() as u32);
        }
        let left = 1.0 - self.shown_ms.get() as f32 / SHOW_FOR.as_millis() as f32;
        self.toast.set_progress(left.max(0.0));
        if left <= 0.0 {
            self.hide();
        }
    }

    fn hide(&self) {
        self.tick.stop();
        let _ = self.toast.hide();
    }

    fn open(&self) {
        links::open(URL);
        // Someone who clicked it has said thank you already; no more notes.
        self.turn_off();
    }

    fn turn_off(&self) {
        {
            let mut c = self.config.borrow_mut();
            c.support_reminders = false;
            c.save();
        }
        self.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_waits_for_many_alerts_then_every_hundred() {
        let mut c = Config::default();
        assert!(!due(&c));
        for _ in 0..FIRST_AT - 1 {
            count_alert(&mut c);
        }
        assert!(!due(&c));
        count_alert(&mut c);
        assert!(due(&c));
        schedule_next(&mut c);
        assert!(!due(&c));
        c.alerts_total += EVERY - 1;
        assert!(!due(&c));
        c.alerts_total += 1;
        assert!(due(&c));
    }

    #[test]
    fn turned_off_never_shows() {
        let mut c = Config { alerts_total: 10_000, ..Config::default() };
        c.support_reminders = false;
        assert!(!due(&c));
    }

    #[test]
    fn link_is_a_web_url() {
        assert!(links::is_web_url(URL));
    }
}
