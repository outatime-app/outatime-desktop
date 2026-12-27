//! Global shortcuts of the alert: a combination of modifier keys and one key per action, typed
//! by the user in Settings by pressing the keys.
//!
//! A combination always needs Ctrl or Alt, never a bare key, so a key typed in another app can't
//! trigger an action by accident.

pub mod ui;
pub mod hotkeys;

use std::sync::OnceLock;

use crate::config::Config;

/// What a shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Join,
    Snooze,
    Close,
    /// Open or close the tray popover (always registered, not part of the alert).
    Popover,
    /// Open the Settings window (always registered, not part of the alert).
    Settings,
    /// Join the meeting running or coming up, with or without an alert (always registered).
    JoinNext,
}

impl Action {
    /// Those of an alert, registered only while one is on screen.
    pub const ALERT: [Action; 3] = [Action::Join, Action::Snooze, Action::Close];
    /// All of them, in the order of the fields in Settings.
    pub const ALL: [Action; 6] = [Action::Join, Action::Snooze, Action::Close, Action::Popover, Action::Settings, Action::JoinNext];

    /// Stable number used as the hotkey id.
    pub fn id(self) -> i32 {
        match self {
            Action::Join => 1,
            Action::Snooze => 2,
            Action::Close => 3,
            Action::Popover => 4,
            Action::Settings => 5,
            Action::JoinNext => 6,
        }
    }

    pub fn from_id(id: i32) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.id() == id)
    }

    /// Its combination as the settings keep it; empty when it is off.
    pub fn saved(self, c: &Config) -> &str {
        match self {
            Action::Join => &c.alert_join_key,
            Action::Snooze => &c.alert_snooze_key,
            Action::Close => &c.alert_close_key,
            Action::Popover => &c.popover_key,
            Action::Settings => &c.settings_key,
            Action::JoinNext => &c.join_next_key,
        }
    }

    pub fn save(self, c: &mut Config, text: String) {
        *match self {
            Action::Join => &mut c.alert_join_key,
            Action::Snooze => &mut c.alert_snooze_key,
            Action::Close => &mut c.alert_close_key,
            Action::Popover => &mut c.popover_key,
            Action::Settings => &mut c.settings_key,
            Action::JoinNext => &mut c.join_next_key,
        } = text;
    }

    pub fn name(self) -> String {
        match self {
            Action::Join => crate::t!("Join the meeting"),
            Action::Snooze => crate::t!("Snooze"),
            Action::Close => crate::t!("Close"),
            Action::Popover => crate::t!("Open Outatime"),
            Action::Settings => crate::t!("Open settings"),
            Action::JoinNext => crate::t!("Join the next meeting"),
        }
    }
}

/// The keys a shortcut may use, with their Windows virtual-key codes.
pub fn catalog() -> &'static [(String, u32)] {
    static KEYS: OnceLock<Vec<(String, u32)>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let mut v: Vec<(String, u32)> = Vec::new();
        for (name, vk) in [("Enter", 0x0D), ("Esc", 0x1B), ("Space", 0x20), ("Tab", 0x09), ("Backspace", 0x08), ("Insert", 0x2D), ("Delete", 0x2E), ("Home", 0x24), ("End", 0x23), ("PageUp", 0x21), ("PageDown", 0x22), ("Left", 0x25), ("Up", 0x26), ("Right", 0x27), ("Down", 0x28)] {
            v.push((name.to_string(), vk));
        }
        v.extend((b'A'..=b'Z').map(|c| ((c as char).to_string(), c as u32)));
        v.extend((b'0'..=b'9').map(|c| ((c as char).to_string(), c as u32)));
        v.extend((1..=24u32).map(|n| (format!("F{n}"), 0x70 + n - 1)));
        v
    })
}

/// A combination such as Ctrl+Alt+Enter.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// A name from `catalog()`.
    pub key: String,
}

/// Why a combination can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// It has neither Ctrl nor Alt.
    NeedsModifier,
    /// Windows keeps it for itself.
    Reserved,
}

/// Combinations Windows handles before any app can see them.
const RESERVED: [&str; 6] = ["Alt+F4", "Alt+Tab", "Alt+Esc", "Ctrl+Esc", "Ctrl+Shift+Esc", "Ctrl+Alt+Delete"];

impl Combo {
    /// "Ctrl+Alt+Enter" (the way it is saved); `None` when it is not a known combination.
    pub fn parse(text: &str) -> Option<Combo> {
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let (key, mods) = parts.split_last()?;
        let key = catalog().iter().find(|(n, _)| n.eq_ignore_ascii_case(key))?.0.clone();
        let mut c = Combo { key, ..Combo::default() };
        for m in mods {
            let flag = match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => &mut c.ctrl,
                "alt" => &mut c.alt,
                "shift" => &mut c.shift,
                "win" => &mut c.win,
                _ => return None,
            };
            if *flag {
                return None;
            }
            *flag = true;
        }
        Some(c)
    }

    fn parts(&self) -> Vec<&str> {
        let mut p = Vec::new();
        for (on, name) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.win, "Win")] {
            if on {
                p.push(name);
            }
        }
        p.push(&self.key);
        p
    }

    /// "Ctrl+Alt+Enter".
    pub fn saved(&self) -> String {
        self.parts().join("+")
    }

    /// "Ctrl + Alt + Enter".
    pub fn shown(&self) -> String {
        self.parts().join(" + ")
    }

    /// The modifiers alone: "Ctrl + Alt".
    pub fn modifiers_shown(&self) -> String {
        let p = self.parts();
        p[..p.len() - 1].join(" + ")
    }

    /// Windows flags: `MOD_ALT` 1, `MOD_CONTROL` 2, `MOD_SHIFT` 4, `MOD_WIN` 8.
    pub fn flags(&self) -> u32 {
        u32::from(self.alt) | u32::from(self.ctrl) << 1 | u32::from(self.shift) << 2 | u32::from(self.win) << 3
    }

    pub fn vk(&self) -> Option<u32> {
        catalog().iter().find(|(n, _)| *n == self.key).map(|(_, vk)| *vk)
    }

    pub fn check(&self) -> Result<(), Problem> {
        if !(self.ctrl || self.alt) {
            return Err(Problem::NeedsModifier);
        }
        if RESERVED.contains(&self.saved().as_str()) {
            return Err(Problem::Reserved);
        }
        Ok(())
    }
}

/// The hotkeys to register for the three saved combinations. A combination that is unusable, or
/// that repeats an earlier one, is left out.
pub fn bindings(saved: [&str; 3]) -> Vec<(Action, u32, u32)> {
    let mut out: Vec<(Action, u32, u32)> = Vec::new();
    for (action, text) in Action::ALERT.into_iter().zip(saved) {
        let Some(c) = Combo::parse(text).filter(|c| c.check().is_ok()) else { continue };
        let Some(vk) = c.vk() else { continue };
        if !out.iter().any(|&(_, f, k)| f == c.flags() && k == vk) {
            out.push((action, c.flags(), vk));
        }
    }
    out
}

/// The hotkey of an action that works at any time, if its saved combination can be used.
pub fn always_on_binding(action: Action, saved: &str) -> Option<(Action, u32, u32)> {
    let c = Combo::parse(saved).filter(|c| c.check().is_ok())?;
    Some((action, c.flags(), c.vk()?))
}

/// What the alert shows about the shortcuts.
#[derive(Debug, PartialEq, Eq)]
pub enum Captions {
    /// The combinations in use share their modifiers: the buttons show only the key, and a line at
    /// the bottom names the modifiers.
    Shared { keys: [String; 3], modifiers: String },
    /// They differ (too long for the buttons): the buttons show nothing and a line at the bottom
    /// lists the whole combinations, in the order Join, Snooze, Close.
    /// One that is off is empty, here and above.
    Listed([String; 3]),
}

pub fn captions(saved: [&str; 3]) -> Captions {
    let combos: Vec<Option<Combo>> = saved.iter().map(|s| Combo::parse(s)).collect();
    let modifiers: Vec<String> = combos.iter().flatten().map(Combo::modifiers_shown).collect();
    let same = !modifiers.is_empty() && modifiers.iter().all(|m| *m == modifiers[0]);
    let text = |i: usize, f: fn(&Combo) -> String| combos[i].as_ref().map(f).unwrap_or_default();
    if same {
        Captions::Shared { keys: [text(0, |c| c.key.clone()), text(1, |c| c.key.clone()), text(2, |c| c.key.clone())], modifiers: modifiers[0].clone() }
    } else {
        Captions::Listed([text(0, Combo::shown), text(1, Combo::shown), text(2, Combo::shown)])
    }
}

/// The line at the bottom of an alert and the keys on its buttons (Join, Snooze, Close).
pub fn alert_captions(c: &crate::config::Config) -> (String, [String; 3]) {
    match captions([&c.alert_join_key, &c.alert_snooze_key, &c.alert_close_key]) {
        Captions::Shared { keys, modifiers } => (crate::t!("Hold {} and press the key shown on a button", modifiers), keys),
        Captions::Listed(combos) => {
            let names = [crate::t!("Join"), crate::t!("Snooze"), crate::t!("Close")];
            let used: Vec<String> = names.iter().zip(&combos).filter(|(_, c)| !c.is_empty()).map(|(name, c)| format!("{name}: {c}")).collect();
            (used.join("   ·   "), Default::default())
        }
    }
}

/// The keys held down right now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: Option<String>,
}

impl Held {
    fn nothing(&self) -> bool {
        !(self.ctrl || self.alt || self.shift || self.win || self.key.is_some())
    }

    fn mods_only(&self) -> bool {
        !(self.ctrl || self.alt || self.shift || self.win)
    }
}

/// What the user is doing while a field waits for a combination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Nothing to show yet.
    Waiting,
    /// Keys are down: the text to show, such as "Ctrl + Alt + …".
    Live(String),
    /// Every key was released: this is the combination.
    Done(Combo),
    /// Esc alone.
    Cancel,
    /// Backspace alone: back to the default.
    Reset,
}

/// Follows the keys while a field is recording. The fullest combination with a real key becomes
/// the result once everything is released; keys already down when recording starts are ignored.
#[derive(Debug, Default)]
pub struct Capture {
    ready: bool,
    best: Option<Combo>,
}

impl Capture {
    pub fn feed(&mut self, held: &Held) -> Step {
        if !self.ready {
            self.ready = held.nothing();
            return Step::Waiting;
        }
        if held.nothing() {
            return self.best.take().map_or(Step::Waiting, Step::Done);
        }
        let Some(key) = &held.key else {
            let combo = Combo { ctrl: held.ctrl, alt: held.alt, shift: held.shift, win: held.win, key: "…".into() };
            return Step::Live(combo.shown());
        };
        if held.mods_only() {
            match key.as_str() {
                "Esc" => return Step::Cancel,
                "Backspace" => return Step::Reset,
                _ => {}
            }
        }
        let combo = Combo { ctrl: held.ctrl, alt: held.alt, shift: held.shift, win: held.win, key: key.clone() };
        let shown = combo.shown();
        // Letting go of a modifier before the key doesn't change the result: the fullest one counts.
        let weight = |c: &Combo| u8::from(c.ctrl) + u8::from(c.alt) + u8::from(c.shift) + u8::from(c.win);
        if self.best.as_ref().is_none_or(|b| b.key != combo.key || weight(&combo) >= weight(b)) {
            self.best = Some(combo);
        }
        Step::Live(shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(mods: &str, key: Option<&str>) -> Held {
        Held { ctrl: mods.contains('c'), alt: mods.contains('a'), shift: mods.contains('s'), win: mods.contains('w'), key: key.map(str::to_string) }
    }

    #[test]
    fn every_catalog_key_has_a_code_and_parses() {
        for (name, vk) in catalog() {
            assert!(*vk > 0);
            let c = Combo::parse(&format!("Ctrl+{name}")).unwrap();
            assert_eq!(c.key, *name);
            assert_eq!(c.vk(), Some(*vk));
        }
    }

    #[test]
    fn combinations_round_trip_and_ignore_case_and_order() {
        let c = Combo::parse("alt + CTRL + enter").unwrap();
        assert_eq!(c.saved(), "Ctrl+Alt+Enter");
        assert_eq!(c.shown(), "Ctrl + Alt + Enter");
        assert_eq!(c.modifiers_shown(), "Ctrl + Alt");
        assert_eq!(c.flags(), 0x3);
        assert_eq!(Combo::parse(&c.saved()), Some(c));
    }

    #[test]
    fn nonsense_does_not_parse() {
        for bad in ["", "Ctrl+", "Ctrl+Alt", "Ctrl+Ctrl+S", "Hyper+S", "Ctrl+Nope", "+S"] {
            assert_eq!(Combo::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_combination_needs_ctrl_or_alt_and_must_not_be_reserved() {
        assert_eq!(Combo::parse("Shift+S").unwrap().check(), Err(Problem::NeedsModifier));
        assert_eq!(Combo::parse("Win+S").unwrap().check(), Err(Problem::NeedsModifier));
        assert_eq!(Combo::parse("S").unwrap().check(), Err(Problem::NeedsModifier));
        assert_eq!(Combo::parse("Alt+F4").unwrap().check(), Err(Problem::Reserved));
        assert_eq!(Combo::parse("Ctrl+Shift+Esc").unwrap().check(), Err(Problem::Reserved));
        assert_eq!(Combo::parse("Ctrl+Win+S").unwrap().check(), Ok(()));
        assert_eq!(Combo::parse("Ctrl+Alt+Esc").unwrap().check(), Ok(()));
    }

    #[test]
    fn bindings_skip_unusable_and_repeated_combinations() {
        let b = bindings(["Ctrl+Alt+Enter", "Ctrl+Alt+S", "Ctrl+Alt+Esc"]);
        assert_eq!(b.iter().map(|x| x.0).collect::<Vec<_>>(), Action::ALERT);
        assert_eq!(b[1], (Action::Snooze, 0x3, 0x53));
        let b = bindings(["Ctrl+Alt+J", "ctrl+alt+j", "S"]);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].0, Action::Join);
    }

    #[test]
    fn settings_open_with_the_popover_combination_plus_shift() {
        let d = crate::config::Config::default();
        let popover = Combo::parse(&d.popover_key).unwrap();
        let settings = Combo::parse(&d.settings_key).unwrap();
        assert!(!popover.shift && settings.shift);
        assert_eq!((settings.ctrl, settings.alt, settings.win, &settings.key), (popover.ctrl, popover.alt, popover.win, &popover.key));
        assert!(settings.check().is_ok());
        let settings = always_on_binding(Action::Settings, &d.settings_key);
        assert_eq!(settings, Some((Action::Settings, 0x7, 0x4F)));
        assert_ne!(always_on_binding(Action::Popover, &d.popover_key).map(|b| (b.1, b.2)), settings.map(|b| (b.1, b.2)), "two different hotkeys");
        assert_eq!(Action::from_id(Action::Settings.id()), Some(Action::Settings));
    }

    #[test]
    fn the_popover_binding_needs_a_usable_combination() {
        let binding = |saved: &str| always_on_binding(Action::Popover, saved);
        assert_eq!(binding("Ctrl+Alt+S"), Some((Action::Popover, 0x3, 0x53)));
        assert_eq!(binding("S"), None, "a bare key is refused");
        assert_eq!(binding(""), None);
        assert_eq!(binding("nonsense"), None);
    }

    #[test]
    fn captions_show_the_key_when_the_modifiers_are_shared() {
        assert_eq!(captions(["Ctrl+Alt+Enter", "Ctrl+Alt+S", "Ctrl+Alt+Esc"]), Captions::Shared { keys: ["Enter".into(), "S".into(), "Esc".into()], modifiers: "Ctrl + Alt".into() });
        assert_eq!(captions(["Alt+E", "Alt+S", "Alt+C"]), Captions::Shared { keys: ["E".into(), "S".into(), "C".into()], modifiers: "Alt".into() });
        assert_eq!(captions(["Alt+E", "Alt+S", "Ctrl+Alt+C"]), Captions::Listed(["Alt + E".into(), "Alt + S".into(), "Ctrl + Alt + C".into()]));
    }

    #[test]
    fn a_shortcut_turned_off_leaves_the_others_as_they_are() {
        assert_eq!(captions(["Alt+E", "", "Alt+C"]), Captions::Shared { keys: ["E".into(), "".into(), "C".into()], modifiers: "Alt".into() });
        assert_eq!(bindings(["Alt+E", "", "Alt+C"]).iter().map(|b| b.0).collect::<Vec<_>>(), [Action::Join, Action::Close]);
        let config = |join: &str, snooze: &str, close: &str| crate::config::Config { alert_join_key: join.into(), alert_snooze_key: snooze.into(), alert_close_key: close.into(), ..Default::default() };
        let (hint, keys) = alert_captions(&config("Alt+E", "", "Ctrl+C"));
        assert_eq!((hint.as_str(), keys), ("Join: Alt + E   ·   Close: Ctrl + C", Default::default()));
        assert_eq!(alert_captions(&config("", "", "")), Default::default(), "all off: nothing is written");
    }

    #[test]
    fn recording_gives_the_combination_once_everything_is_released() {
        let mut c = Capture::default();
        assert_eq!(c.feed(&held("", None)), Step::Waiting);
        assert_eq!(c.feed(&held("c", None)), Step::Live("Ctrl + …".into()));
        assert_eq!(c.feed(&held("ca", None)), Step::Live("Ctrl + Alt + …".into()));
        assert_eq!(c.feed(&held("ca", Some("J"))), Step::Live("Ctrl + Alt + J".into()));
        assert_eq!(c.feed(&held("c", Some("J"))), Step::Live("Ctrl + J".into()));
        // Letting go of Alt first does not change the result.
        assert_eq!(c.feed(&held("", None)), Step::Done(Combo::parse("Ctrl+Alt+J").unwrap()));
        assert_eq!(c.feed(&held("", None)), Step::Waiting);
    }

    #[test]
    fn keys_already_down_when_recording_starts_are_ignored() {
        let mut c = Capture::default();
        assert_eq!(c.feed(&held("", Some("Enter"))), Step::Waiting);
        assert_eq!(c.feed(&held("", None)), Step::Waiting);
        assert_eq!(c.feed(&held("a", Some("K"))), Step::Live("Alt + K".into()));
    }

    #[test]
    fn esc_cancels_and_backspace_resets_but_only_alone() {
        let mut c = Capture::default();
        c.feed(&held("", None));
        assert_eq!(c.feed(&held("", Some("Esc"))), Step::Cancel);
        let mut c = Capture::default();
        c.feed(&held("", None));
        assert_eq!(c.feed(&held("", Some("Backspace"))), Step::Reset);
        let mut c = Capture::default();
        c.feed(&held("", None));
        assert_eq!(c.feed(&held("ca", Some("Esc"))), Step::Live("Ctrl + Alt + Esc".into()));
    }
}
