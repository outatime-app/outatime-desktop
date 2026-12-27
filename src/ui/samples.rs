//! What the previews of the settings window show: today's schedule, the current time, the user's
//! keys, the tray icons and the release notes. Nothing here is saved.

use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};

use crate::config::Config;
use crate::shortcut;
use crate::t;
use crate::ui::build::DaySource;
use crate::ui::{tray, NoteLine, Sample, SettingsWindow};

/// Everything that follows the clock, the calendars or the language.
pub fn refresh(s: &SettingsWindow, source: &dyn DaySource, config: &Config) {
    day(s, source);
    clock(s);
    keys(s, config);
    s.set_preview_quiet(config.quiet_summary().into());
}

/// Today, as the popover shows it.
pub fn day(s: &SettingsWindow, source: &dyn DaySource) {
    let view = source.view(0);
    s.set_preview_label(view.label.into());
    s.set_preview_sub(view.sub.into());
    s.set_preview_has_next(view.next.is_some());
    if let Some((event, next_in, _)) = view.next {
        s.set_preview_next(event);
        s.set_preview_next_in(next_in.into());
    }
    s.set_preview_day(ModelRc::new(VecModel::from(view.list.into_iter().map(|(e, _)| e).collect::<Vec<_>>())));
    let (text, problem) = source.sync_status();
    s.set_preview_sync(text.into());
    s.set_preview_sync_problem(problem);
}

/// The line at the current time in the quiet week, and the times written on the sample alert.
fn clock(s: &SettingsWindow) {
    let now = jiff::ZonedDateTime::now();
    s.set_now_minutes(i32::from(now.hour()) * 60 + i32::from(now.minute()));
    s.set_today_index(i32::from(now.weekday().to_monday_zero_offset()));
    let letters: Vec<SharedString> = crate::i18n::weekday_initials().into_iter().map(Into::into).collect();
    s.set_week_letters(ModelRc::new(VecModel::from(letters)));
    let sample = s.global::<Sample>();
    let (start, suffix, end) = if crate::i18n::uses_12h() { ("2:45", "PM", "4:30 PM") } else { ("14:45", "", "16:30") };
    sample.set_clock(start.into());
    sample.set_suffix(suffix.into());
    sample.set_until(format!("{}, {}", t!("until {}", end), crate::ui::live::fmt_span(105 * 60)).into());
}

/// The keys written on the sample alert, as a real one shows them.
pub fn keys(s: &SettingsWindow, config: &Config) {
    let (hint, [join, snooze, close]) = shortcut::alert_captions(config);
    let sample = s.global::<Sample>();
    sample.set_key_hint(hint.into());
    sample.set_key_join(join.into());
    sample.set_key_snooze(snooze.into());
    sample.set_key_close(close.into());
}

/// The tray icon at five moments, drawn by the same code as the real one.
pub fn tray_icons(s: &SettingsWindow) {
    let icons: Vec<Image> = [2 * 3600, 45 * 60, 9 * 60, 30, 0]
        .into_iter()
        .map(|secs| {
            let (rgba, size) = tray::countdown_icon(&tray::countdown(secs), 32);
            Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, size as u32, size as u32))
        })
        .collect();
    s.global::<Sample>().set_tray(ModelRc::new(VecModel::from(icons)));
}

/// The release notes, as text and in lines for "What's new".
pub fn set_notes(s: &SettingsWindow, text: &str) {
    s.set_update_notes(text.into());
    let lines: Vec<NoteLine> = note_lines(text).into_iter().map(|(text, kind)| NoteLine { text: text.into(), kind }).collect();
    s.set_note_lines(ModelRc::new(VecModel::from(lines)));
}

/// Kinds: 1 the name of a version, 2 an item of a list, 0 anything else.
fn note_lines(text: &str) -> Vec<(String, i32)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| match (l.strip_prefix('\u{2022}'), l.strip_prefix('v').filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))) {
            (Some(item), _) => (item.trim().to_string(), 2),
            (_, Some(version)) => (version.to_string(), 1),
            _ => (l.to_string(), 0),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::note_lines;

    #[test]
    fn notes_are_split_in_versions_headings_and_items() {
        let lines = note_lines("v0.2.0\nFixed\n\u{2022} One\n\nv0.1.1\nvery small changes");
        let want = [("0.2.0", 1), ("Fixed", 0), ("One", 2), ("0.1.1", 1), ("very small changes", 0)];
        assert_eq!(lines, want.map(|(t, k)| (t.to_string(), k)));
        assert!(note_lines("").is_empty());
    }
}
