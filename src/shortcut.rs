//! Global shortcuts for the alert: one set of modifier keys plus one key per action.
//!
//! The modifiers are always Ctrl, Alt or Shift combinations (never a bare key), so a key typed in
//! another app can't trigger an action by accident.

/// The modifier sets offered in Settings. The first is the default.
pub const MODIFIERS: [&str; 3] = ["Ctrl+Alt", "Ctrl+Shift", "Alt+Shift"];

/// The keys offered in Settings, in display order.
pub const KEYS: [&str; 52] = [
    "Enter", "Esc", "Space", "Tab", "Up", "Down", "Left", "Right", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z", "0", "1", "2", "3",
    "4", "5", "6", "7", "8", "9", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8",
];

/// What a shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Join,
    Snooze,
    Close,
}

impl Action {
    pub const ALL: [Action; 3] = [Action::Join, Action::Snooze, Action::Close];

    /// Stable number used as the hotkey id.
    pub fn id(self) -> i32 {
        match self {
            Action::Join => 1,
            Action::Snooze => 2,
            Action::Close => 3,
        }
    }

    pub fn from_id(id: i32) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.id() == id)
    }
}

/// Windows modifier flags (`MOD_ALT`, `MOD_CONTROL`, `MOD_SHIFT`) for a name from `MODIFIERS`.
pub fn modifier_flags(name: &str) -> Option<u32> {
    let mut flags = 0;
    for part in name.split('+') {
        flags |= match part {
            "Alt" => 0x1,
            "Ctrl" => 0x2,
            "Shift" => 0x4,
            _ => return None,
        };
    }
    // A bare Shift would be typed text.
    (flags & 0x3 != 0).then_some(flags)
}

/// Windows virtual-key code for a name from `KEYS`.
pub fn virtual_key(name: &str) -> Option<u32> {
    let named = match name {
        "Enter" => Some(0x0D),
        "Esc" => Some(0x1B),
        "Space" => Some(0x20),
        "Tab" => Some(0x09),
        "Left" => Some(0x25),
        "Up" => Some(0x26),
        "Right" => Some(0x27),
        "Down" => Some(0x28),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let mut chars = name.chars();
    let first = chars.next()?;
    if name.len() == 1 && (first.is_ascii_uppercase() || first.is_ascii_digit()) {
        return Some(first as u32);
    }
    // F1 to F8 are 0x70 + n - 1.
    let n: u32 = name.strip_prefix('F')?.parse().ok()?;
    (1..=8).contains(&n).then_some(0x70 + n - 1)
}

/// The three keys of a configuration, if they are all valid and different from one another.
pub fn bindings(modifiers: &str, join: &str, snooze: &str, close: &str) -> Option<Vec<(Action, u32, u32)>> {
    let flags = modifier_flags(modifiers)?;
    let keys = [(Action::Join, join), (Action::Snooze, snooze), (Action::Close, close)];
    let mut out = Vec::new();
    for (action, key) in keys {
        if out.iter().any(|&(_, _, vk)| Some(vk) == virtual_key(key)) {
            return None;
        }
        out.push((action, flags, virtual_key(key)?));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_offered_key_and_modifier_set_is_valid() {
        assert!(KEYS.iter().all(|k| virtual_key(k).is_some()));
        assert!(MODIFIERS.iter().all(|m| modifier_flags(m).is_some()));
    }

    #[test]
    fn keys_map_to_windows_codes() {
        assert_eq!(virtual_key("Enter"), Some(0x0D));
        assert_eq!(virtual_key("S"), Some(0x53));
        assert_eq!(virtual_key("7"), Some(0x37));
        assert_eq!(virtual_key("F3"), Some(0x72));
        assert_eq!(virtual_key("s"), None);
        assert_eq!(virtual_key("F9"), None);
    }

    #[test]
    fn modifiers_need_ctrl_or_alt() {
        assert_eq!(modifier_flags("Ctrl+Alt"), Some(0x3));
        assert_eq!(modifier_flags("Alt+Shift"), Some(0x5));
        assert_eq!(modifier_flags("Shift"), None);
        assert_eq!(modifier_flags("Win+Alt"), None);
        assert_eq!(modifier_flags(""), None);
    }

    #[test]
    fn two_actions_cannot_share_a_key() {
        assert!(bindings("Ctrl+Alt", "Enter", "S", "Esc").is_some());
        assert!(bindings("Ctrl+Alt", "S", "S", "Esc").is_none());
        assert!(bindings("Ctrl+Alt", "Enter", "S", "nope").is_none());
    }

    #[test]
    fn actions_round_trip_through_their_id() {
        for a in Action::ALL {
            assert_eq!(Action::from_id(a.id()), Some(a));
        }
        assert_eq!(Action::from_id(9), None);
    }
}
