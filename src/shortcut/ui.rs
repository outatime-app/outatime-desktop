//! The Shortcuts page of the settings: a field per action that listens for the keys.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};

use crate::alerts::Alerts;
use crate::config::Config;
use crate::shortcut::hotkeys;
use crate::shortcut::{Action, Capture, Combo, Problem, Step};
use crate::t;
use crate::ui::{SettingsWindow, ShortcutItem, TrayPopover};

/// How often the keyboard is looked at while a field listens.
const POLL: Duration = Duration::from_millis(30);

/// Why a combination can't be used, in words.
fn problem_note(p: Problem) -> String {
    match p {
        Problem::NeedsModifier => t!("Needs Ctrl or Alt"),
        Problem::Reserved => t!("Reserved by Windows"),
    }
}

/// The fields as the saved configuration shows them.
pub fn items(c: &Config) -> Vec<ShortcutItem> {
    Action::ALL
        .iter()
        .map(|a| {
            let combo = Combo::parse(a.saved(c));
            let shown = combo.as_ref().map_or_else(|| a.saved(c).to_string(), Combo::shown);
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

    fn start(self: &Rc<Self>, i: usize) {
        self.stop();
        let weak = Rc::downgrade(self);
        self.timer.start(TimerMode::Repeated, POLL, move || {
            if let Some(ui) = weak.upgrade() {
                ui.tick();
            }
        });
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
        self.timer.stop();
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
        if let Some(combo) = Combo::parse(Action::ALL[i].saved(&default)) {
            self.apply(i, &combo);
        }
    }

    /// The action keeps no combination until another one is typed, or the default is put back.
    fn turn_off(&self, i: usize) {
        {
            let mut c = self.config.borrow_mut();
            Action::ALL[i].save(&mut c, String::new());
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
        if let Some(other) = Action::ALL.into_iter().find(|&a| a != Action::ALL[i] && Combo::parse(a.saved(&c)).as_ref() == Some(combo)) {
            return Some(t!("Already used for {}", other.name()));
        }
        drop(c);
        let free = combo.vk().is_none_or(|vk| self.alerts.hotkey_is_free(combo.flags(), vk));
        (!free).then(|| t!("Taken by another app"))
    }

    fn apply(&self, i: usize, combo: &Combo) {
        // Putting back the combination it already has is always fine.
        let same = Combo::parse(Action::ALL[i].saved(&self.config.borrow())).as_ref() == Some(combo);
        if let Some(note) = (!same).then(|| self.problem(i, combo)).flatten() {
            self.edit(i, |it| {
                it.note = note.into();
                it.warn = true;
            });
            return;
        }
        {
            let mut c = self.config.borrow_mut();
            Action::ALL[i].save(&mut c, combo.saved());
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
        for (i, action) in Action::ALERT.into_iter().enumerate() {
            let Some(combo) = Combo::parse(action.saved(&self.config.borrow())) else { continue };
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
    // The popover shortcut works from any window; the alerts' listener watches for it.
    let popover = popover.as_weak();
    ui.alerts.on_popover_shortcut(move || {
        if let Some(p) = popover.upgrade() {
            crate::platform::toggle_popover(&p, crate::ui::tray::last_rect());
        }
    });
    ui.alerts.on_settings_shortcut(move || {
        if let Some(s) = settings.upgrade() {
            crate::platform::show_settings(&s);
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
