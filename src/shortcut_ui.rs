//! The Shortcuts section of the Alerts page: a field per action that listens for the keys.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};

use crate::alerts::Alerts;
use crate::config::Config;
use crate::hotkeys::{self, Hotkeys};
use crate::shortcut::{Action, Capture, Combo, Problem, Step};
use crate::t;
use crate::ui::{SettingsWindow, ShortcutItem, TrayPopover};

/// How often the keyboard is looked at while a field listens.
const POLL: Duration = Duration::from_millis(30);

/// Join, Snooze, Close and the popover.
const FIELDS: usize = 4;

fn saved(c: &Config, i: usize) -> &str {
    match i {
        0 => &c.alert_join_key,
        1 => &c.alert_snooze_key,
        2 => &c.alert_close_key,
        _ => &c.popover_key,
    }
}

fn set_saved(c: &mut Config, i: usize, combo: &Combo) {
    let text = combo.saved();
    match i {
        0 => c.alert_join_key = text,
        1 => c.alert_snooze_key = text,
        2 => c.alert_close_key = text,
        _ => c.popover_key = text,
    }
}

fn action_name(i: usize) -> String {
    match Action::from_index(i) {
        Some(Action::Join) => t!("Join the meeting"),
        Some(Action::Snooze) => t!("Snooze"),
        Some(Action::Close) => t!("Close"),
        _ => t!("Open Outatime"),
    }
}

/// The fields as the saved configuration shows them.
pub fn items(c: &Config) -> Vec<ShortcutItem> {
    (0..FIELDS)
        .map(|i| {
            let combo = Combo::parse(saved(c, i));
            let shown = combo.as_ref().map_or_else(|| saved(c, i).to_string(), Combo::shown);
            // A saved combination that can't work (an old or hand-edited file) says why.
            let note = match combo.as_ref().map(Combo::check) {
                Some(Err(Problem::NeedsModifier)) => t!("Needs Ctrl or Alt"),
                Some(Err(Problem::Reserved)) => t!("Reserved by Windows"),
                _ => String::new(),
            };
            ShortcutItem { combo: shown.into(), live: "".into(), capturing: false, warn: !note.is_empty(), note: note.into() }
        })
        .collect()
}

struct Shortcuts {
    config: Rc<RefCell<Config>>,
    alerts: Rc<Alerts>,
    model: Rc<VecModel<ShortcutItem>>,
    /// The field that is listening, and what it has seen so far.
    listening: RefCell<Option<(usize, Capture)>>,
    timer: Timer,
    timer_keys: Timer,
    /// Always on: opens the popover from anywhere.
    popover_keys: Hotkeys,
    popover: slint::Weak<TrayPopover>,
}

impl Shortcuts {
    fn edit(&self, i: usize, f: impl FnOnce(&mut ShortcutItem)) {
        if let Some(mut item) = self.model.row_data(i) {
            f(&mut item);
            self.model.set_row_data(i, item);
        }
    }

    fn start(&self, i: usize) {
        self.stop();
        *self.listening.borrow_mut() = Some((i, Capture::default()));
        self.edit(i, |it| {
            it.capturing = true;
            it.live = "".into();
            it.note = "".into();
            it.warn = false;
        });
    }

    /// Stop listening, whatever the reason.
    fn stop(&self) {
        if let Some((i, _)) = self.listening.borrow_mut().take() {
            self.edit(i, |it| {
                it.capturing = false;
                it.live = "".into();
            });
        }
    }

    fn tick(&self) {
        let step = match self.listening.borrow_mut().as_mut() {
            Some((i, capture)) => (*i, capture.feed(&hotkeys::held_keys())),
            None => return,
        };
        let (i, step) = step;
        match step {
            Step::Waiting => {}
            Step::Live(text) => self.edit(i, |it| it.live = text.into()),
            Step::Cancel => self.stop(),
            Step::Reset => {
                self.stop();
                self.reset(i);
            }
            Step::Done(combo) => {
                self.stop();
                self.apply(i, &combo);
            }
        }
    }

    fn reset(&self, i: usize) {
        let default = Config::default();
        if let Some(combo) = Combo::parse(saved(&default, i)) {
            self.apply(i, &combo);
        }
    }

    /// Why a combination can't be given to action `i`, if it can't.
    fn problem(&self, i: usize, combo: &Combo) -> Option<String> {
        match combo.check() {
            Err(Problem::NeedsModifier) => return Some(t!("Needs Ctrl or Alt")),
            Err(Problem::Reserved) => return Some(t!("Reserved by Windows")),
            Ok(()) => {}
        }
        let c = self.config.borrow();
        if let Some(j) = (0..FIELDS).find(|&j| j != i && Combo::parse(saved(&c, j)).as_ref() == Some(combo)) {
            return Some(t!("Already used for {}", action_name(j)));
        }
        drop(c);
        let free = combo.vk().is_none_or(|vk| self.alerts.hotkey_is_free(combo.flags(), vk));
        (!free).then(|| t!("Taken by another app"))
    }

    /// Register the popover shortcut as the configuration has it.
    fn rearm(&self) {
        let saved = saved(&self.config.borrow(), 3).to_string();
        self.popover_keys.set(Combo::parse(&saved).filter(|c| c.check().is_ok()).and_then(|c| c.vk().map(|vk| (Action::Popover, c.flags(), vk))).into_iter().collect());
    }

    fn apply(&self, i: usize, combo: &Combo) {
        // Putting back the combination it already has is always fine.
        let same = Combo::parse(saved(&self.config.borrow(), i)).as_ref() == Some(combo);
        if let Some(note) = (!same).then(|| self.problem(i, combo)).flatten() {
            self.edit(i, |it| {
                it.note = note.into();
                it.warn = true;
            });
            return;
        }
        {
            let mut c = self.config.borrow_mut();
            set_saved(&mut c, i, combo);
            c.save();
        }
        if i == 3 {
            self.rearm();
        }
        self.edit(i, |it| {
            it.combo = combo.shown().into();
            it.note = "".into();
            it.warn = false;
        });
    }

    /// When the page opens: warn about a saved combination another app has taken since.
    fn check_taken(&self) {
        // The popover's own combination is held by this app, so it can't be probed.
        for i in 0..3 {
            let Some(combo) = Combo::parse(saved(&self.config.borrow(), i)) else { continue };
            let Some(vk) = combo.vk() else { continue };
            if combo.check().is_ok() && !self.alerts.hotkey_is_free(combo.flags(), vk) {
                self.edit(i, |it| {
                    it.note = t!("Taken by another app").into();
                    it.warn = true;
                });
            }
        }
    }
}

pub fn attach(s: &SettingsWindow, popover: &TrayPopover, config: Rc<RefCell<Config>>, alerts: Rc<Alerts>) {
    let model = Rc::new(VecModel::from(items(&config.borrow())));
    s.set_shortcuts(ModelRc::from(model.clone()));
    let ui = Rc::new(Shortcuts { config, alerts, model, listening: RefCell::new(None), timer: Timer::default(), timer_keys: Timer::default(), popover_keys: Hotkeys::start(), popover: popover.as_weak() });
    ui.rearm();
    let weak = Rc::downgrade(&ui);
    ui.timer.start(TimerMode::Repeated, POLL, move || {
        if let Some(ui) = weak.upgrade() {
            ui.tick();
        }
    });
    // The popover shortcut works from any window, so look for it all the time.
    let weak = Rc::downgrade(&ui);
    ui.timer_keys.start(TimerMode::Repeated, Duration::from_millis(100), move || {
        let Some(ui) = weak.upgrade() else { return };
        if ui.popover_keys.pressed().is_empty() {
            return;
        }
        if let Some(p) = ui.popover.upgrade() {
            crate::platform::toggle_popover(&p, crate::tray::last_rect());
        }
    });
    // The window owns these handlers, so they keep the state alive; the timer only watches it.
    let me = ui.clone();
    s.on_shortcut_start(move |i| me.start(i as usize));
    let me = ui.clone();
    s.on_shortcut_cancel(move || me.stop());
    let me = ui.clone();
    s.on_shortcut_reset(move |i| {
        me.stop();
        me.reset(i as usize);
    });
    let me = ui.clone();
    s.on_shortcuts_requested(move || {
        me.stop();
        me.model.set_vec(items(&me.config.borrow()));
        me.rearm();
        me.check_taken();
    });
}
