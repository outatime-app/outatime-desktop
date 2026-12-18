//! A small note near the tray when an account keeps failing to sync.
//!
//! The sync service says so once per run of failures (see `sync::FailTracker`). The note never
//! takes focus, stays 30 seconds (it waits while the mouse is over it) and offers to retry, or to
//! sign in again when the sign-in expired.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use slint::ComponentHandle;

use crate::config::Config;
use crate::providers::sync::{Cmd, Service};
use crate::alerts::toast::Countdown;
use crate::ui::{SettingsWindow, SyncToast, Theme};
use crate::{platform, t, ui::tray};

const SHOW_FOR: Duration = Duration::from_secs(30);

/// An account that can't sync.
#[derive(Debug, Clone, PartialEq)]
pub struct Failing {
    pub id: i64,
    pub title: String,
    pub reason: String,
    pub reauth: bool,
}

/// The texts of the note for these accounts: heading, body and the main button.
pub fn texts(failing: &[Failing]) -> (String, String, String) {
    match failing {
        [] => (String::new(), String::new(), String::new()),
        [one] => {
            let heading = if one.reauth { t!("Sign-in expired") } else { t!("Calendar sync problem") };
            let action = if one.reauth { t!("Sign in again") } else { t!("Retry now") };
            (heading, format!("{}: {}", one.title, one.reason), action)
        }
        many => {
            let names: Vec<&str> = many.iter().map(|f| f.title.as_str()).collect();
            (t!("{} accounts can’t sync", many.len()), names.join(", "), t!("Retry now"))
        }
    }
}

thread_local! {
    static ALERT: RefCell<Option<Rc<SyncAlert>>> = const { RefCell::new(None) };
}

/// Tell the note about an account that fails (call on the UI thread).
pub fn report(f: Failing) {
    if let Some(a) = ALERT.with(|a| a.borrow().clone()) {
        a.show(f);
    }
}

pub struct SyncAlert {
    toast: SyncToast,
    settings: slint::Weak<SettingsWindow>,
    service: Rc<Service>,
    config: Rc<RefCell<Config>>,
    failing: RefCell<Vec<Failing>>,
    countdown: Countdown,
    me: Weak<SyncAlert>,
}

/// Create the note and make `report` reach it.
pub fn attach(settings: &SettingsWindow, service: Rc<Service>, config: Rc<RefCell<Config>>) {
    let toast = SyncToast::new().expect("create sync note");
    let a = Rc::new_cyclic(|me| SyncAlert { toast, settings: settings.as_weak(), service, config, failing: RefCell::new(Vec::new()), countdown: Countdown::new(SHOW_FOR), me: me.clone() });
    let on = |f: fn(&SyncAlert)| {
        let weak = a.me.clone();
        move || {
            if let Some(a) = weak.upgrade() {
                f(&a);
            }
        }
    };
    a.toast.on_act(on(SyncAlert::act));
    a.toast.on_settings(on(SyncAlert::open_settings));
    a.toast.on_dismiss(on(SyncAlert::hide));
    ALERT.with(|slot| *slot.borrow_mut() = Some(a));
}

impl SyncAlert {
    fn show(&self, f: Failing) {
        if !self.config.borrow().sync_error_notice {
            return;
        }
        {
            let mut list = self.failing.borrow_mut();
            // While it is up, one more account joins the list instead of replacing the first.
            if !self.toast.window().is_visible() {
                list.clear();
            }
            list.retain(|x| x.id != f.id);
            list.push(f);
        }
        let (heading, body, action) = texts(&self.failing.borrow());
        self.toast.set_heading(heading.into());
        self.toast.set_body(body.into());
        self.toast.set_action(action.into());
        self.toast.global::<Theme>().set_mode(self.config.borrow().appearance.to_mode());
        if !self.toast.window().is_visible() {
            platform::show_toast(self.toast.window(), tray::last_rect());
        }
        self.countdown.start(&self.toast, SyncToast::set_progress);
    }

    fn hide(&self) {
        self.countdown.stop();
        let _ = self.toast.hide();
    }

    /// Sign in again (one account whose sign-in expired), or try the failing ones now.
    fn act(&self) {
        let list = self.failing.borrow().clone();
        match list.as_slice() {
            [one] if one.reauth => self.service.send(Cmd::Reconnect(one.id)),
            many => {
                for f in many.iter().filter(|f| !f.reauth) {
                    self.service.send(Cmd::SyncAccount(f.id));
                }
            }
        }
        self.hide();
    }

    fn open_settings(&self) {
        if let Some(s) = self.settings.upgrade() {
            s.set_page(0);
            platform::show_and_focus(s.window());
        }
        self.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(id: i64, title: &str, reauth: bool) -> Failing {
        Failing { id, title: title.into(), reason: "network error".into(), reauth }
    }

    #[test]
    fn one_account_names_it_and_the_reason() {
        let (_, body, _) = texts(&[f(1, "me@x.com", false)]);
        assert_eq!(body, "me@x.com: network error");
    }

    #[test]
    fn several_accounts_are_counted_and_listed() {
        let (heading, body, _) = texts(&[f(1, "a@x.com", false), f(2, "b@x.com", false)]);
        assert!(heading.contains('2'));
        assert_eq!(body, "a@x.com, b@x.com");
    }

    #[test]
    fn an_expired_sign_in_offers_to_sign_in_again() {
        let (_, _, action) = texts(&[f(1, "a@x.com", true)]);
        let (_, _, retry) = texts(&[f(1, "a@x.com", false)]);
        assert_ne!(action, retry);
    }
}
