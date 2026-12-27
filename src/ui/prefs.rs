//! Alerts, Sound & voice, Quiet hours and Shortcuts pages of the settings window: show the config,
//! save edits, restore defaults.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::config::{AlertPosition, AlertScreen, AlertSize, Config, Sound, VoiceKind, LOUDER_STEPS, VOLUME_MAX, VOLUME_MIN};
use crate::platform::{self, MonitorInfo};
use crate::alerts::quiet::parse_hm;
use crate::shortcut::Action;
use crate::ui::SettingsWindow;

/// The languages to choose from, with the saved one selected.
pub fn show_languages(s: &SettingsWindow, setting: &str) {
    let names: Vec<slint::SharedString> = crate::i18n::options().into_iter().map(Into::into).collect();
    s.set_language_options(slint::ModelRc::new(slint::VecModel::from(names)));
    s.set_language_index(crate::i18n::index_of(setting));
}

/// Indices of the settings (`(name, page, description)`) that match every word of `query`, case
/// ignored. Matches in the name or the page come before those found only in the description.
pub fn search_matches(entries: &[(String, String, String)], query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let all_in = |hay: &str| words.iter().all(|w| hay.contains(w));
    let by_name = |(label, place, _): &(String, String, String)| all_in(&format!("{label} {place}").to_lowercase());
    let (mut found, mut rest): (Vec<usize>, Vec<usize>) = (0..entries.len()).partition(|&i| by_name(&entries[i]));
    rest.retain(|&i| all_in(&format!("{} {} {}", entries[i].0, entries[i].1, entries[i].2).to_lowercase()));
    found.append(&mut rest);
    found
}

/// Bars of a drawn sound.
const BARS: usize = 44;

/// What an alert plays when Settings lets it be heard: the sound, how loud, and the voice with its mark.
fn heard(c: &Config, final_alert: bool) -> (Sound, crate::config::Loudness, Option<(VoiceKind, u32)>) {
    let mark = (final_alert && c.final_voice).then(|| crate::alerts::voice::nearest_mark(c.final_alert_secs.into())).flatten();
    let kind = if mark.is_some() && !c.final_voice_sound { Sound::Silent } else { c.sound };
    (kind, c.loudness(final_alert), mark.map(|secs| (c.final_voice_kind, secs)))
}

/// Draws the reminder and the final alert from the samples they play.
pub fn draw_sounds(s: &SettingsWindow, c: &Config) {
    let draw = |final_alert| {
        let (kind, loud, voice) = heard(c, final_alert);
        let (bars, split) = crate::alerts::countdown::levels(kind, loud, voice, BARS);
        (ModelRc::new(VecModel::from(bars)), split)
    };
    let (bars, split) = draw(false);
    s.set_reminder_bars(bars);
    s.set_reminder_split(split);
    let (bars, split) = draw(true);
    s.set_final_bars(bars);
    s.set_final_split(split);
}

/// A stretch of a drawn sound and how long it takes: 0 to 1 is the first part, 1 to 2 the second.
type Stretch = (f32, f32, Duration);

/// Where the line on a drawn sound is after `elapsed`. None once everything has played.
fn drawn_position(parts: &[Stretch], elapsed: Duration) -> Option<f32> {
    let mut left = elapsed;
    for &(from, to, length) in parts {
        if left < length {
            return Some(from + (to - from) * left.as_secs_f32() / length.as_secs_f32());
        }
        left -= length;
    }
    None
}

/// Moves the line on the drawing of the reminder or of the final alert while the sound just started
/// plays, until it ends or something else plays.
fn follow_sound(s: &SettingsWindow, timer: &Rc<slint::Timer>, final_alert: bool, parts: Vec<Stretch>) {
    let Some(at) = drawn_position(&parts, Duration::ZERO) else {
        s.set_preview_playing(-1);
        return;
    };
    s.set_preview_at(at);
    s.set_preview_playing(final_alert.into());
    let (weak, own, started, sound) = (s.as_weak(), Rc::downgrade(timer), Instant::now(), crate::alerts::sound::generation());
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(33), move || {
        let at = drawn_position(&parts, started.elapsed()).filter(|_| crate::alerts::sound::generation() == sound);
        if let Some(s) = weak.upgrade() {
            match at {
                Some(at) => s.set_preview_at(at),
                None => s.set_preview_playing(-1),
            }
        }
        if let (None, Some(timer)) = (at, own.upgrade()) {
            timer.stop();
        }
    });
}

/// Up, up, down, down, left, right, left, right, B, A.
fn konami() -> Vec<char> {
    use slint::platform::Key;
    [Key::UpArrow, Key::UpArrow, Key::DownArrow, Key::DownArrow, Key::LeftArrow, Key::RightArrow, Key::LeftArrow, Key::RightArrow].into_iter().map(char::from).chain(['b', 'a']).collect()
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
    s.set_sound_locked(c.sound_when_locked);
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
    s.set_snooze_index(index_of(&SNOOZES, c.snooze_minutes, 1) as i32);
    s.set_final_index(index_of(&FINALS, c.final_alert_secs, 2) as i32);
    s.set_final_voice(c.final_voice);
    s.set_voice_kind_index(c.final_voice_kind.index());
    s.set_voice_mode_index(i32::from(c.final_voice_sound));
    draw_sounds(s, c);
}

fn show_quiet(s: &SettingsWindow, c: &Config) {
    s.set_preview_quiet(c.quiet_summary().into());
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

/// The sections of those pages that can be restored, in the order the window numbers them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Section {
    Timing,
    Where,
    Sound,
    Events,
    Shortcuts,
    Quiet,
    Voice,
}

impl Section {
    pub fn from_index(i: i32) -> Option<Section> {
        [Section::Timing, Section::Where, Section::Sound, Section::Events, Section::Shortcuts, Section::Quiet, Section::Voice].get(usize::try_from(i).ok()?).copied()
    }
}

/// One section back to its defaults; the others are left as they are. Privacy mode, shown under
/// "Where it appears", is not touched here: it must also reach the popover and the open alerts, so
/// the window restores it (see `attach`).
pub fn reset_section(c: &mut Config, section: Section) {
    let d = Config::default();
    match section {
        Section::Timing => {
            c.lead_minutes = d.lead_minutes;
            c.final_alert_secs = d.final_alert_secs;
            c.snooze_minutes = d.snooze_minutes;
            c.postpone_mins = d.postpone_mins;
        }
        Section::Where => {
            c.alert_screen = d.alert_screen;
            c.alert_monitor = d.alert_monitor;
            c.alert_position = d.alert_position;
            c.alert_size = d.alert_size;
        }
        Section::Sound => {
            c.sound = d.sound;
            c.sound_when_locked = d.sound_when_locked;
            c.volume = d.volume;
            c.fade_in = d.fade_in;
            c.louder = d.louder;
            c.louder_step = d.louder_step;
            c.final_same = d.final_same;
            c.final_volume = d.final_volume;
            c.final_fade_in = d.final_fade_in;
            c.final_louder = d.final_louder;
            c.final_louder_step = d.final_louder_step;
        }
        Section::Events => {
            c.only_with_link = d.only_with_link;
            c.skip_all_day = d.skip_all_day;
            c.skip_declined = d.skip_declined;
        }
        Section::Shortcuts => {
            for a in Action::ALL {
                a.save(c, a.saved(&d).to_string());
            }
        }
        Section::Quiet => {
            c.quiet_enabled = d.quiet_enabled;
            c.quiet_from = d.quiet_from;
            c.quiet_to = d.quiet_to;
            c.quiet_days = d.quiet_days;
            c.hold_in_fullscreen = d.hold_in_fullscreen;
        }
        Section::Voice => {
            c.final_voice = d.final_voice;
            c.final_voice_kind = d.final_voice_kind;
            c.final_voice_sound = d.final_voice_sound;
        }
    }
}

/// Fills the search results of the sidebar for `query`.
pub fn run_search(s: &SettingsWindow, query: &str) {
    use slint::Model;
    let index: Vec<_> = s.get_search_index().iter().collect();
    let keys: Vec<(String, String, String)> = index.iter().map(|e| (e.label.to_string(), e.place.to_string(), e.hint.to_string())).collect();
    let hits: Vec<_> = search_matches(&keys, query).into_iter().map(|i| index[i].clone()).collect();
    s.set_search_hits(ModelRc::new(VecModel::from(hits)));
}

/// Connect the pages to the shared config. General's restore is wired in `app.rs`, because it
/// also touches the theme and the autostart entry.
pub fn attach(s: &SettingsWindow, config: Rc<RefCell<Config>>) {
    {
        // The Konami code, typed anywhere in the window, shows the hidden choices; typing it again
        // hides them, and so does closing the window. A hidden choice that is selected stays
        // selected and visible.
        let typed: Rc<RefCell<Vec<char>>> = Rc::default();
        let (weak, buffer) = (s.as_weak(), typed.clone());
        s.on_secret_key(move |text| {
            let Some(s) = weak.upgrade() else { return };
            let Some(ch) = text.chars().next().map(|c| c.to_ascii_lowercase()) else { return };
            let mut typed = buffer.borrow_mut();
            typed.push(ch);
            if typed.len() > 10 {
                typed.remove(0);
            }
            if *typed == konami() {
                typed.clear();
                let on = !s.get_secret();
                s.set_secret(on);
                s.set_unlocked_shown(on);
            }
        });
        let weak = s.as_weak();
        s.window().on_close_requested(move || {
            typed.borrow_mut().clear();
            if let Some(s) = weak.upgrade() {
                s.set_secret(false);
                s.set_unlocked_shown(false);
            }
            slint::CloseRequestResponse::HideWindow
        });
    }
    {
        let weak = s.as_weak();
        s.on_search_edited(move |q| {
            if let Some(s) = weak.upgrade() {
                run_search(&s, q.as_str());
            }
        });
    }
    show(s, &config.borrow());
    let monitors: Rc<RefCell<Vec<MonitorInfo>>> = Rc::default();
    // Moves the line on the drawn sounds.
    let sound_timer: Rc<slint::Timer> = Rc::default();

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
        let (weak, config, monitors, timer) = (s.as_weak(), config.clone(), monitors.clone(), sound_timer.clone());
        s.on_alerts_changed(move || {
            let Some(s) = weak.upgrade() else { return };
            let mut c = config.borrow_mut();
            if let Some(&v) = SNOOZES.get(s.get_snooze_index() as usize) {
                c.snooze_minutes = v;
            }
            if let Some(&v) = FINALS.get(s.get_final_index() as usize) {
                c.final_alert_secs = v;
            }
            c.final_voice = s.get_final_voice();
            c.final_voice_sound = s.get_voice_mode_index() == 1;
            if let Some(kind) = VoiceKind::from_index(s.get_voice_kind_index()){
                if c.final_voice_kind != kind {
                    c.final_voice_kind = kind;
                    // Hear the new voice.
                    let mark = crate::alerts::voice::nearest_mark(c.final_alert_secs.into()).unwrap_or(30);
                    let (lead, voice) = crate::alerts::countdown::preview(kind, c.loudness(true).percent, mark);
                    // Drawn after a sound, the voice has no silence in front; alone, it does.
                    let parts = if c.final_voice_sound { vec![(1.0, 1.0, lead), (1.0, 2.0, voice)] } else { vec![(1.0, 2.0, lead + voice)] };
                    follow_sound(&s, &timer, true, parts);
                }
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
            c.sound_when_locked = s.get_sound_locked();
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
                    let length = crate::alerts::sound::play(sound, c.volume, false); // preview
                    follow_sound(&s, &timer, false, vec![(0.0, 1.0, length)]);
                }
            }
            if let Some(m) = monitors.borrow().get(s.get_monitor_index() as usize) {
                c.alert_monitor = m.name.clone();
            }
            draw_sounds(&s, &c);
            c.save();
        });
    }
    {
        let (weak, config, timer) = (s.as_weak(), config.clone(), sound_timer.clone());
        // Slider released: play the chosen sound at the volume just set (the settings were saved by `changed`).
        s.on_volume_released(move |final_alert| {
            let c = config.borrow();
            let length = crate::alerts::sound::play(c.sound, c.loudness(final_alert).percent, false);
            // The drawing of a voice alone has no sound to follow.
            let drawn = !(final_alert && c.final_voice && !c.final_voice_sound);
            if let Some(s) = weak.upgrade() {
                follow_sound(&s, &timer, final_alert, if drawn { vec![(0.0, 1.0, length)] } else { Vec::new() });
            }
        });
    }
    {
        let (weak, config, timer) = (s.as_weak(), config.clone(), sound_timer.clone());
        s.on_play_preview(move |final_alert| {
            let c = config.borrow();
            let (kind, loud, voice) = heard(&c, final_alert);
            let (first, second) = crate::alerts::countdown::listen(kind, loud, voice);
            if let Some(s) = weak.upgrade() {
                follow_sound(&s, &timer, final_alert, vec![(0.0, 1.0, first), (1.0, 2.0, second)]);
            }
        });
        // The line goes away by itself: the timer sees that the sound has stopped.
        s.on_stop_preview(crate::alerts::sound::stop);
    }
    {
        let (weak, config, monitors) = (s.as_weak(), config.clone(), monitors);
        s.on_restore_alerts_section(move |i| {
            let (Some(s), Some(section)) = (weak.upgrade(), Section::from_index(i)) else { return };
            let mut c = config.borrow_mut();
            reset_section(&mut c, section);
            c.save();
            show(&s, &c);
            show_monitors(&s, &c, &monitors.borrow());
            drop(c);
            if section == Section::Where {
                // Saved and applied everywhere by the general settings' handler.
                s.set_privacy_mode(Config::default().privacy_mode);
                s.invoke_general_changed();
            }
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
            s.set_preview_quiet(c.quiet_summary().into());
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
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_line_on_a_drawn_sound_crosses_its_parts_and_ends() {
        use super::drawn_position;
        let ms = std::time::Duration::from_millis;
        let both = [(0.0, 1.0, ms(2000)), (1.0, 2.0, ms(1000))];
        assert_eq!(drawn_position(&both, ms(0)), Some(0.0));
        assert_eq!(drawn_position(&both, ms(1000)), Some(0.5));
        assert_eq!(drawn_position(&both, ms(2500)), Some(1.5));
        assert_eq!(drawn_position(&both, ms(3000)), None, "over");
        assert_eq!(drawn_position(&[(0.0, 1.0, ms(0)), (1.0, 2.0, ms(1000))], ms(500)), Some(1.5), "a voice alone starts in the second part");
        assert_eq!(drawn_position(&[(0.0, 1.0, ms(0))], ms(0)), None, "silent");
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
        assert_eq!(Sound::ALL.map(Sound::index), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(VoiceKind::ALL.map(VoiceKind::index), [0, 1, 2]);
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
        reset_section(&mut c, Section::Where);
        assert_eq!(c.alert_screen, AlertScreen::Primary);
        assert_eq!((c.lead_minutes.clone(), c.final_alert_secs, c.snooze_minutes), (vec![30], 0, 10), "timing untouched by the Where restore");
        reset_section(&mut c, Section::Timing);
        let d = Config::default();
        assert_eq!((c.lead_minutes.clone(), c.final_alert_secs, c.snooze_minutes), (d.lead_minutes.clone(), d.final_alert_secs, d.snooze_minutes));
        assert!(!c.quiet_enabled, "quiet settings untouched by the timing restore");
        reset_section(&mut c, Section::Quiet);
        assert_eq!((c.quiet_enabled, c.quiet_from.as_str(), c.quiet_days.len()), (true, "19:00", 2));
        assert!(!c.tray_countdown, "general settings untouched");
    }

    #[test]
    fn restoring_the_sound_section_silences_the_locked_pc_again() {
        let mut c = Config { sound_when_locked: true, ..Config::default() };
        reset_section(&mut c, Section::Events);
        assert!(c.sound_when_locked, "untouched by the other sections");
        reset_section(&mut c, Section::Sound);
        assert!(!c.sound_when_locked);
    }

    #[test]
    fn voice_and_full_screen_are_restored_with_the_section_that_shows_them() {
        let d = Config::default();
        let mut c = Config { final_voice: !d.final_voice, hold_in_fullscreen: !d.hold_in_fullscreen, ..Config::default() };
        reset_section(&mut c, Section::Timing);
        reset_section(&mut c, Section::Sound);
        reset_section(&mut c, Section::Events);
        assert_eq!((c.final_voice, c.hold_in_fullscreen), (!d.final_voice, !d.hold_in_fullscreen), "untouched by the other sections");
        reset_section(&mut c, Section::Voice);
        assert_eq!((c.final_voice, c.hold_in_fullscreen), (d.final_voice, !d.hold_in_fullscreen));
        reset_section(&mut c, Section::Quiet);
        assert_eq!(c.hold_in_fullscreen, d.hold_in_fullscreen);
    }

    #[test]
    fn sections_are_numbered_as_the_window_does() {
        assert_eq!(Section::from_index(0), Some(Section::Timing));
        assert_eq!(Section::from_index(5), Some(Section::Quiet));
        assert_eq!(Section::from_index(6), Some(Section::Voice));
        assert_eq!(Section::from_index(7), None);
        assert_eq!(Section::from_index(-1), None);
    }
}
