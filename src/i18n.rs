//! Languages. Text in `.slint` files is wrapped in `@tr(...)` and compiled with the catalogs in
//! `lang/<code>/LC_MESSAGES/outatime-desktop.po`. Text built in Rust goes through `tr` / `t!` with the
//! same English text as key and the same catalogs. A test checks that every key is in every catalog.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// (code, name in its own language). Index 0 is the fallback and the source language.
pub const LANGS: &[(&str, &str)] =
    &[("en", "English"), ("it", "Italiano"), ("es", "Español"), ("fr", "Français"), ("de", "Deutsch")];

/// Config value that follows the Windows language.
pub const SYSTEM: &str = "system";

static CURRENT: AtomicUsize = AtomicUsize::new(0);

const CATALOGS: &[(&str, &str)] = &[
    ("it", include_str!("../lang/it/LC_MESSAGES/outatime-desktop.po")),
    ("es", include_str!("../lang/es/LC_MESSAGES/outatime-desktop.po")),
    ("fr", include_str!("../lang/fr/LC_MESSAGES/outatime-desktop.po")),
    ("de", include_str!("../lang/de/LC_MESSAGES/outatime-desktop.po")),
];

/// Language code for a config value: "system" follows Windows, unknown values fall back to English.
pub fn resolve(setting: &str) -> &'static str {
    if setting == SYSTEM {
        return match_locale(&system_locale());
    }
    LANGS.iter().find(|(c, _)| *c == setting).map_or(LANGS[0].0, |(c, _)| *c)
}

/// "it-IT" -> "it"; a language we do not have -> "en".
pub fn match_locale(locale: &str) -> &'static str {
    let primary = locale.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    LANGS.iter().find(|(c, _)| *c == primary).map_or(LANGS[0].0, |(c, _)| *c)
}

#[cfg(windows)]
fn system_locale() -> String {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    // SAFETY: the buffer is 85 wide chars (LOCALE_NAME_MAX_LENGTH) and the length passed matches it.
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n > 1 {
        String::from_utf16_lossy(&buf[..n as usize - 1])
    } else {
        String::new()
    }
}

#[cfg(not(windows))]
fn system_locale() -> String {
    std::env::var("LANG").unwrap_or_default()
}

pub fn set_current(code: &str) {
    let idx = LANGS.iter().position(|(c, _)| *c == code).unwrap_or(0);
    CURRENT.store(idx, Ordering::Relaxed);
}

pub fn current() -> &'static str {
    LANGS[CURRENT.load(Ordering::Relaxed)].0
}

/// 12-hour clock with AM/PM only for English.
pub fn uses_12h() -> bool {
    current() == "en"
}

/// Day and month names of one language: full weekday names and abbreviations (Monday first), and
/// abbreviated months. They match what the system calendars of each language print.
struct Names {
    days: [&'static str; 7],
    days_short: [&'static str; 7],
    months_short: [&'static str; 12],
}

fn names_for(code: &str) -> &'static Names {
    static EN: Names = Names {
        days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
        days_short: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
        months_short: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    };
    static IT: Names = Names {
        days: ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"],
        days_short: ["lun", "mar", "mer", "gio", "ven", "sab", "dom"],
        months_short: ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"],
    };
    static ES: Names = Names {
        days: ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"],
        days_short: ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"],
        months_short: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"],
    };
    static FR: Names = Names {
        days: ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
        days_short: ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."],
        months_short: ["janv.", "févr.", "mars", "avril", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."],
    };
    static DE: Names = Names {
        days: ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"],
        days_short: ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"],
        months_short: ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"],
    };
    match code {
        "it" => &IT,
        "es" => &ES,
        "fr" => &FR,
        "de" => &DE,
        _ => &EN,
    }
}

fn weekday_index(d: jiff::civil::Date) -> usize {
    d.weekday().to_monday_zero_offset() as usize
}

fn short_month_index(d: jiff::civil::Date) -> usize {
    d.month() as usize - 1
}

/// "Thursday", "giovedì"
pub fn weekday_name(d: jiff::civil::Date) -> String {
    names_for(current()).days[weekday_index(d)].to_string()
}

/// "Thu 10 Dec", "gio 10 dic"
pub fn short_date(d: jiff::civil::Date) -> String {
    short_date_in(current(), d)
}

fn short_date_in(code: &str, d: jiff::civil::Date) -> String {
    let n = names_for(code);
    format!("{} {} {}", n.days_short[weekday_index(d)], d.day(), n.months_short[short_month_index(d)])
}

/// "Dec 2026", "dic 2026"
pub fn month_year(d: jiff::civil::Date) -> String {
    format!("{} {}", names_for(current()).months_short[short_month_index(d)], d.year())
}

/// Two-letter column headers of a month grid, Monday first: "Mo", "Tu"..., "Lu", "Ma"...
pub fn weekday_initials() -> Vec<String> {
    names_for(current())
        .days_short
        .iter()
        .map(|d| {
            let mut chars = d.chars();
            let first: String = chars.next().into_iter().flat_map(char::to_uppercase).collect();
            first + &chars.take(1).collect::<String>()
        })
        .collect()
}

/// Entries of the language selector: "System default" first, then each language in its own name.
/// Like the languages, "System default" is written in the language it stands for (the one of
/// Windows), so it can be found whatever language the app shows now.
pub fn options() -> Vec<String> {
    std::iter::once(tr_in(match_locale(&system_locale()), "System default")).chain(LANGS.iter().map(|(_, name)| name.to_string())).collect()
}

/// Selector position of a config value.
pub fn index_of(setting: &str) -> i32 {
    LANGS.iter().position(|(c, _)| *c == setting).map_or(0, |i| i as i32 + 1)
}

/// Config value for a selector position.
pub fn setting_at(index: i32) -> &'static str {
    usize::try_from(index - 1).ok().and_then(|i| LANGS.get(i)).map_or(SYSTEM, |(c, _)| *c)
}

type Catalog = HashMap<String, String>;

fn catalogs() -> &'static HashMap<&'static str, Catalog> {
    static ALL: OnceLock<HashMap<&'static str, Catalog>> = OnceLock::new();
    ALL.get_or_init(|| CATALOGS.iter().map(|(code, text)| (*code, parse_po(text))).collect())
}

/// Minimal gettext `.po` reader: `msgid` / `msgstr` pairs with continuation lines, no plurals.
pub fn parse_po(text: &str) -> Catalog {
    fn unquote(s: &str) -> String {
        let inner = s.trim().strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or("");
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => {}
            }
        }
        out
    }
    let mut map = Catalog::new();
    let (mut id, mut msg, mut in_msg) = (String::new(), String::new(), false);
    let mut flush = |id: &mut String, msg: &mut String| {
        if !id.is_empty() && !msg.is_empty() {
            map.insert(std::mem::take(id), std::mem::take(msg));
        }
        id.clear();
        msg.clear();
    };
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("msgid ") {
            flush(&mut id, &mut msg);
            id = unquote(rest);
            in_msg = false;
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            msg = unquote(rest);
            in_msg = true;
        } else if line.starts_with('"') {
            if in_msg {
                msg.push_str(&unquote(line));
            } else {
                id.push_str(&unquote(line));
            }
        }
    }
    flush(&mut id, &mut msg);
    map
}

/// Translated text for the current language; the English text itself when there is no entry.
pub fn tr(msgid: &str) -> String {
    tr_in(current(), msgid)
}

pub fn tr_in(code: &str, msgid: &str) -> String {
    catalogs().get(code).and_then(|c| c.get(msgid)).cloned().unwrap_or_else(|| msgid.to_string())
}

/// `tr` followed by replacing each `{}` with the next argument.
pub fn tr_args(msgid: &str, args: Vec<String>) -> String {
    fill(&tr(msgid), &args)
}

pub fn fill(template: &str, args: &[String]) -> String {
    let mut out = String::new();
    let mut rest = template;
    let mut args = args.iter();
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        out.push_str(args.next().map_or("", String::as_str));
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

/// `t!("Last sync {} ago", span)`: translated, with `{}` filled in order.
#[macro_export]
macro_rules! t {
    ($msg:literal) => { $crate::i18n::tr($msg) };
    ($msg:literal, $($arg:expr),+ $(,)?) => { $crate::i18n::tr_args($msg, vec![$(($arg).to_string()),+]) };
}

#[cfg(test)]
pub fn all_catalogs() -> &'static HashMap<&'static str, Catalog> {
    catalogs()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `@tr("...")` in the UI and every `t!("...")` / `tr("...")` in the Rust code has an entry
    /// in every catalog, with the same number of `{}` placeholders.
    #[test]
    fn catalogs_cover_every_message() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = regex::Regex::new(r#"@tr\("((?:[^"\\]|\\.)*)""#).unwrap();
        let rust = regex::Regex::new(r#"(?:\bt!|\btr)\(\s*"((?:[^"\\]|\\.)*)""#).unwrap();
        let mut ids = std::collections::BTreeSet::new();
        for (dir, ext, re) in [("ui", "slint", &slint), ("src", "rs", &rust)] {
            for entry in std::fs::read_dir(root.join(dir)).unwrap().flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some(ext) {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
                    for m in re.captures_iter(line) {
                        let id = m[1].replace("\\\"", "\"").replace("\\n", "\n");
                        if !id.is_empty() {
                            ids.insert(id);
                        }
                    }
                }
            }
        }
        assert!(ids.len() > 100, "found only {} messages", ids.len());
        for (code, catalog) in all_catalogs() {
            for id in &ids {
                let Some(msg) = catalog.get(id) else { panic!("{code}: missing translation of {id:?}") };
                assert_eq!(id.matches("{}").count(), msg.matches("{}").count(), "{code}: placeholders differ in {id:?}");
            }
        }
    }

    #[test]
    fn locales_map_to_supported_languages() {
        assert_eq!(match_locale("it-IT"), "it");
        assert_eq!(match_locale("de_AT"), "de");
        assert_eq!(match_locale("fr"), "fr");
        assert_eq!(match_locale("es-MX"), "es");
        assert_eq!(match_locale("en-GB"), "en");
        assert_eq!(match_locale("ja-JP"), "en");
        assert_eq!(match_locale(""), "en");
        assert_eq!(resolve("de"), "de");
        assert_eq!(resolve("klingon"), "en");
    }

    #[test]
    fn po_files_parse_with_escapes_and_continuations() {
        let po = "msgid \"\"\nmsgstr \"Header\"\n\nmsgid \"Say \\\"hi\\\"\"\nmsgstr \"Ciao \\\"tu\\\"\"\n\nmsgid \"Long \"\n\"line\"\nmsgstr \"Riga \"\n\"lunga\"\n\nmsgid \"Empty\"\nmsgstr \"\"\n";
        let c = parse_po(po);
        assert_eq!(c.get("Say \"hi\"").map(String::as_str), Some("Ciao \"tu\""));
        assert_eq!(c.get("Long line").map(String::as_str), Some("Riga lunga"));
        assert!(!c.contains_key("Empty"));
        assert!(!c.contains_key(""));
    }

    #[test]
    fn selector_maps_positions_to_settings() {
        assert_eq!(setting_at(0), SYSTEM);
        assert_eq!(setting_at(1), "en");
        assert_eq!(setting_at(2), "it");
        assert_eq!(setting_at(99), SYSTEM);
        assert_eq!(index_of("de"), 5);
        assert_eq!(index_of(SYSTEM), 0);
        assert_eq!(options().len(), LANGS.len() + 1);
    }

    #[test]
    fn placeholders_fill_in_order() {
        assert_eq!(fill("a {} b {} c", &["1".into(), "2".into()]), "a 1 b 2 c");
        assert_eq!(fill("no args", &[]), "no args");
        assert_eq!(fill("{} only", &[]), " only");
    }

    #[test]
    fn unknown_text_falls_back_to_english() {
        assert_eq!(tr_in("it", "zzz not in catalog"), "zzz not in catalog");
        assert_eq!(tr_in("en", "Settings"), "Settings");
    }

    /// The tables replace chrono's localized names; the values were taken from chrono itself.
    #[test]
    fn day_and_month_names_match_what_chrono_printed() {
        use jiff::civil::date;
        // 2026-03-04 is a Wednesday.
        let d = date(2026, 3, 4);
        assert_eq!(short_date_in("en", d), "Wed 4 Mar");
        assert_eq!(short_date_in("it", d), "mer 4 mar");
        assert_eq!(short_date_in("es", d), "mié 4 mar");
        assert_eq!(short_date_in("fr", d), "mer. 4 mars");
        assert_eq!(short_date_in("de", d), "Mi 4 Mär");
        assert_eq!(short_date_in("ja", d), "Wed 4 Mar", "unknown languages use English");
        assert_eq!(names_for("it").days[2], "mercoledì");
        assert_eq!(names_for("de").days[0], "Montag");
        assert_eq!(names_for("fr").months_short[11], "déc.");
        assert_eq!(names_for("it").months_short[11], "dic");
        assert_eq!(names_for("de").days_short[6], "So");
        assert_eq!(weekday_index(date(2026, 12, 7)), 0, "Monday");
        assert_eq!(weekday_index(date(2026, 12, 13)), 6, "Sunday");
    }
}
