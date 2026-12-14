//! Alerts and quiet-hours pages of the settings window: show the config, save edits, restore defaults.

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::config::{AlertPosition, AlertScreen, AlertSize, Config, Sound, LOUDER_STEPS, VOLUME_MAX, VOLUME_MIN};
use crate::platform::{self, MonitorInfo};
use crate::quiet::parse_hm;
use crate::ui::SettingsWindow;

/// Indices of the settings (`(name, page, description)`) that match every word of `query`, case
/// ignored. Matches in the name or the page come before those found only in the description.
pub fn search_matches(entries: &[(String, String, String)], query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let all_in = |hay: &str| words.iter().all(|w| hay.contains(w));
    let by_name = |(label, place, _): &(String, String, String)| all_in(&format!("{label} {place}").to_lowercase());
    let found: Vec<usize> = (0..entries.len()).filter(|&i| by_name(&entries[i])).collect();
    let in_text = (0..entries.len()).filter(|&i| !by_name(&entries[i]) && all_in(&format!("{} {} {}", entries[i].0, entries[i].1, entries[i].2).to_lowercase()));
    found.iter().copied().chain(in_text).collect()
}

/// Choices offered by the window, in display order.
pub const LEADS: [u32; 5] = [1, 2, 5, 10, 30];
pub const SNOOZES: [u32; 4] = [1, 2, 5, 10];
pub const FINALS: [u32; 4] = [0, 15, 30, 60];
pub const POSTPONES: [u32; 5] = [2, 5, 10, 15, 30];

/// Lead times (longest first) for the checked boxes of `LEADS`.
pub fn leads_from_flags(flags: &[bool]) -> Vec<u32> {
    let mut v: Vec<u32> = LEADS.iter().zip(flags).filter(|(_, &on)| on).map(|(&m, _)| m).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v
}

/// Add or remove `value`, then sort the list (shortest first, or longest first with `longest_first`).
pub fn set_member<T: Ord + Copy>(list: &mut Vec<T>, value: T, on: bool, longest_first: bool) {
    list.retain(|&v| v != value);
    if on {
        list.push(value);
    }
    list.sort_unstable();
    if longest_first {
        list.reverse();
    }
}

/// Same as `set_lead`, shortest first.
pub fn set_postpone(list: &mut Vec<u32>, value: u32, on: bool) {
    set_member(list, value, on, false);
}

fn flags(selected: &[u32], all: &[u32]) -> Vec<bool> {
    all.iter().map(|v| selected.contains(v)).collect()
}

/// Add or remove `value`, keeping the list sorted from the longest lead time to the shortest.
/// Values the window does not offer (edited by hand in the file) are kept.
pub fn set_lead(leads: &mut Vec<u32>, value: u32, on: bool) {
    set_member(leads, value, on, true);
}

fn index_of(options: &[u32], value: u32, fallback: usize) -> usize {
    options.iter().position(|&v| v == value).unwrap_or(fallback)
}

/// Fill the monitor list from the window's own screens and select the saved one.
pub fn show_monitors(s: &SettingsWindow, c: &Config, monitors: &[MonitorInfo]) {
    let labels: Vec<SharedString> = monitors.iter().enumerate().map(|(i, m)| m.label(i + 1).into()).collect();
    s.set_monitor_labels(ModelRc::new(VecModel::from(labels)));
    s.set_monitor_index(monitors.iter().position(|m| m.name == c.alert_monitor).unwrap_or(0) as i32);
}

fn show_alerts(s: &SettingsWindow, c: &Config) {
    s.set_show_index(c.alert_screen.index());
    s.set_position_index(c.alert_position.index());
    s.set_size_index(c.alert_size.index());
    s.set_postpone_on(ModelRc::new(VecModel::from(flags(&c.postpone_mins, &POSTPONES))));
    s.set_sound_index(c.sound.index());
    s.set_volume(c.volume as f32);
    s.set_fade_in(c.fade_in);
    s.set_louder(c.louder);
    s.set_boost_index(index_of(&LOUDER_STEPS, c.louder_step, 1) as i32);
    s.set_final_same(c.final_same);
    s.set_final_volume(c.final_volume as f32);
    s.set_final_fade_in(c.final_fade_in);
    s.set_final_louder(c.final_louder);
    s.set_final_boost_index(index_of(&LOUDER_STEPS, c.final_louder_step, 1) as i32);
    s.set_only_link(c.only_with_link);
    s.set_skip_all_day(c.skip_all_day);
    s.set_skip_declined(c.skip_declined);
    s.set_hold_fullscreen(c.hold_in_fullscreen);
    s.set_lead_on(ModelRc::new(VecModel::from(flags(&c.lead_minutes, &LEADS))));
    s.set_key_names(ModelRc::new(VecModel::from(crate::shortcut::KEYS.iter().map(|k| (*k).into()).collect::<Vec<slint::SharedString>>())));
    s.set_mod_index(crate::shortcut::MODIFIERS.iter().position(|m| *m == c.alert_modifiers).unwrap_or(0) as i32);
    s.set_join_key(c.alert_join_key.clone().into());
    s.set_snooze_key(c.alert_snooze_key.clone().into());
    s.set_close_key(c.alert_close_key.clone().into());
    s.set_snooze_index(index_of(&SNOOZES, c.snooze_minutes, 1) as i32);
    s.set_final_index(index_of(&FINALS, c.final_alert_secs, 2) as i32);
}

fn show_quiet(s: &SettingsWindow, c: &Config) {
    s.set_quiet_enabled(c.quiet_enabled);
    s.set_quiet_from(parse_hm(&c.quiet_from).unwrap_or(19 * 60) as i32);
    s.set_quiet_to(parse_hm(&c.quiet_to).unwrap_or(8 * 60) as i32);
    let days: Vec<bool> = (0..7u8).map(|d| c.quiet_days.contains(&d)).collect();
    s.set_quiet_days(ModelRc::new(VecModel::from(days)));
}

/// Put the saved values into the window.
pub fn show(s: &SettingsWindow, c: &Config) {
    show_alerts(s, c);
    show_quiet(s, c);
}

/// The three shortcut keys with `key` given to action `which`. If another action already had it,
/// that action takes the key `which` gave up, so no two actions ever share a key.
fn with_key(mut keys: [String; 3], which: usize, key: &str) -> [String; 3] {
    let old = std::mem::replace(&mut keys[which], key.to_string());
    for (i, other) in keys.iter_mut().enumerate() {
        if i != which && other == key {
            *other = old.clone();
        }
    }
    keys
}

/// Alerts and quiet settings back to their defaults.
pub fn reset_alerts(c: &mut Config) {
    let d = Config::default();
    c.lead_minutes = d.lead_minutes;
    c.final_alert_secs = d.final_alert_secs;
    c.snooze_minutes = d.snooze_minutes;
    c.alert_screen = d.alert_screen;
    c.alert_monitor = d.alert_monitor;
    c.alert_position = d.alert_position;
    c.alert_size = d.alert_size;
    c.postpone_mins = d.postpone_mins;
    c.sound = d.sound;
    c.volume = d.volume;
    c.fade_in = d.fade_in;
    c.louder = d.louder;
    c.louder_step = d.louder_step;
    c.final_same = d.final_same;
    c.final_volume = d.final_volume;
    c.final_fade_in = d.final_fade_in;
    c.final_louder = d.final_louder;
    c.final_louder_step = d.final_louder_step;
    c.only_with_link = d.only_with_link;
    c.skip_all_day = d.skip_all_day;
    c.skip_declined = d.skip_declined;
    c.hold_in_fullscreen = d.hold_in_fullscreen;
    c.alert_modifiers = d.alert_modifiers;
    c.alert_join_key = d.alert_join_key;
    c.alert_snooze_key = d.alert_snooze_key;
    c.alert_close_key = d.alert_close_key;
}

pub fn reset_quiet(c: &mut Config) {
    let d = Config::default();
    c.quiet_enabled = d.quiet_enabled;
    c.quiet_from = d.quiet_from;
    c.quiet_to = d.quiet_to;
    c.quiet_days = d.quiet_days;
}

/// Connect the pages to the shared config. General's restore is wired in `app.rs`, because it
/// also touches the theme and the autostart entry.
pub fn attach(s: &SettingsWindow, config: Rc<RefCell<Config>>) {
    {
        use slint::Model;
        let weak = s.as_weak();
        s.on_search_edited(move |q| {
            let Some(s) = weak.upgrade() else { return };
            let index: Vec<_> = s.get_search_index().iter().collect();
            let keys: Vec<(String, String, String)> = index.iter().map(|e| (e.label.to_string(), e.place.to_string(), e.hint.to_string())).collect();
            let hits: Vec<_> = search_matches(&keys, q.as_str()).into_iter().map(|i| index[i].clone()).collect();
            s.set_search_hits(ModelRc::new(VecModel::from(hits)));
        });
    }
    show(s, &config.borrow());
    let monitors: Rc<RefCell<Vec<MonitorInfo>>> = Rc::default();

    {
        // The screens are only known once the window exists, so the page asks when it opens.
        let (weak, config, monitors) = (s.as_weak(), config.clone(), monitors.clone());
        s.on_monitors_requested(move || {
            let Some(s) = weak.upgrade() else { return };
            *monitors.borrow_mut() = platform::monitors(s.window());
            show_monitors(&s, &config.borrow(), &monitors.borrow());
        });
    }
    {
        let (weak, config) = (s.as_weak(), config.clone());
        s.on_lead_toggled(move |i, on| {
            let Some(s) = weak.upgrade() else { return };
            let Some(&minutes) = LEADS.get(i as usize) else { return };
            let mut c = config.borrow_mut();
            set_lead(&mut c.lead_minutes, minutes, on);
            c.save();
            show_alerts(&s, &c);
        });
    }
    {
        let (weak, config) = (s.as_weak(), config.clone());
        s.on_postpone_toggled(move |i, on| {
            let Some(s) = weak.upgrade() else { return };
            let Some(&minutes) = POSTPONES.get(i as usize) else { return };
            let mut c = config.borrow_mut();
            set_postpone(&mut c.postpone_mins, minutes, on);
            c.save();
            show_alerts(&s, &c);
        });
    }
    {
        let (weak, config, monitors) = (s.as_weak(), config.clone(), monitors.clone());
        s.on_alerts_changed(move || {
            let Some(s) = weak.upgrade() else { return };
            let mut c = config.borrow_mut();
            if let Some(&v) = SNOOZES.get(s.get_snooze_index() as usize) {
                c.snooze_minutes = v;
            }
            if let Some(&v) = FINALS.get(s.get_final_index() as usize) {
                c.final_alert_secs = v;
            }
            if let Some(m) = AlertScreen::from_index(s.get_show_index()) {
                c.alert_screen = m;
            }
            if let Some(p) = AlertPosition::from_index(s.get_position_index()) {
                c.alert_position = p;
            }
            if let Some(z) = AlertSize::from_index(s.get_size_index()) {
                c.alert_size = z;
            }
            c.only_with_link = s.get_only_link();
            c.skip_all_day = s.get_skip_all_day();
            c.skip_declined = s.get_skip_declined();
            c.hold_in_fullscreen = s.get_hold_fullscreen();
            c.volume = (s.get_volume().round() as u32).clamp(VOLUME_MIN, VOLUME_MAX);
            c.fade_in = s.get_fade_in();
            c.louder = s.get_louder();
            if let Some(&v) = LOUDER_STEPS.get(s.get_boost_index() as usize) {
                c.louder_step = v;
            }
            c.final_same = s.get_final_same();
            c.final_volume = (s.get_final_volume().round() as u32).clamp(VOLUME_MIN, VOLUME_MAX);
            c.final_fade_in = s.get_final_fade_in();
            c.final_louder = s.get_final_louder();
            if let Some(&v) = LOUDER_STEPS.get(s.get_final_boost_index() as usize) {
                c.final_louder_step = v;
            }
            if let Some(sound) = Sound::from_index(s.get_sound_index()) {
                if c.sound != sound {
                    c.sound = sound;
                    crate::sound::play(sound, c.volume, false); // preview
                }
            }
            if let Some(m) = monitors.borrow().get(s.get_monitor_index() as usize) {
                c.alert_monitor = m.name.clone();
            }
            c.save();
        });
    }
    {
        let config = config.clone();
        s.on_mod_selected(move |i| {
            if let Some(m) = crate::shortcut::MODIFIERS.get(i as usize) {
                let mut c = config.borrow_mut();
                c.alert_modifiers = (*m).to_string();
                c.save();
            }
        });
    }
    {
        let (weak, config) = (s.as_weak(), config.clone());
        s.on_key_picked(move |which, key| {
            let Some(s) = weak.upgrade() else { return };
            let mut c = config.borrow_mut();
            if !crate::shortcut::KEYS.contains(&key.as_str()) {
                return;
            }
            let keys = [c.alert_join_key.clone(), c.alert_snooze_key.clone(), c.alert_close_key.clone()];
            let fixed = with_key(keys, which.clamp(0, 2) as usize, key.as_str());
            c.alert_join_key = fixed[0].clone();
            c.alert_snooze_key = fixed[1].clone();
            c.alert_close_key = fixed[2].clone();
            s.set_join_key(fixed[0].clone().into());
            s.set_snooze_key(fixed[1].clone().into());
            s.set_close_key(fixed[2].clone().into());
            c.save();
        });
    }
    {
        let config = config.clone();
        // Slider released: play the chosen sound at the volume just set (the settings were saved by `changed`).
        s.on_volume_released(move |final_alert| {
            let c = config.borrow();
            crate::sound::play(c.sound, c.loudness(final_alert).percent, false);
        });
    }
    {
        let (weak, config, monitors) = (s.as_weak(), config.clone(), monitors);
        s.on_restore_alerts(move || {
            let Some(s) = weak.upgrade() else { return };
            let mut c = config.borrow_mut();
            reset_alerts(&mut c);
            c.save();
            show_alerts(&s, &c);
            show_monitors(&s, &c, &monitors.borrow());
        });
    }
    {
        // The pickers only offer real times, so whatever they hold is saved as "HH:MM".
        let (weak, config) = (s.as_weak(), config.clone());
        s.on_quiet_changed(move || {
            let Some(s) = weak.upgrade() else { return };
            let mut c = config.borrow_mut();
            c.quiet_enabled = s.get_quiet_enabled();
            let hm = |m: i32| format!("{:02}:{:02}", m / 60, m % 60);
            c.quiet_from = hm(s.get_quiet_from());
            c.quiet_to = hm(s.get_quiet_to());
            c.save();
        });
    }
    {
        let (weak, config) = (s.as_weak(), config.clone());
        s.on_quiet_day_toggled(move |i, on| {
            let Some(s) = weak.upgrade() else { return };
            if !(0..7).contains(&i) {
                return;
            }
            let mut c = config.borrow_mut();
            set_member(&mut c.quiet_days, i as u8, on, false);
            c.save();
            show_quiet(&s, &c);
        });
    }
    {
        let (weak, config) = (s.as_weak(), config);
        s.on_restore_quiet(move || {
            let Some(s) = weak.upgrade() else { return };
            let mut c = config.borrow_mut();
            reset_quiet(&mut c);
            c.save();
            show_quiet(&s, &c);
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn picking_a_taken_key_swaps_the_two_actions() {
        let keys = ["Enter".to_string(), "S".to_string(), "Esc".to_string()];
        assert_eq!(super::with_key(keys.clone(), 1, "Esc"), ["Enter", "Esc", "S"]);
        assert_eq!(super::with_key(keys.clone(), 0, "J"), ["J", "S", "Esc"]);
        assert_eq!(super::with_key(keys, 2, "Esc"), ["Enter", "S", "Esc"]);
    }

    #[test]
    fn search_matches_every_word_in_the_name_or_the_page() {
        let e = |l: &str, p: &str| (l.to_string(), p.to_string(), String::new());
        let entries = [e("Snooze for", "Alerts"), e("Mute overnight", "Quiet hours"), e("Sound", "Alerts"), e("Privacy mode", "General")];
        assert_eq!(search_matches(&entries, "snooze"), [0]);
        assert_eq!(search_matches(&entries, "ALERTS"), [0, 2], "the page name counts");
        assert_eq!(search_matches(&entries, "alerts sou"), [2], "every word must match");
        assert_eq!(search_matches(&entries, "  "), Vec::<usize>::new());
        assert!(search_matches(&entries, "zzz").is_empty());
    }

    #[test]
    fn the_description_is_searched_after_the_names() {
        let e = |l: &str, h: &str| (l.to_string(), "Alerts".to_string(), h.to_string());
        let entries = [e("Zoom links", ""), e("Only events with a meeting link", "Meet, Zoom, Teams and Webex links are detected."), e("Sound", "Click a sound to hear it.")];
        assert_eq!(search_matches(&entries, "zoom"), [0, 1], "the name match comes first");
        assert_eq!(search_matches(&entries, "hear"), [2]);
    }

    use super::*;

    #[test]
    fn leads_stay_sorted_and_keep_unknown_values() {
        let mut v = vec![15, 10];
        set_lead(&mut v, 2, true);
        assert_eq!(v, [15, 10, 2]);
        set_lead(&mut v, 30, true);
        assert_eq!(v, [30, 15, 10, 2]);
        set_lead(&mut v, 10, false);
        set_lead(&mut v, 2, true);
        assert_eq!(v, [30, 15, 2]);
        assert_eq!(flags(&v, &LEADS), [false, true, false, false, true]);
    }

    #[test]
    fn flags_and_lists_roundtrip() {
        assert_eq!(leads_from_flags(&[true, false, true, true, false]), [10, 5, 1]);
        assert_eq!(leads_from_flags(&[false; 5]), Vec::<u32>::new());
        let mut p = vec![10, 2];
        set_postpone(&mut p, 5, true);
        set_postpone(&mut p, 2, false);
        assert_eq!(p, [5, 10]);
    }

    #[test]
    fn screen_modes_map_to_segments() {
        assert_eq!(AlertScreen::ALL.map(AlertScreen::index), [0, 1, 2]);
        assert_eq!((AlertScreen::from_index(1), AlertScreen::from_index(3), AlertScreen::from_index(-1)), (Some(AlertScreen::All), None, None));
        assert_eq!(Sound::ALL.map(Sound::index), [0, 1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn popup_place_and_size_map_to_segments() {
        assert_eq!(AlertPosition::ALL.map(AlertPosition::index), [0, 1, 2, 3, 4]);
        assert_eq!(AlertSize::ALL.map(AlertSize::index), [0, 1, 2, 3]);
        assert_eq!(AlertSize::Normal.zoom(0.7), 1.0);
        let (lo, hi) = (AlertSize::Random.zoom(0.0), AlertSize::Random.zoom(1.0));
        assert!(lo < 1.0 && hi > AlertSize::Huge.zoom(0.0));
    }

    #[test]
    fn index_lookup_falls_back() {
        assert_eq!(index_of(&SNOOZES, 5, 1), 2);
        assert_eq!(index_of(&SNOOZES, 7, 1), 1);
        assert_eq!(index_of(&FINALS, 0, 2), 0);
    }

    #[test]
    fn restore_touches_only_its_own_section() {
        let mut c = Config { lead_minutes: vec![30], final_alert_secs: 0, snooze_minutes: 10, quiet_enabled: false, quiet_from: "22:00".into(), quiet_days: vec![5, 6], tray_countdown: false, ..Config::default() };
        c.alert_screen = AlertScreen::All;
        reset_alerts(&mut c);
        assert_eq!(c.alert_screen, AlertScreen::Primary);
        let d = Config::default();
        assert_eq!((c.lead_minutes.clone(), c.final_alert_secs, c.snooze_minutes), (d.lead_minutes.clone(), d.final_alert_secs, d.snooze_minutes));
        assert!(!c.quiet_enabled, "quiet settings untouched by the alerts restore");
        reset_quiet(&mut c);
        assert_eq!((c.quiet_enabled, c.quiet_from.as_str(), c.quiet_days.len()), (true, "19:00", 2));
        assert!(!c.tray_countdown, "general settings untouched");
    }
}
