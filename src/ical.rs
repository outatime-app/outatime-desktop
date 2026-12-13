//! iCalendar (RFC 5545) reader: text of a `.ics` feed in, events of a time window out.
//!
//! Pure code, no network. Handles what real calendar feeds contain: line folding, escaped text,
//! time zones (IANA names, Windows names, `X-LIC-LOCATION` hints), all-day events, recurrence
//! (`RRULE`, `EXDATE`, `RDATE`) and edited single instances (`RECURRENCE-ID`). Unsupported
//! recurrence parts (`BYWEEKNO`, `BYYEARDAY`, `BYHOUR`...) are ignored rather than failing.

use std::collections::{HashMap, HashSet};

use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::Span;

use crate::links::{self, EntryPoint};
use crate::model::{Attendee, EventRec};

/// Upper bound on generated occurrences per event, so a hostile or odd rule cannot hang the sync.
const MAX_OCCURRENCES: usize = 5_000;
/// Upper bound on periods (days, weeks, months, years) walked per rule.
const MAX_PERIODS: i64 = 40_000;

// ---------------------------------------------------------------- lines and properties

#[derive(Debug, Clone, PartialEq)]
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Prop {
    fn param(&self, key: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
    }

    fn text(&self) -> String {
        unescape(&self.value)
    }
}

/// Joins folded lines (a line starting with a space or tab continues the previous one).
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.trim_start_matches('\u{feff}').split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix([' ', '\t']) {
            if let Some(last) = lines.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        if !line.is_empty() {
            lines.push(line.to_string());
        }
    }
    lines
}

fn parse_prop(line: &str) -> Option<Prop> {
    let mut name = String::new();
    let mut params: Vec<(String, String)> = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut in_name = true;
    let mut value_start = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' if !in_name => {
                in_quotes = !in_quotes;
            }
            ';' if !in_quotes => {
                if in_name {
                    name = std::mem::take(&mut cur);
                    in_name = false;
                } else {
                    push_param(&mut params, std::mem::take(&mut cur));
                }
            }
            ':' if !in_quotes => {
                if in_name {
                    name = std::mem::take(&mut cur);
                } else {
                    push_param(&mut params, std::mem::take(&mut cur));
                }
                value_start = Some(i + 1);
                break;
            }
            _ => cur.push(c),
        }
    }
    let value = line[value_start?..].to_string();
    if name.is_empty() {
        return None;
    }
    Some(Prop { name: name.to_ascii_uppercase(), params, value })
}

fn push_param(params: &mut Vec<(String, String)>, raw: String) {
    if let Some((k, v)) = raw.split_once('=') {
        params.push((k.trim().to_ascii_uppercase(), v.trim().to_string()));
    }
}

/// TEXT value: `\n` `\N` newline, `\,` `\;` `\\` the character itself.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

// ---------------------------------------------------------------- time zones

/// Windows zone names (Outlook and Exchange feeds use them) to IANA names.
fn windows_to_iana(name: &str) -> Option<&'static str> {
    Some(match name {
        "Dateline Standard Time" => "Etc/GMT+12",
        "UTC-11" => "Etc/GMT+11",
        "Hawaiian Standard Time" => "Pacific/Honolulu",
        "Alaskan Standard Time" => "America/Anchorage",
        "Pacific Standard Time" => "America/Los_Angeles",
        "Pacific Standard Time (Mexico)" => "America/Tijuana",
        "US Mountain Standard Time" => "America/Phoenix",
        "Mountain Standard Time" => "America/Denver",
        "Mountain Standard Time (Mexico)" => "America/Chihuahua",
        "Central America Standard Time" => "America/Guatemala",
        "Central Standard Time" => "America/Chicago",
        "Central Standard Time (Mexico)" => "America/Mexico_City",
        "Canada Central Standard Time" => "America/Regina",
        "SA Pacific Standard Time" => "America/Bogota",
        "Eastern Standard Time" => "America/New_York",
        "US Eastern Standard Time" => "America/Indiana/Indianapolis",
        "Venezuela Standard Time" => "America/Caracas",
        "Atlantic Standard Time" => "America/Halifax",
        "SA Western Standard Time" => "America/La_Paz",
        "Central Brazilian Standard Time" => "America/Cuiaba",
        "Pacific SA Standard Time" => "America/Santiago",
        "Newfoundland Standard Time" => "America/St_Johns",
        "E. South America Standard Time" => "America/Sao_Paulo",
        "Argentina Standard Time" => "America/Argentina/Buenos_Aires",
        "SA Eastern Standard Time" => "America/Cayenne",
        "Greenland Standard Time" => "America/Godthab",
        "Montevideo Standard Time" => "America/Montevideo",
        "Mid-Atlantic Standard Time" => "Etc/GMT+2",
        "Azores Standard Time" => "Atlantic/Azores",
        "Cape Verde Standard Time" => "Atlantic/Cape_Verde",
        "UTC" => "UTC",
        "GMT Standard Time" => "Europe/London",
        "Greenwich Standard Time" => "Atlantic/Reykjavik",
        "Morocco Standard Time" => "Africa/Casablanca",
        "W. Europe Standard Time" => "Europe/Berlin",
        "Central Europe Standard Time" => "Europe/Budapest",
        "Romance Standard Time" => "Europe/Paris",
        "Central European Standard Time" => "Europe/Warsaw",
        "W. Central Africa Standard Time" => "Africa/Lagos",
        "Namibia Standard Time" => "Africa/Windhoek",
        "GTB Standard Time" => "Europe/Bucharest",
        "Middle East Standard Time" => "Asia/Beirut",
        "Egypt Standard Time" => "Africa/Cairo",
        "Syria Standard Time" => "Asia/Damascus",
        "E. Europe Standard Time" => "Europe/Chisinau",
        "South Africa Standard Time" => "Africa/Johannesburg",
        "FLE Standard Time" => "Europe/Kiev",
        "Israel Standard Time" => "Asia/Jerusalem",
        "Turkey Standard Time" => "Europe/Istanbul",
        "Arabic Standard Time" => "Asia/Baghdad",
        "Arab Standard Time" => "Asia/Riyadh",
        "Russian Standard Time" => "Europe/Moscow",
        "E. Africa Standard Time" => "Africa/Nairobi",
        "Iran Standard Time" => "Asia/Tehran",
        "Arabian Standard Time" => "Asia/Dubai",
        "Azerbaijan Standard Time" => "Asia/Baku",
        "Mauritius Standard Time" => "Indian/Mauritius",
        "Georgian Standard Time" => "Asia/Tbilisi",
        "Caucasus Standard Time" => "Asia/Yerevan",
        "Afghanistan Standard Time" => "Asia/Kabul",
        "West Asia Standard Time" => "Asia/Tashkent",
        "Pakistan Standard Time" => "Asia/Karachi",
        "India Standard Time" => "Asia/Kolkata",
        "Sri Lanka Standard Time" => "Asia/Colombo",
        "Nepal Standard Time" => "Asia/Kathmandu",
        "Central Asia Standard Time" => "Asia/Almaty",
        "Bangladesh Standard Time" => "Asia/Dhaka",
        "Myanmar Standard Time" => "Asia/Rangoon",
        "SE Asia Standard Time" => "Asia/Bangkok",
        "N. Central Asia Standard Time" => "Asia/Novosibirsk",
        "China Standard Time" => "Asia/Shanghai",
        "North Asia East Standard Time" => "Asia/Irkutsk",
        "Singapore Standard Time" => "Asia/Singapore",
        "W. Australia Standard Time" => "Australia/Perth",
        "Taipei Standard Time" => "Asia/Taipei",
        "Ulaanbaatar Standard Time" => "Asia/Ulaanbaatar",
        "Tokyo Standard Time" => "Asia/Tokyo",
        "Korea Standard Time" => "Asia/Seoul",
        "Yakutsk Standard Time" => "Asia/Yakutsk",
        "Cen. Australia Standard Time" => "Australia/Adelaide",
        "AUS Central Standard Time" => "Australia/Darwin",
        "E. Australia Standard Time" => "Australia/Brisbane",
        "AUS Eastern Standard Time" => "Australia/Sydney",
        "West Pacific Standard Time" => "Pacific/Port_Moresby",
        "Tasmania Standard Time" => "Australia/Hobart",
        "Vladivostok Standard Time" => "Asia/Vladivostok",
        "Central Pacific Standard Time" => "Pacific/Guadalcanal",
        "New Zealand Standard Time" => "Pacific/Auckland",
        "Fiji Standard Time" => "Pacific/Fiji",
        "Tonga Standard Time" => "Pacific/Tongatapu",
        "Samoa Standard Time" => "Pacific/Apia",
        _ => return None,
    })
}

/// The zone a TZID names. IANA names, `/vendor/path/Europe/Rome` forms, Windows names and the
/// feed's own `X-LIC-LOCATION` hint are tried in that order; None if nothing matches.
fn resolve_tz(tzid: &str, hints: &HashMap<String, String>) -> Option<TimeZone> {
    let id = tzid.trim().trim_matches('"');
    if let Ok(tz) = TimeZone::get(id) {
        return Some(tz);
    }
    let parts: Vec<&str> = id.split('/').filter(|p| !p.is_empty()).collect();
    for n in [2, 1] {
        if parts.len() >= n {
            if let Ok(tz) = TimeZone::get(&parts[parts.len() - n..].join("/")) {
                return Some(tz);
            }
        }
    }
    if let Some(iana) = windows_to_iana(id) {
        if let Ok(tz) = TimeZone::get(iana) {
            return Some(tz);
        }
    }
    hints.get(id).and_then(|h| TimeZone::get(h).ok())
}

// ---------------------------------------------------------------- date-times

/// A DTSTART-like value: a wall-clock time in a zone, or a whole day.
#[derive(Debug, Clone)]
struct When {
    dt: DateTime,
    tz: TimeZone,
    date_only: bool,
}

impl When {
    /// Unix seconds. A wall-clock time skipped by a DST change moves forward (jiff's default).
    fn ts(&self) -> Option<i64> {
        self.dt.to_zoned_datetime(self.tz.clone()).ok().map(|z| z.timestamp().as_second())
    }

    fn tz_name(&self) -> String {
        if self.date_only {
            String::new()
        } else {
            self.tz.iana_name().unwrap_or_default().to_string()
        }
    }
}

fn parse_date(s: &str) -> Option<Date> {
    if s.len() < 8 || !s.is_char_boundary(8) {
        return None;
    }
    let y: i16 = s[0..4].parse().ok()?;
    let m: i8 = s[4..6].parse().ok()?;
    let d: i8 = s[6..8].parse().ok()?;
    Date::new(y, m, d).ok()
}

fn parse_datetime(s: &str) -> Option<(DateTime, bool)> {
    let utc = s.ends_with('Z') || s.ends_with('z');
    let s = s.trim_end_matches(['Z', 'z']);
    let date = parse_date(s)?;
    let rest = s.get(8..)?.trim_start_matches(['T', 't']);
    if rest.len() < 4 {
        return None;
    }
    let h: i8 = rest.get(0..2)?.parse().ok()?;
    let mi: i8 = rest.get(2..4)?.parse().ok()?;
    let sec: i8 = rest.get(4..6).and_then(|x| x.parse().ok()).unwrap_or(0);
    let time = Time::new(h, mi, sec.min(59), 0).ok()?;
    Some((date.to_datetime(time), utc))
}

fn parse_when(p: &Prop, hints: &HashMap<String, String>) -> Option<When> {
    let value = p.value.trim();
    if p.param("VALUE").is_some_and(|v| v.eq_ignore_ascii_case("DATE")) || (value.len() == 8 && !value.contains('T')) {
        let date = parse_date(value)?;
        return Some(When { dt: date.to_datetime(Time::midnight()), tz: TimeZone::system(), date_only: true });
    }
    let (dt, utc) = parse_datetime(value)?;
    let tz = if utc {
        TimeZone::UTC
    } else {
        // Floating times and unknown zones follow the local zone, like most calendar apps.
        p.param("TZID").and_then(|id| resolve_tz(id, hints)).unwrap_or_else(TimeZone::system)
    };
    Some(When { dt, tz, date_only: false })
}

/// `P1DT2H30M`, `PT45M`, `P2W`, `-PT15M` -> seconds.
fn parse_duration(s: &str) -> Option<i64> {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let s = s.strip_prefix('P')?;
    let mut total = 0i64;
    let mut num = String::new();
    let mut in_time = false;
    for c in s.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' => num.push(c),
            'W' | 'D' | 'H' | 'M' | 'S' => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += n * match (c, in_time) {
                    ('W', _) => 7 * 86_400,
                    ('D', _) => 86_400,
                    ('H', _) => 3_600,
                    ('M', true) => 60,
                    ('S', _) => 1,
                    _ => return None,
                };
            }
            _ => return None,
        }
    }
    Some(if neg { -total } else { total })
}

// ---------------------------------------------------------------- recurrence rules

#[derive(Debug, Clone, Copy, PartialEq)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone)]
enum Until {
    Date(Date),
    Instant(i64),
    Local(DateTime),
}

#[derive(Debug, Clone)]
struct Rule {
    freq: Freq,
    interval: i64,
    count: Option<usize>,
    until: Option<Until>,
    by_day: Vec<(Option<i32>, Weekday)>,
    by_monthday: Vec<i32>,
    by_month: Vec<i8>,
    by_setpos: Vec<i32>,
    wkst: Weekday,
}

fn weekday_of(code: &str) -> Option<Weekday> {
    Some(match code.to_ascii_uppercase().as_str() {
        "MO" => Weekday::Monday,
        "TU" => Weekday::Tuesday,
        "WE" => Weekday::Wednesday,
        "TH" => Weekday::Thursday,
        "FR" => Weekday::Friday,
        "SA" => Weekday::Saturday,
        "SU" => Weekday::Sunday,
        _ => return None,
    })
}

fn parse_rule(value: &str) -> Option<Rule> {
    let mut rule = Rule {
        freq: Freq::Daily,
        interval: 1,
        count: None,
        until: None,
        by_day: vec![],
        by_monthday: vec![],
        by_month: vec![],
        by_setpos: vec![],
        wkst: Weekday::Monday,
    };
    let mut have_freq = false;
    for part in value.split(';') {
        let Some((k, v)) = part.split_once('=') else { continue };
        let ints = |v: &str| -> Vec<i32> { v.split(',').filter_map(|x| x.trim().parse().ok()).collect() };
        match k.trim().to_ascii_uppercase().as_str() {
            "FREQ" => {
                rule.freq = match v.trim().to_ascii_uppercase().as_str() {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    _ => return None,
                };
                have_freq = true;
            }
            "INTERVAL" => rule.interval = v.trim().parse::<i64>().ok().filter(|n| *n >= 1)?,
            "COUNT" => rule.count = v.trim().parse().ok(),
            "UNTIL" => {
                let v = v.trim();
                rule.until = if v.len() == 8 {
                    parse_date(v).map(Until::Date)
                } else {
                    parse_datetime(v).and_then(|(dt, utc)| {
                        if utc {
                            dt.to_zoned_datetime(TimeZone::UTC).ok().map(|z| Until::Instant(z.timestamp().as_second()))
                        } else {
                            Some(Until::Local(dt))
                        }
                    })
                };
            }
            "BYDAY" => {
                for item in v.split(',') {
                    let item = item.trim();
                    if item.len() < 2 || !item.is_char_boundary(item.len() - 2) {
                        continue;
                    }
                    let (num, code) = item.split_at(item.len() - 2);
                    let nth = if num.is_empty() { None } else { num.parse::<i32>().ok() };
                    if let Some(wd) = weekday_of(code) {
                        rule.by_day.push((nth, wd));
                    }
                }
            }
            "BYMONTHDAY" => rule.by_monthday = ints(v),
            "BYMONTH" => rule.by_month = ints(v).into_iter().filter_map(|m| i8::try_from(m).ok()).collect(),
            "BYSETPOS" => rule.by_setpos = ints(v),
            "WKST" => rule.wkst = weekday_of(v.trim()).unwrap_or(Weekday::Monday),
            _ => {}
        }
    }
    have_freq.then_some(rule)
}

fn add_days(d: Date, n: i64) -> Option<Date> {
    d.checked_add(Span::new().days(n)).ok()
}

fn add_months(d: Date, n: i64) -> Option<Date> {
    d.checked_add(Span::new().months(n)).ok()
}

/// Dates in `[a, b]` that fall on `wd`. With `nth`, only that one (1 = first, -1 = last).
fn weekdays_in(a: Date, b: Date, wd: Weekday, nth: Option<i32>) -> Vec<Date> {
    let mut found = Vec::new();
    let mut d = a;
    while d <= b {
        if d.weekday() == wd {
            found.push(d);
        }
        match add_days(d, 1) {
            Some(n) => d = n,
            None => break,
        }
    }
    match nth {
        None => found,
        Some(n) if n > 0 => found.get(n as usize - 1).copied().into_iter().collect(),
        Some(n) if n < 0 => found.len().checked_sub(n.unsigned_abs() as usize).and_then(|i| found.get(i)).copied().into_iter().collect(),
        Some(_) => vec![],
    }
}

/// Days of one month chosen by BYMONTHDAY and BYDAY. With neither, `default_day`.
fn month_days(rule: &Rule, year: i16, month: i8, default_day: i8) -> Vec<Date> {
    let Ok(first) = Date::new(year, month, 1) else { return vec![] };
    let last = first.last_of_month();
    let mut days: Vec<Date> = Vec::new();
    if !rule.by_monthday.is_empty() {
        for n in &rule.by_monthday {
            let day = if *n > 0 { *n } else { last.day() as i32 + 1 + *n };
            if let Some(d) = i8::try_from(day).ok().and_then(|d| Date::new(year, month, d).ok()) {
                days.push(d);
            }
        }
        if !rule.by_day.is_empty() {
            days.retain(|d| rule.by_day.iter().any(|(_, wd)| d.weekday() == *wd));
        }
    } else if !rule.by_day.is_empty() {
        for (nth, wd) in &rule.by_day {
            days.extend(weekdays_in(first, last, *wd, *nth));
        }
    } else if let Ok(d) = Date::new(year, month, default_day) {
        days.push(d);
    }
    days
}

/// Candidate dates of period number `k` (days, weeks, months or years after the start).
fn period_dates(rule: &Rule, start: Date, k: i64) -> Vec<Date> {
    let step = k * rule.interval;
    let mut dates: Vec<Date> = match rule.freq {
        Freq::Daily => add_days(start, step).into_iter().collect(),
        Freq::Weekly => {
            let back = (start.weekday().to_monday_zero_offset() - rule.wkst.to_monday_zero_offset()).rem_euclid(7) as i64;
            let Some(week_start) = add_days(start, step * 7 - back) else { return vec![] };
            let weekdays: Vec<Weekday> = if rule.by_day.is_empty() { vec![start.weekday()] } else { rule.by_day.iter().map(|(_, w)| *w).collect() };
            weekdays
                .into_iter()
                .filter_map(|wd| {
                    let off = (wd.to_monday_zero_offset() - rule.wkst.to_monday_zero_offset()).rem_euclid(7) as i64;
                    add_days(week_start, off)
                })
                .collect()
        }
        Freq::Monthly => {
            let Some(first) = add_months(start.first_of_month(), step) else { return vec![] };
            month_days(rule, first.year(), first.month(), start.day())
        }
        Freq::Yearly => {
            let Some(year) = i16::try_from(start.year() as i64 + step).ok() else { return vec![] };
            if rule.by_month.is_empty() && rule.by_monthday.is_empty() && !rule.by_day.is_empty() {
                // "Every 20th Monday of the year": the weekday numbering is over the whole year.
                let (Ok(a), Ok(b)) = (Date::new(year, 1, 1), Date::new(year, 12, 31)) else { return vec![] };
                rule.by_day.iter().flat_map(|(nth, wd)| weekdays_in(a, b, *wd, *nth)).collect()
            } else {
                let months: Vec<i8> = if rule.by_month.is_empty() { vec![start.month()] } else { rule.by_month.clone() };
                months.into_iter().flat_map(|m| month_days(rule, year, m, start.day())).collect()
            }
        }
    };
    if !rule.by_month.is_empty() && rule.freq != Freq::Yearly {
        dates.retain(|d| rule.by_month.contains(&d.month()));
    }
    if rule.freq == Freq::Daily || rule.freq == Freq::Weekly {
        if !rule.by_monthday.is_empty() {
            dates.retain(|d| rule.by_monthday.iter().any(|n| *n == d.day() as i32 || *n == -(d.last_of_month().day() as i32 - d.day() as i32 + 1)));
        }
        if rule.freq == Freq::Daily && !rule.by_day.is_empty() {
            dates.retain(|d| rule.by_day.iter().any(|(_, wd)| d.weekday() == *wd));
        }
    }
    dates.sort();
    dates.dedup();
    if !rule.by_setpos.is_empty() {
        let all = dates.clone();
        dates = rule
            .by_setpos
            .iter()
            .filter_map(|p| match *p {
                p if p > 0 => all.get(p as usize - 1).copied(),
                p if p < 0 => all.len().checked_sub(p.unsigned_abs() as usize).and_then(|i| all.get(i)).copied(),
                _ => None,
            })
            .collect();
        dates.sort();
        dates.dedup();
    }
    dates
}

fn until_allows(until: &Until, dt: DateTime, tz: &TimeZone) -> bool {
    match until {
        Until::Date(d) => dt.date() <= *d,
        Until::Local(l) => dt <= *l,
        Until::Instant(ts) => dt.to_zoned_datetime(tz.clone()).map(|z| z.timestamp().as_second() <= *ts).unwrap_or(false),
    }
}

/// Wall-clock start times of a rule that can still touch `[from, to)`: instances that ended before
/// `from` (an instance lasts `span` seconds) are counted, for COUNT, but not kept.
fn occurrences(rule: &Rule, start: &When, from: i64, to: i64, span: i64) -> Vec<DateTime> {
    let time = start.dt.time();
    let start_date = start.dt.date();
    let mut out: Vec<DateTime> = Vec::new();
    let mut emitted = 0usize;
    for k in 0..MAX_PERIODS {
        for d in period_dates(rule, start_date, k) {
            if d < start_date {
                continue;
            }
            let dt = d.to_datetime(time);
            if rule.until.as_ref().is_some_and(|u| !until_allows(u, dt, &start.tz)) {
                return out;
            }
            emitted += 1;
            if rule.count.is_some_and(|c| emitted > c) {
                return out;
            }
            if let Ok(z) = dt.to_zoned_datetime(start.tz.clone()) {
                let t = z.timestamp().as_second();
                if t > to {
                    return out;
                }
                if t + span < from {
                    continue;
                }
            }
            out.push(dt);
            if out.len() >= MAX_OCCURRENCES {
                return out;
            }
        }
    }
    out
}

// ---------------------------------------------------------------- events

#[derive(Debug, Clone, Default)]
struct VEvent {
    uid: String,
    summary: Option<String>,
    start: Option<When>,
    end: Option<When>,
    duration: Option<i64>,
    rrule: Option<Rule>,
    exdates: Vec<When>,
    rdates: Vec<When>,
    recurrence_id: Option<When>,
    status: String,
    location: String,
    description: String,
    url: String,
    organizer: Option<(String, String)>,
    attendees: Vec<Attendee>,
    transparency: String,
    class: String,
    modified: String,
    conference: Vec<String>,
}

fn mailto(value: &str) -> String {
    let v = value.trim();
    v.strip_prefix("mailto:").or_else(|| v.strip_prefix("MAILTO:")).unwrap_or(v).to_lowercase()
}

/// A parsed feed. Build with `parse`, read with `events`.
#[derive(Debug, Default)]
pub struct Feed {
    pub name: Option<String>,
    pub color: Option<String>,
    events: Vec<VEvent>,
}

/// "#rrggbb" from `#RRGGBB`, `#RRGGBBAA` or a bare hex string; None for anything else.
fn parse_color(v: &str) -> Option<String> {
    let h = v.trim().trim_start_matches('#');
    (matches!(h.len(), 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{}", h[..6].to_ascii_lowercase()))
}

pub fn parse(text: &str) -> Feed {
    let mut feed = Feed::default();
    let mut hints: HashMap<String, String> = HashMap::new();
    let mut tz_id: Option<String> = None;
    let mut cur: Option<VEvent> = None;
    let mut depth_alarm = 0;
    // Events are built with their raw props first; times are resolved at the end of the pass
    // because a VTIMEZONE can come after the events that use it.
    let mut pending: Vec<Vec<Prop>> = Vec::new();
    let mut props: Vec<Prop> = Vec::new();
    for line in unfold(text) {
        let Some(p) = parse_prop(&line) else { continue };
        match (p.name.as_str(), p.value.to_ascii_uppercase().as_str()) {
            ("BEGIN", "VEVENT") => {
                cur = Some(VEvent::default());
                props.clear();
            }
            ("END", "VEVENT") => {
                if cur.take().is_some() {
                    pending.push(std::mem::take(&mut props));
                }
            }
            ("BEGIN", "VALARM") => depth_alarm += 1,
            ("END", "VALARM") => depth_alarm = (depth_alarm - 1).max(0),
            ("BEGIN", "VTIMEZONE") => tz_id = Some(String::new()),
            ("END", "VTIMEZONE") => tz_id = None,
            _ if depth_alarm > 0 => {}
            _ if cur.is_some() => props.push(p),
            ("TZID", _) if tz_id.is_some() => tz_id = Some(p.value.trim().to_string()),
            ("X-LIC-LOCATION", _) if tz_id.is_some() => {
                if let Some(id) = tz_id.as_ref().filter(|i| !i.is_empty()) {
                    hints.insert(id.clone(), p.value.trim().to_string());
                }
            }
            ("X-WR-CALNAME", _) => feed.name = Some(p.text()).filter(|n| !n.trim().is_empty()),
            ("X-APPLE-CALENDAR-COLOR" | "COLOR", _) => feed.color = feed.color.take().or_else(|| parse_color(&p.value)),
            _ => {}
        }
    }
    feed.events = pending.into_iter().filter_map(|props| build_event(&props, &hints)).collect();
    feed
}

fn build_event(props: &[Prop], hints: &HashMap<String, String>) -> Option<VEvent> {
    let mut e = VEvent::default();
    for p in props {
        match p.name.as_str() {
            "UID" => e.uid = p.value.trim().to_string(),
            "SUMMARY" => e.summary = Some(p.text()),
            "DTSTART" => e.start = parse_when(p, hints),
            "DTEND" | "DUE" => e.end = parse_when(p, hints),
            "DURATION" => e.duration = parse_duration(&p.value),
            "RRULE" => e.rrule = parse_rule(&p.value),
            "EXDATE" => e.exdates.extend(p.value.split(',').filter_map(|v| parse_when(&Prop { value: v.to_string(), ..p.clone() }, hints))),
            "RDATE" => e.rdates.extend(p.value.split(',').filter(|v| !v.contains('/')).filter_map(|v| parse_when(&Prop { value: v.to_string(), ..p.clone() }, hints))),
            "RECURRENCE-ID" => e.recurrence_id = parse_when(p, hints),
            "STATUS" => e.status = p.value.trim().to_ascii_lowercase(),
            "LOCATION" => e.location = p.text(),
            "DESCRIPTION" => e.description = p.text(),
            "URL" => e.url = p.value.trim().to_string(),
            "ORGANIZER" => e.organizer = Some((p.param("CN").unwrap_or_default().to_string(), mailto(&p.value))),
            "ATTENDEE" => e.attendees.push(Attendee {
                name: p.param("CN").unwrap_or_default().to_string(),
                email: mailto(&p.value),
                response: p.param("PARTSTAT").unwrap_or_default().to_ascii_lowercase().replace("needs-action", "needsaction"),
                organizer: false,
                is_self: false,
                optional: p.param("ROLE").is_some_and(|r| r.eq_ignore_ascii_case("OPT-PARTICIPANT")),
                resource: p.param("CUTYPE").is_some_and(|r| r.eq_ignore_ascii_case("RESOURCE") || r.eq_ignore_ascii_case("ROOM")),
            }),
            "TRANSP" => e.transparency = p.value.trim().to_ascii_lowercase(),
            "CLASS" => e.class = p.value.trim().to_ascii_lowercase(),
            "LAST-MODIFIED" => e.modified = p.value.trim().to_string(),
            "X-GOOGLE-CONFERENCE" | "X-MICROSOFT-SKYPETEAMSMEETINGURL" | "X-MICROSOFT-ONLINEMEETINGEXTERNALLINK" => e.conference.push(p.value.trim().to_string()),
            _ => {}
        }
    }
    e.start.as_ref()?;
    Some(e)
}

/// How long an event lasts, kept as days for all-day events so a DST change cannot shift them.
enum Length {
    Seconds(i64),
    Days(i64),
}

impl VEvent {
    fn length(&self) -> Length {
        let start = self.start.as_ref().expect("checked in build_event");
        if start.date_only {
            let days = match (&self.end, self.duration) {
                (Some(end), _) => (end.dt.date() - start.dt.date()).get_days() as i64,
                (None, Some(secs)) => (secs + 86_399) / 86_400,
                (None, None) => 1,
            };
            Length::Days(days.max(1))
        } else {
            let secs = match (&self.end, self.duration) {
                (Some(end), _) => end.ts().zip(start.ts()).map(|(e, s)| e - s).unwrap_or(0),
                (None, Some(secs)) => secs,
                (None, None) => 0,
            };
            Length::Seconds(secs.max(0))
        }
    }

    fn record(&self, start: i64, end: i64, remote_id: String, recurring: bool) -> EventRec {
        let tz = self.start.as_ref().map(When::tz_name).unwrap_or_default();
        let all_day = self.start.as_ref().is_some_and(|s| s.date_only);
        let entry_points: Vec<EntryPoint> = self.conference.iter().map(|u| EntryPoint { uri: u.clone(), code: None }).collect();
        // The event URL is often a page of the calendar service; it only counts as a meeting
        // link when it points at a known meeting service, which `extract` does for description text.
        let description_and_url = if self.url.is_empty() { self.description.clone() } else { format!("{}\n{}", self.description, self.url) };
        let links = links::extract(&entry_points, "", &self.location, &description_and_url);
        let (organizer_name, organizer_email) = self.organizer.clone().unwrap_or_default();
        let mut attendees = self.attendees.clone();
        if !organizer_email.is_empty() {
            match attendees.iter_mut().find(|a| a.email == organizer_email) {
                Some(a) => a.organizer = true,
                None => attendees.insert(0, Attendee { name: organizer_name, email: organizer_email.clone(), response: String::new(), organizer: true, ..Default::default() }),
            }
        }
        EventRec {
            remote_id,
            ical_uid: self.uid.clone(),
            html_link: if links::is_web_url(&self.url) { self.url.clone() } else { String::new() },
            title: self.summary.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "(No title)".into()),
            start,
            end,
            all_day,
            start_tz: tz,
            location: self.location.clone(),
            description: self.description.clone(),
            status: if self.status == "tentative" { "tentative".into() } else { "confirmed".into() },
            recurring_id: if recurring { self.uid.clone() } else { String::new() },
            organizer_email,
            // A feed does not say which attendee is the reader, so `my_response` stays empty.
            organizer_self: false,
            creator_email: String::new(),
            creator_self: false,
            my_response: String::new(),
            transparency: if self.transparency == "transparent" { "transparent".into() } else { "opaque".into() },
            visibility: self.class.clone(),
            event_type: "default".into(),
            updated: self.modified.clone(),
            attachments_json: "null".into(),
            attendees,
            links,
            raw: String::new(),
        }
    }
}

fn overlaps(start: i64, end: i64, from: i64, to: i64) -> bool {
    start < to && end.max(start + 1) > from
}

impl Feed {
    /// Events that overlap `[from, to)` (unix seconds), recurring ones expanded into instances.
    pub fn events(&self, from: i64, to: i64) -> Vec<EventRec> {
        let mut overrides: HashMap<&str, Vec<&VEvent>> = HashMap::new();
        for e in self.events.iter().filter(|e| e.recurrence_id.is_some()) {
            overrides.entry(e.uid.as_str()).or_default().push(e);
        }
        let mut out = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();
        for e in &self.events {
            let Some(start) = &e.start else { continue };
            if let Some(rid) = &e.recurrence_id {
                // An edited instance stands on its own; its original slot is skipped below.
                let Some(rid_ts) = rid.ts() else { continue };
                if e.status == "cancelled" {
                    continue;
                }
                let Some((s, en)) = instance_bounds(e, start) else { continue };
                if overlaps(s, en, from, to) {
                    push_unique(&mut out, &mut seen_ids, e.record(s, en, format!("{}_{rid_ts}", e.uid), true));
                }
                continue;
            }
            if e.status == "cancelled" {
                continue;
            }
            let recurring = e.rrule.is_some() || !e.rdates.is_empty();
            if !recurring {
                let Some((s, en)) = instance_bounds(e, start) else { continue };
                if overlaps(s, en, from, to) {
                    let id = if e.uid.is_empty() { format!("noid_{s}") } else { e.uid.clone() };
                    push_unique(&mut out, &mut seen_ids, e.record(s, en, id, false));
                }
                continue;
            }
            let skipped: HashSet<i64> = e
                .exdates
                .iter()
                .filter_map(When::ts)
                .chain(overrides.get(e.uid.as_str()).into_iter().flatten().filter_map(|o| o.recurrence_id.as_ref().and_then(When::ts)))
                .collect();
            let length = e.length();
            let span = match &length {
                Length::Seconds(n) => *n,
                Length::Days(n) => n * 86_400 + 7_200,
            };
            let mut starts: Vec<DateTime> = match &e.rrule {
                Some(rule) => occurrences(rule, start, from, to, span),
                None => vec![start.dt],
            };
            if !starts.contains(&start.dt) {
                starts.push(start.dt);
            }
            for r in &e.rdates {
                starts.push(r.dt);
            }
            starts.sort();
            starts.dedup();
            for dt in starts {
                let occ = When { dt, tz: start.tz.clone(), date_only: start.date_only };
                let Some(s) = occ.ts() else { continue };
                if skipped.contains(&s) {
                    continue;
                }
                let en = match &length {
                    Length::Seconds(n) => s + n,
                    Length::Days(n) => match add_days(dt.date(), *n).and_then(|d| When { dt: d.to_datetime(Time::midnight()), tz: start.tz.clone(), date_only: true }.ts()) {
                        Some(v) => v,
                        None => continue,
                    },
                };
                if overlaps(s, en, from, to) {
                    push_unique(&mut out, &mut seen_ids, e.record(s, en, format!("{}_{s}", e.uid), true));
                }
            }
        }
        out.sort_by_key(|e| (e.start, e.end));
        out
    }
}

fn instance_bounds(e: &VEvent, start: &When) -> Option<(i64, i64)> {
    let s = start.ts()?;
    let en = match e.length() {
        Length::Seconds(n) => s + n,
        Length::Days(n) => When { dt: add_days(start.dt.date(), n)?.to_datetime(Time::midnight()), tz: start.tz.clone(), date_only: true }.ts()?,
    };
    Some((s, en))
}

/// Two events with the same id would collide in the store; the first one wins.
fn push_unique(out: &mut Vec<EventRec>, seen: &mut HashSet<String>, rec: EventRec) {
    if seen.insert(rec.remote_id.clone()) {
        out.push(rec);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::Timestamp;

    fn ts(s: &str) -> i64 {
        s.parse::<Timestamp>().unwrap().as_second()
    }

    fn feed(body: &str) -> Feed {
        parse(&format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}END:VCALENDAR\r\n"))
    }

    fn ev(lines: &str) -> String {
        format!("BEGIN:VEVENT\r\n{lines}\r\nEND:VEVENT\r\n")
    }

    const WIDE: (i64, i64) = (0, 4_102_444_800); // 1970 .. 2100

    #[test]
    fn folded_lines_and_escapes() {
        let f = feed(&ev("UID:a\r\nSUMMARY:Lunch\\, then\\nwalk\r\nDTSTART:20261211T100000Z\r\nDTEND:20261211T110000Z\r\nDESCRIPTION:line one\r\n  continues here"));
        let e = &f.events(WIDE.0, WIDE.1)[0];
        assert_eq!(e.title, "Lunch, then\nwalk");
        assert_eq!(e.description, "line one continues here");
        assert_eq!((e.start, e.end), (ts("2026-12-11T10:00:00Z"), ts("2026-12-11T11:00:00Z")));
    }

    #[test]
    fn params_with_quotes_and_colons() {
        let p = parse_prop("ATTENDEE;CN=\"Rossi, Mario: boss\";PARTSTAT=ACCEPTED:mailto:m@x.com").unwrap();
        assert_eq!(p.name, "ATTENDEE");
        assert_eq!(p.param("CN"), Some("Rossi, Mario: boss"));
        assert_eq!(p.param("partstat"), Some("ACCEPTED"));
        assert_eq!(p.value, "mailto:m@x.com");
    }

    #[test]
    fn zoned_event_uses_the_iana_zone() {
        let f = feed(&ev("UID:z\r\nDTSTART;TZID=Europe/Rome:20261211T093000\r\nDTEND;TZID=Europe/Rome:20261211T094500"));
        let e = &f.events(WIDE.0, WIDE.1)[0];
        assert_eq!(e.start, ts("2026-12-11T08:30:00Z"));
        assert_eq!(e.end - e.start, 900);
        assert_eq!(e.start_tz, "Europe/Rome");
        assert!(!e.all_day);
    }

    #[test]
    fn windows_zone_names_work() {
        let f = feed(&ev("UID:w\r\nDTSTART;TZID=W. Europe Standard Time:20260715T090000\r\nDTEND;TZID=W. Europe Standard Time:20260715T100000"));
        // Berlin in July is UTC+2.
        assert_eq!(f.events(WIDE.0, WIDE.1)[0].start, ts("2026-07-15T07:00:00Z"));
    }

    #[test]
    fn custom_zone_falls_back_to_the_lic_location_hint() {
        let f = feed(&format!(
            "BEGIN:VTIMEZONE\r\nTZID:Company HQ\r\nX-LIC-LOCATION:America/New_York\r\nEND:VTIMEZONE\r\n{}",
            ev("UID:h\r\nDTSTART;TZID=Company HQ:20261211T090000\r\nDTEND;TZID=Company HQ:20261211T100000")
        ));
        assert_eq!(f.events(WIDE.0, WIDE.1)[0].start, ts("2026-12-11T14:00:00Z"));
    }

    #[test]
    fn vendor_path_zone_ids_are_understood() {
        let tz = resolve_tz("/mozilla.org/20050126_1/Europe/Rome", &HashMap::new()).unwrap();
        assert_eq!(tz.iana_name(), Some("Europe/Rome"));
    }

    #[test]
    fn all_day_event_end_is_exclusive() {
        let f = feed(&ev("UID:d\r\nDTSTART;VALUE=DATE:20261211\r\nDTEND;VALUE=DATE:20261213"));
        let e = &f.events(WIDE.0, WIDE.1)[0];
        assert!(e.all_day);
        assert!(((e.end - e.start) - 2 * 86_400).abs() <= 3_600, "two days, DST aside");
    }

    #[test]
    fn all_day_without_end_lasts_one_day() {
        let f = feed(&ev("UID:d\r\nDTSTART;VALUE=DATE:20261211"));
        let e = &f.events(WIDE.0, WIDE.1)[0];
        assert!(((e.end - e.start) - 86_400).abs() <= 3_600);
    }

    #[test]
    fn duration_replaces_end() {
        let f = feed(&ev("UID:p\r\nDTSTART:20261211T100000Z\r\nDURATION:PT1H30M"));
        let e = &f.events(WIDE.0, WIDE.1)[0];
        assert_eq!(e.end - e.start, 5_400);
        assert_eq!(parse_duration("P1DT2H"), Some(93_600));
        assert_eq!(parse_duration("-PT15M"), Some(-900));
        assert_eq!(parse_duration("P2W"), Some(1_209_600));
        assert_eq!(parse_duration("garbage"), None);
    }

    #[test]
    fn weekly_rule_with_exdate_and_count() {
        let f = feed(&ev("UID:r\r\nDTSTART;TZID=Europe/Rome:20261207T090000\r\nDTEND;TZID=Europe/Rome:20261207T093000\r\nRRULE:FREQ=WEEKLY;COUNT=4\r\nEXDATE;TZID=Europe/Rome:20261214T090000"));
        let starts: Vec<i64> = f.events(WIDE.0, WIDE.1).iter().map(|e| e.start).collect();
        assert_eq!(starts, [ts("2026-12-07T08:00:00Z"), ts("2026-12-21T08:00:00Z"), ts("2026-12-28T08:00:00Z")]);
    }

    #[test]
    fn weekly_by_day_keeps_the_local_time_across_dst() {
        // Europe/Rome leaves DST on 2026-10-25: 09:00 local is 07:00Z before, 08:00Z after.
        let f = feed(&ev("UID:s\r\nDTSTART;TZID=Europe/Rome:20261019T090000\r\nDTEND;TZID=Europe/Rome:20261019T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20261028T000000Z"));
        let starts: Vec<i64> = f.events(WIDE.0, WIDE.1).iter().map(|e| e.start).collect();
        // The 28th is past UNTIL (the 28th at 00:00Z).
        assert_eq!(starts, [ts("2026-10-19T07:00:00Z"), ts("2026-10-21T07:00:00Z"), ts("2026-10-26T08:00:00Z")]);
    }

    #[test]
    fn monthly_nth_weekday_and_last_day() {
        let second_tuesday = feed(&ev("UID:m\r\nDTSTART:20260113T100000Z\r\nDTEND:20260113T110000Z\r\nRRULE:FREQ=MONTHLY;BYDAY=2TU;COUNT=3"));
        let d: Vec<i64> = second_tuesday.events(WIDE.0, WIDE.1).iter().map(|e| e.start).collect();
        assert_eq!(d, [ts("2026-01-13T10:00:00Z"), ts("2026-02-10T10:00:00Z"), ts("2026-03-10T10:00:00Z")]);
        let last_day = feed(&ev("UID:l\r\nDTSTART:20260131T100000Z\r\nDTEND:20260131T110000Z\r\nRRULE:FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3"));
        let d: Vec<i64> = last_day.events(WIDE.0, WIDE.1).iter().map(|e| e.start).collect();
        assert_eq!(d, [ts("2026-01-31T10:00:00Z"), ts("2026-02-28T10:00:00Z"), ts("2026-03-31T10:00:00Z")]);
    }

    #[test]
    fn monthly_on_the_31st_skips_short_months() {
        let f = feed(&ev("UID:m\r\nDTSTART:20260131T100000Z\r\nDTEND:20260131T110000Z\r\nRRULE:FREQ=MONTHLY;COUNT=3"));
        let d: Vec<i64> = f.events(WIDE.0, WIDE.1).iter().map(|e| e.start).collect();
        assert_eq!(d, [ts("2026-01-31T10:00:00Z"), ts("2026-03-31T10:00:00Z"), ts("2026-05-31T10:00:00Z")]);
    }

    #[test]
    fn yearly_and_setpos() {
        let y = feed(&ev("UID:y\r\nDTSTART;VALUE=DATE:20260314\r\nRRULE:FREQ=YEARLY;COUNT=3"));
        assert_eq!(y.events(WIDE.0, WIDE.1).len(), 3);
        // Last weekday of the month.
        let last_wd = feed(&ev("UID:s\r\nDTSTART:20260130T100000Z\r\nDTEND:20260130T110000Z\r\nRRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=2"));
        let d: Vec<i64> = last_wd.events(WIDE.0, WIDE.1).iter().map(|e| e.start).collect();
        assert_eq!(d, [ts("2026-01-30T10:00:00Z"), ts("2026-02-27T10:00:00Z")]);
    }

    #[test]
    fn interval_and_window_limit_an_endless_rule() {
        let f = feed(&ev("UID:e\r\nDTSTART:20260101T100000Z\r\nDTEND:20260101T110000Z\r\nRRULE:FREQ=DAILY;INTERVAL=2"));
        let from = ts("2026-03-01T00:00:00Z");
        let to = ts("2026-03-08T00:00:00Z");
        let starts: Vec<i64> = f.events(from, to).iter().map(|e| e.start).collect();
        // 2026-01-01 + 2n days: Mar 1 is day 59 (odd offset 59 -> not hit), Mar 2 is hit.
        assert_eq!(starts, [ts("2026-03-02T10:00:00Z"), ts("2026-03-04T10:00:00Z"), ts("2026-03-06T10:00:00Z")]);
    }

    #[test]
    fn edited_instance_replaces_its_slot_and_cancelled_one_disappears() {
        let master = ev("UID:r\r\nDTSTART:20261207T090000Z\r\nDTEND:20261207T100000Z\r\nSUMMARY:Sync\r\nRRULE:FREQ=WEEKLY;COUNT=3");
        let moved = ev("UID:r\r\nRECURRENCE-ID:20261214T090000Z\r\nDTSTART:20261214T140000Z\r\nDTEND:20261214T150000Z\r\nSUMMARY:Sync (moved)");
        let cancelled = ev("UID:r\r\nRECURRENCE-ID:20261221T090000Z\r\nDTSTART:20261221T090000Z\r\nDTEND:20261221T100000Z\r\nSTATUS:CANCELLED");
        let f = feed(&format!("{master}{moved}{cancelled}"));
        let evs = f.events(WIDE.0, WIDE.1);
        let got: Vec<(i64, &str)> = evs.iter().map(|e| (e.start, e.title.as_str())).collect();
        assert_eq!(got, [(ts("2026-12-07T09:00:00Z"), "Sync"), (ts("2026-12-14T14:00:00Z"), "Sync (moved)")]);
        let ids: HashSet<&str> = evs.iter().map(|e| e.remote_id.as_str()).collect();
        assert_eq!(ids.len(), evs.len(), "ids are unique");
    }

    #[test]
    fn cancelled_and_untimed_events_are_dropped() {
        let f = feed(&format!("{}{}", ev("UID:c\r\nDTSTART:20261211T100000Z\r\nSTATUS:CANCELLED"), ev("UID:n\r\nSUMMARY:no start")));
        assert!(f.events(WIDE.0, WIDE.1).is_empty());
    }

    #[test]
    fn only_events_in_the_window_are_returned() {
        let f = feed(&format!("{}{}", ev("UID:a\r\nDTSTART:20261201T100000Z\r\nDTEND:20261201T110000Z"), ev("UID:b\r\nDTSTART:20261220T100000Z\r\nDTEND:20261220T110000Z")));
        let got = f.events(ts("2026-12-10T00:00:00Z"), ts("2026-12-30T00:00:00Z"));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].ical_uid, "b");
    }

    #[test]
    fn a_running_event_stays_in_the_window() {
        let f = feed(&ev("UID:a\r\nDTSTART:20261211T100000Z\r\nDTEND:20261211T120000Z"));
        assert_eq!(f.events(ts("2026-12-11T11:00:00Z"), ts("2026-12-12T00:00:00Z")).len(), 1);
    }

    #[test]
    fn meeting_links_come_from_location_description_url_and_vendor_props() {
        let f = feed(&ev("UID:m\r\nDTSTART:20261211T100000Z\r\nDTEND:20261211T110000Z\r\nLOCATION:https://zoom.us/j/123\r\nDESCRIPTION:Agenda https://example.com/doc\r\nX-MICROSOFT-SKYPETEAMSMEETINGURL:https://teams.microsoft.com/l/meetup-join/abc\r\nURL:https://meet.google.com/abc-defg-hij"));
        let evs = f.events(WIDE.0, WIDE.1);
        let kinds: Vec<&str> = evs[0].links.iter().map(|l| l.kind.as_str()).collect();
        assert_eq!(kinds, ["Teams", "Zoom", "Meet"], "a plain document link is not a meeting");
    }

    #[test]
    fn organizer_and_attendees_are_read() {
        let f = feed(&ev("UID:o\r\nDTSTART:20261211T100000Z\r\nDTEND:20261211T110000Z\r\nORGANIZER;CN=Boss:mailto:Boss@X.com\r\nATTENDEE;CN=Ann;PARTSTAT=ACCEPTED;ROLE=OPT-PARTICIPANT:mailto:ann@x.com\r\nATTENDEE;CUTYPE=ROOM:mailto:room@x.com"));
        let e = &f.events(WIDE.0, WIDE.1)[0];
        assert_eq!(e.organizer_email, "boss@x.com");
        assert_eq!(e.attendees.len(), 3);
        assert!(e.attendees[0].organizer);
        assert!(e.attendees.iter().any(|a| a.email == "ann@x.com" && a.optional && a.response == "accepted"));
        assert!(e.attendees.iter().any(|a| a.email == "room@x.com" && a.resource));
        assert_eq!(e.my_response, "");
    }

    #[test]
    fn calendar_name_and_color() {
        let f = parse("BEGIN:VCALENDAR\r\nX-WR-CALNAME:Team\\, Rome\r\nX-APPLE-CALENDAR-COLOR:#FF8800FF\r\nEND:VCALENDAR");
        assert_eq!(f.name.as_deref(), Some("Team, Rome"));
        assert_eq!(f.color.as_deref(), Some("#ff8800"));
        assert_eq!(parse_color("nope"), None);
    }

    #[test]
    fn alarms_do_not_leak_into_the_event() {
        let f = feed(&ev("UID:a\r\nDTSTART:20261211T100000Z\r\nDTEND:20261211T110000Z\r\nSUMMARY:Real\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nSUMMARY:Alarm text\r\nDESCRIPTION:Alarm\r\nEND:VALARM"));
        let e = &f.events(WIDE.0, WIDE.1)[0];
        assert_eq!(e.title, "Real");
        assert_eq!(e.description, "");
    }

    #[test]
    fn broken_input_does_not_panic() {
        for text in ["", "garbage", "BEGIN:VEVENT", "BEGIN:VEVENT\r\nDTSTART:zzz\r\nEND:VEVENT", "BEGIN:VEVENT\r\nDTSTART:20261211T100000Z\r\nRRULE:FREQ=NOPE\r\nEND:VEVENT", "\u{feff}BEGIN:VCALENDAR\r\nEND:VCALENDAR"] {
            let _ = parse(text).events(WIDE.0, WIDE.1);
        }
    }

    #[test]
    fn an_old_endless_rule_still_reaches_today() {
        // 26 years of daily instances sit between DTSTART and the window: more than the cap.
        let f = feed(&ev("UID:old\r\nDTSTART:20000101T100000Z\r\nDTEND:20000101T110000Z\r\nRRULE:FREQ=DAILY"));
        let got = f.events(ts("2026-12-01T00:00:00Z"), ts("2026-12-08T00:00:00Z"));
        assert_eq!(got.len(), 7);
        let weekdays = feed(&ev("UID:wk\r\nDTSTART:20050103T090000Z\r\nDTEND:20050103T100000Z\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR"));
        assert_eq!(weekdays.events(ts("2026-12-07T00:00:00Z"), ts("2026-12-12T00:00:00Z")).len(), 5);
    }

    #[test]
    fn count_is_measured_from_the_first_instance_even_before_the_window() {
        let f = feed(&ev("UID:c\r\nDTSTART:20261201T100000Z\r\nDTEND:20261201T110000Z\r\nRRULE:FREQ=DAILY;COUNT=5"));
        // Instances: Dec 1..5. A window from Dec 4 sees only the last two.
        let got = f.events(ts("2026-12-04T00:00:00Z"), ts("2027-01-01T00:00:00Z"));
        assert_eq!(got.iter().map(|e| e.start).collect::<Vec<_>>(), [ts("2026-12-04T10:00:00Z"), ts("2026-12-05T10:00:00Z")]);
    }

    #[test]
    fn a_runaway_rule_is_capped() {
        let f = feed(&ev("UID:x\r\nDTSTART:20000101T100000Z\r\nDTEND:20000101T110000Z\r\nRRULE:FREQ=DAILY"));
        assert!(f.events(WIDE.0, WIDE.1).len() <= MAX_OCCURRENCES);
    }

    #[test]
    fn missing_title_gets_the_same_placeholder_as_google() {
        let f = feed(&ev("UID:t\r\nDTSTART:20261211T100000Z\r\nDTEND:20261211T110000Z"));
        assert_eq!(f.events(WIDE.0, WIDE.1)[0].title, "(No title)");
    }
}
