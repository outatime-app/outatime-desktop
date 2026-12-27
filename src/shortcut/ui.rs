//! The Shortcuts page of the settings: a field per action that listens for the keys.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};

use crate::alerts::Alerts;
use crate::config::Config;
use crate::shortcut::hotkeys;
use crate::shortcut::{Capture, Combo, Problem, Step};
use crate::t;
use crate::ui::{SettingsWindow, ShortcutItem, TrayPopover};

/// How often the keyboard is looked at while a field listens.
const POLL: Duration = Duration::from_millis(30);

/// Join, Snooze, Close, the popover, Settings and join from anywhere.
const FIELDS: usize = 6;

fn saved(c: &Config, i: usize) -> &str {
    match i {
        0 => &c.alert_join_key,
        1 => &c.alert_snooze_key,
        2 => &c.alert_close_key,
        3 => &c.popover_key,
        4 => &c.settings_key,
        _ => &c.join_next_key,
    }
}

/// An empty text turns the shortcut off.
fn set_saved(c: &mut Config, i: usize, text: String) {
    match i {
        0 => c.alert_join_key = text,
        1 => c.alert_snooze_key = text,
        2 => c.alert_close_key = text,
        3 => c.popover_key = text,
        4 => c.settings_key = text,
        _ => c.join_next_key = text,
    }
}

/// Why a combination can't be used, in words.
fn problem_note(p: Problem) -> String {
    match p {
        Problem::NeedsModifier => t!("Needs Ctrl or Alt"),
        Problem::Reserved => t!("Reserved by Windows"),
    }
}

fn action_name(i: usize) -> String {
    match i {
        0 => t!("Join the meeting"),
        1 => t!("Snooze"),
        2 => t!("Close"),
        3 => t!("Open Outatime"),
        4 => t!("Open settings"),
        _ => t!("Join the next meeting"),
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
                Some(Err(p)) => problem_note(p),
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
    /// Its preview shows the keys on an alert.
    settings: slint::Weak<SettingsWindow>,
}

impl Shortcuts {
    fn show_keys(&self) {
        if let Some(s) = self.settings.upgrade() {
            crate::ui::samples::keys(&s, &self.config.borrow());
        }
    }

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

    /// The action keeps no combination until another one is typed, or the default is put back.
    fn turn_off(&self, i: usize) {
        {
            let mut c = self.config.borrow_mut();
            set_saved(&mut c, i, String::new());
            c.save();
        }
        self.edit(i, |it| {
            it.combo = "".into();
            it.note = "".into();
            it.warn = false;
        });
        self.show_keys();
    }

    /// Why a combination can't be given to action `i`, if it can't.
    fn problem(&self, i: usize, combo: &Combo) -> Option<String> {
        if let Err(p) = combo.check() {
            return Some(problem_note(p));
        }
        let c = self.config.borrow();
        if let Some(j) = (0..FIELDS).find(|&j| j != i && Combo::parse(saved(&c, j)).as_ref() == Some(combo)) {
            return Some(t!("Already used for {}", action_name(j)));
        }
        drop(c);
        let free = combo.vk().is_none_or(|vk| self.alerts.hotkey_is_free(combo.flags(), vk));
        (!free).then(|| t!("Taken by another app"))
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
            set_saved(&mut c, i, combo.saved());
            c.save();
        }
        self.edit(i, |it| {
            it.combo = combo.shown().into();
            it.note = "".into();
            it.warn = false;
        });
        self.show_keys();
    }

    /// When the page opens: warn about a saved combination another app has taken since.
    fn check_taken(&self) {
        // The other combinations are held by this app, so they can't be probed.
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
    let settings = s.as_weak();
    let ui = Rc::new(Shortcuts { config, alerts, model, listening: RefCell::new(None), timer: Timer::default(), settings: settings.clone() });
    let weak = Rc::downgrade(&ui);
    ui.timer.start(TimerMode::Repeated, POLL, move || {
        if let Some(ui) = weak.upgrade() {
            ui.tick();
        }
    });
    // The popover shortcut works from any window; the alerts' listener watches for it.
    let popover = popover.as_weak();
    ui.alerts.on_popover_shortcut(move || {
        if let Some(p) = popover.upgrade() {
            crate::platform::toggle_popover(&p, crate::ui::tray::last_rect());
        }
    });
    ui.alerts.on_settings_shortcut(move || {
        if let Some(s) = settings.upgrade() {
            crate::platform::show_and_focus(s.window());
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
    s.on_shortcut_off(move |i| {
        me.stop();
        me.turn_off(i as usize);
    });
    let me = ui.clone();
    s.on_shortcuts_requested(move || {
        me.stop();
        me.model.set_vec(items(&me.config.borrow()));
        me.check_taken();
        me.show_keys();
    });
}
