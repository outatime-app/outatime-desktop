//! Real data in the UI: popover content from the local cache, settings lists, and the glue
//! between window callbacks and the sync service.

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp, ZonedDateTime};
use slint::{Color, ComponentHandle, Model, ModelRc, VecModel};

use crate::model::{Health, ProviderKind, StoredEvent};
use crate::t;
use crate::timeutil::overlaps;
use crate::store::{LockExt, Store};
use crate::providers::provider::ConnectInput;
use crate::providers::sync::{Cmd, Note, Service};
use crate::ui::{AccountItem, AttendeeItem, CalendarItem, EventItem, SettingsWindow, TrayPopover};
use crate::ui::build::{render_popover, DaySource, DayView, Source, Urls, MAX_MARKS};

/// How many days ahead the popover can scroll (matches the sync window).
const DAYS_AHEAD: usize = 60;

pub fn color_from_hex(hex: &str) -> Color {
    let h = hex.trim_start_matches('#');
    let p = |i: usize| h.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok());
    match (p(0), p(2), p(4)) {
        (Some(r), Some(g), Some(b)) => Color::from_rgb_u8(r, g, b),
        _ => Color::from_rgb_u8(0x6b, 0x77, 0x85),
    }
}

/// "#rrggbb" or "rrggbb", nothing else.
pub fn parse_hex(text: &str) -> Option<(u8, u8, u8)> {
    let h = text.trim().trim_start_matches('#');
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some((p(0)?, p(2)?, p(4)?))
}

pub fn hex_from_rgb((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Logs the time zone in use. When Windows does not tell it, jiff quietly behaves like UTC and every
/// time on screen would be off by the user's offset, so this is worth a line in the log.
pub fn log_time_zone() {
    match TimeZone::try_system() {
        Ok(tz) => tracing::info!("time zone: {}", tz.iana_name().unwrap_or("(no IANA name)")),
        Err(err) => tracing::warn!("cannot read the system time zone, times fall back to UTC: {err}"),
    }
}

fn local(ts: i64) -> DateTime {
    Timestamp::from_second(ts).map(|t| t.to_zoned_datetime(TimeZone::system())).unwrap_or_else(|_| ZonedDateTime::now()).datetime()
}

/// When something happened: "14:05" for today, "12 Dec, 14:05" for another day.
fn fmt_when(ts: i64, now: i64) -> String {
    let (day, today) = (local(ts), local(now));
    if day.date() == today.date() {
        fmt_time(ts)
    } else {
        format!("{}, {}", day.strftime("%-d %b"), fmt_time(ts))
    }
}

/// "2:45 PM"
pub fn fmt_time(ts: i64) -> String {
    let t = local(ts);
    if crate::i18n::uses_12h() { t.strftime("%-I:%M %p").to_string() } else { t.strftime("%H:%M").to_string() }
}

/// The clock of [`fmt_time`] and what follows it, which the interface draws smaller: ("2:45", "PM"),
/// or ("14:45", "") with the 24-hour clock.
pub fn split_time(time: &str) -> (&str, &str) {
    time.split_once(' ').unwrap_or((time, ""))
}

/// "until 4:30 PM, 1h 45m"
pub fn until_text(start: i64, end: i64) -> String {
    format!("{}, {}", t!("until {}", fmt_time(end)), fmt_span(end - start))
}

/// "45m", "2h", "1h 45m"
pub fn fmt_span(secs: i64) -> String {
    let m = secs.max(0) / 60;
    // From a day up the minutes no longer matter: "2d 16h" reads better than "64h 29m".
    if m >= 24 * 60 {
        return match (m / (24 * 60), m % (24 * 60) / 60) {
            (d, 0) => t!("{}d", d),
            (d, h) => t!("{}d {}h", d, h),
        };
    }
    match (m / 60, m % 60) {
        (0, 0) => t!("<1m"),
        (0, m) => t!("{}m", m),
        (h, 0) => t!("{}h", h),
        (h, m) => t!("{}h {}m", h, m),
    }
}

/// How much of `[start, end)` has passed at `now`, from 0 to 1.
pub fn progress_of(start: i64, end: i64, now: i64) -> f32 {
    if end <= start || now <= start {
        return 0.0;
    }
    ((now - start) as f32 / (end - start) as f32).clamp(0.0, 1.0)
}

/// Countdown text for the "Next" card.
pub fn fmt_countdown(start: i64, now: i64) -> String {
    if start > now {
        t!("in {}", fmt_span(start - now))
    } else if now - start < 60 {
        t!("now")
    } else {
        t!("started {} ago", fmt_span(now - start))
    }
}

/// The popover's sync line: how fresh the data is, or that something needs attention.
/// Returns the text and whether it is a problem. Empty without accounts.
pub fn sync_status(accounts: &[crate::model::Account], now: i64) -> (String, bool) {
    if accounts.is_empty() {
        return (String::new(), false);
    }
    if accounts.iter().any(|a| a.health() != Health::Ok) {
        return (t!("Sync problem, click to retry"), true);
    }
    match accounts.iter().map(|a| a.last_sync).min().flatten() {
        None => (t!("Not synced yet"), false),
        Some(ts) if now - ts < 60 => (t!("Updated just now"), false),
        Some(ts) => (t!("Updated {} ago", fmt_span(now - ts)), false),
    }
}

/// [start, end) of the local day `offset` days from today, as unix seconds.
fn day_bounds(offset: usize) -> (i64, i64) {
    let today = ZonedDateTime::now().date();
    let at = |d: Date| crate::timeutil::local_day_start(d).unwrap_or_else(|| d.to_zoned_datetime(TimeZone::UTC).map(|z| z.timestamp().as_second()).unwrap_or_default());
    let d = today.checked_add(Span::new().days(offset as i64)).unwrap_or(today);
    (at(d), at(d.checked_add(Span::new().days(1)).unwrap_or(d)))
}

fn day_labels(offset: usize) -> (String, String) {
    let today = ZonedDateTime::now().date();
    let d = today.checked_add(Span::new().days(offset as i64)).unwrap_or(today);
    let name = match offset {
        0 => t!("Today"),
        1 => t!("Tomorrow"),
        _ => crate::i18n::weekday_name(d),
    };
    (name, crate::i18n::short_date(d))
}

/// How many guests the details list shows before "+N more".
const MAX_GUESTS: usize = 10;
/// Longest notes text shown in the details.
const MAX_NOTES_CHARS: usize = 500;

/// Named and numeric HTML entities, decoded in one pass so "&amp;lt;" becomes "&lt;", not "<".
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let decoded = rest.find(';').filter(|&end| end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "nbsp" => Some(' '),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "amp" => Some('&'),
                _ => {
                    let n = name.strip_prefix('#')?;
                    let code = match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => n.parse().ok()?,
                    };
                    char::from_u32(code)
                }
            };
            c.map(|c| (c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Calendar notes arrive as light HTML: keep the text, break lines where the markup does, and
/// shorten long notes.
pub fn plain_text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match (in_tag, c) {
            (false, '<') => {
                in_tag = true;
                tag.clear();
            }
            (true, '>') => {
                in_tag = false;
                let name = tag.trim_start_matches('/').split(|ch: char| !ch.is_ascii_alphanumeric()).next().unwrap_or("").to_ascii_lowercase();
                if matches!(name.as_str(), "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3") {
                    out.push('\n');
                }
            }
            (true, _) => tag.push(c),
            (false, _) => out.push(c),
        }
    }
    let out = decode_entities(&out);
    // Trim each line and collapse runs of blank lines.
    let mut lines: Vec<&str> = Vec::new();
    for line in out.lines().map(str::trim) {
        if line.is_empty() && lines.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    let text = lines.join("\n").trim().to_string();
    if text.chars().count() > MAX_NOTES_CHARS {
        let cut: String = text.chars().take(MAX_NOTES_CHARS).collect();
        format!("{}…", cut.trim_end())
    } else {
        text
    }
}

fn guest_item(a: &crate::model::Attendee) -> AttendeeItem {
    let (status, status_text) = match a.response.as_str() {
        "accepted" => (1, t!("yes")),
        "declined" => (2, t!("no")),
        "tentative" => (3, t!("maybe")),
        _ => (0, String::new()),
    };
    let name = if !a.name.is_empty() { a.name.clone() } else { a.email.clone() };
    AttendeeItem { name: name.into(), status, status_text: status_text.into() }
}

fn to_item(e: &StoredEvent, now: i64, today: bool) -> (EventItem, Urls) {
    let ev = &e.event;
    let guests: Vec<&crate::model::Attendee> = ev.attendees.iter().filter(|a| !a.resource).collect();
    let organizer = if ev.organizer_self { t!("You") } else { ev.organizer_email.clone() };
    let start = if ev.all_day { t!("All day") } else { fmt_time(ev.start) };
    let (clock, suffix) = if ev.all_day { (start.as_str(), "") } else { split_time(&start) };
    let item = EventItem {
        clock: clock.into(),
        suffix: suffix.into(),
        location: ev.location.clone().into(),
        description: plain_text(&ev.description).into(),
        organizer: organizer.into(),
        attendees: ModelRc::new(VecModel::from(guests.iter().take(MAX_GUESTS).map(|a| guest_item(a)).collect::<Vec<_>>())),
        more_attendees: guests.len().saturating_sub(MAX_GUESTS) as i32,
        start: start.as_str().into(),
        end: if ev.all_day { "".into() } else { fmt_time(ev.end).into() },
        duration: if ev.all_day { "".into() } else { fmt_span(ev.end - ev.start).into() },
        title: ev.title.clone().into(),
        calendar: e.calendar_name.clone().into(),
        source: e.provider.clone().into(),
        tone: color_from_hex(&e.calendar_color),
        link: ev.links.first().map(|l| l.kind.clone()).unwrap_or_default().into(),
        live: today && !ev.all_day && ev.start <= now && now < ev.end,
        progress: if today && !ev.all_day { progress_of(ev.start, ev.end, now) } else { 0.0 },
    };
    let urls = Urls { details: ev.html_link.clone(), join: ev.links.first().map(|l| l.url.clone()).unwrap_or_default() };
    (item, urls)
}

/// Events of one day from the cache. Today hides what already ended.
pub fn build_day_view(events: Vec<StoredEvent>, day: usize, now: i64) -> DayView {
    let (label, sub) = day_labels(day);
    let today = day == 0;
    // Today's first timed event is the "Next" card.
    let next_at = if today { events.iter().position(|e| !e.event.all_day) } else { None };
    let mut next = None;
    let mut list = Vec::new();
    for (i, e) in events.iter().enumerate() {
        let (item, urls) = to_item(e, now, today);
        if Some(i) == next_at {
            next = Some((item, fmt_countdown(e.event.start, now), urls));
        } else {
            list.push((item, urls));
        }
    }
    DayView { label, sub, next, list }
}

pub struct LiveSource {
    pub store: Arc<Mutex<Store>>,
}

impl DaySource for LiveSource {
    fn days(&self) -> usize {
        DAYS_AHEAD
    }

    fn view(&self, day: usize) -> DayView {
        let now = jiff::Timestamp::now().as_second();
        let (start, end) = day_bounds(day);
        let from = if day == 0 { now.max(start) } else { start };
        let events = self.store.lock_recover().events_between(from, end).unwrap_or_else(|e| {
            tracing::error!("cannot read events: {e}");
            Vec::new()
        });
        build_day_view(events, day, now)
    }

    fn sync_status(&self) -> (String, bool) {
        let accounts = self.store.lock_recover().accounts().unwrap_or_default();
        sync_status(&accounts, jiff::Timestamp::now().as_second())
    }

    fn marks(&self) -> Vec<Vec<slint::Color>> {
        let bounds: Vec<(i64, i64)> = (0..DAYS_AHEAD).map(day_bounds).collect();
        let spans = self.store.lock_recover().event_spans(bounds[0].0, bounds[DAYS_AHEAD - 1].1).unwrap_or_default();
        day_marks(&bounds, spans.iter().map(|(start, end, color)| (*start, *end, color_from_hex(color))))
    }
}

/// Per day, the distinct marks (calendar colors) of the events it holds, at most [`MAX_MARKS`].
fn day_marks<T: Clone + PartialEq>(bounds: &[(i64, i64)], events: impl Iterator<Item = (i64, i64, T)>) -> Vec<Vec<T>> {
    let mut marks: Vec<Vec<T>> = vec![Vec::new(); bounds.len()];
    for (start, end, mark) in events {
        for (i, (day_start, day_end)) in bounds.iter().enumerate() {
            if overlaps(start, end, *day_start, *day_end) && marks[i].len() < MAX_MARKS && !marks[i].contains(&mark) {
                marks[i].push(mark.clone());
            }
        }
    }
    marks
}


/// Rebuild the account and calendar lists from the cache.
pub fn refresh_settings(settings: &SettingsWindow, store: &Mutex<Store>) {
    let (accounts, calendars) = {
        let s = store.lock_recover();
        (s.accounts().unwrap_or_default(), s.calendars().unwrap_or_default())
    };
    let account_rows: Vec<AccountItem> = accounts
        .iter()
        .map(|a| {
            let health = a.health();
            let now = jiff::Timestamp::now().as_second();
            let detail = match (&a.last_error, a.last_sync) {
                (Some(err), last) => {
                    let why = if err == "Sign-in expired" || err == crate::providers::provider::REAUTH_CODE { t!("Sign-in expired") } else { crate::providers::provider::describe_code(err) };
                    // The last good sync stays visible next to the problem.
                    match last {
                        Some(ts) => format!("{why}  ·  {}", t!("last sync {}", fmt_when(ts, now))),
                        None => why,
                    }
                }
                (None, Some(ts)) => t!("synced {}", fmt_when(ts, now)),
                (None, None) => t!("not synced yet"),
            };
            AccountItem {
                id: a.id as i32,
                email: a.title().into(),
                kind: a.provider.clone().into(),
                provider: format!("{}  ·  {detail}", a.kind().map_or_else(|| a.provider.clone(), |k| k.display_name().to_string())).into(),
                status: match health {
                    Health::Reauth => t!("Sign-in expired"),
                    Health::Failing => t!("Sync error"),
                    Health::Ok => t!("Connected"),
                }
                .into(),
                needs_reauth: health == Health::Reauth,
                failing: health == Health::Failing,
                calendars: {
                    let mine: Vec<_> = calendars.iter().filter(|c| c.account_id == a.id).collect();
                    t!("{} of {} calendars on", mine.iter().filter(|c| c.enabled).count(), mine.len()).into()
                },
            }
        })
        .collect();
    let calendar_rows: Vec<CalendarItem> = calendars
        .iter()
        .map(|c| CalendarItem {
            id: c.id as i32,
            name: c.name.clone().into(),
            account: c.account_email.clone().into(),
            account_id: c.account_id as i32,
            tone: color_from_hex(c.color()),
            hex: c.color().into(),
            enabled: c.enabled,
            lead: match &c.lead_minutes {
                None => "".into(),
                Some(l) if l.is_empty() => t!("none").into(),
                Some(l) => {
                    let mut l = l.clone();
                    l.sort_unstable_by(|a, b| b.cmp(a));
                    l.iter().map(|m| format!("{m}m")).collect::<Vec<_>>().join("  ").into()
                }
            },
            custom_lead: c.lead_minutes.is_some(),
            leads: ModelRc::new(VecModel::from(crate::ui::prefs::LEADS.iter().map(|m| c.lead_minutes.as_ref().is_some_and(|l| l.contains(m))).collect::<Vec<bool>>())),
        })
        .collect();
    settings.set_accounts(ModelRc::new(VecModel::from(account_rows)));
    settings.set_calendars(ModelRc::new(VecModel::from(calendar_rows)));
}

/// Callback for the sync service: applies its notes on the UI thread.
pub fn notifier(settings: slint::Weak<SettingsWindow>, popover: slint::Weak<TrayPopover>, store: Arc<Mutex<Store>>, source: Source) -> Arc<dyn Fn(Note) + Send + Sync> {
    Arc::new(move |note| {
        if matches!(note, Note::Changed | Note::SyncDone { .. }) {
            crate::ui::tray::request_refresh();
        }
        if let Note::SyncFailed { id, title, reason, reauth } = note {
            let _ = slint::invoke_from_event_loop(move || crate::alerts::sync_alert::report(crate::alerts::sync_alert::Failing { id, title, reason, reauth }));
            return;
        }
        let (store, source, preview) = (store.clone(), source.clone(), source.clone());
        let _ = settings.upgrade_in_event_loop(move |s| match note {
            Note::Changed => {
                refresh_settings(&s, &store);
                crate::ui::samples::day(&s, preview.as_ref());
            }
            Note::LoginPending(p) => {
                s.set_login_pending(p);
                if p {
                    s.set_note("".into());
                }
            }
            Note::Message(m) => s.set_note(m.into()),
            Note::SuggestedName { url, name } => {
                // Only while the form still shows that address and the name has not been filled in.
                if s.get_ics_open() && s.get_ics_url().trim() == url.trim() && s.get_ics_name().is_empty() {
                    s.set_ics_name(name.into());
                }
            }
            Note::Connected => {
                s.set_ics_open(false);
                s.set_ics_url("".into());
                s.set_ics_name("".into());
            }
            Note::SyncFailed { .. } => {}
            Note::SyncDone { id, ok } => {
                // Only the account the user is waiting for drives the button and the toast.
                if s.get_sync_id() == id as i32 && s.get_sync_state() == 1 {
                    s.set_sync_state(if ok { 2 } else { 3 });
                }
                crate::ui::samples::day(&s, preview.as_ref());
            }
        });
        // A hidden popover catches up when it is shown.
        let _ = popover.upgrade_in_event_loop(move |p| {
            if p.window().is_visible() {
                render_popover(&p, source.as_ref());
            }
        });
    })
}

/// Connect the settings window to the sync service.
pub fn attach_settings(settings: &SettingsWindow, service: Rc<Service>) {
    let id_of_account = |s: &SettingsWindow, i: i32| s.get_accounts().row_data(i as usize).map(|a| a.id as i64);
    let id_of_calendar = |s: &SettingsWindow, i: i32| s.get_calendars().row_data(i as usize).map(|c| c.id as i64);

    {
        let svc = service.clone();
        settings.on_add_account(move || svc.send(Cmd::AddAccount(ProviderKind::Google, ConnectInput::Interactive)));
    }
    {
        let svc = service.clone();
        settings.on_add_microsoft(move || svc.send(Cmd::AddAccount(ProviderKind::Microsoft, ConnectInput::Interactive)));
    }
    {
        let svc = service.clone();
        let weak = settings.as_weak();
        settings.on_add_ics(move |url, name| {
            let (url, name) = (url.to_string(), name.trim().to_string());
            // Empty means: the feed's own name, or its host.
            let name = Some(name).filter(|n| !n.is_empty());
            if let Some(err) = name.as_deref().and_then(crate::providers::ics::name_error) {
                if let Some(s) = weak.upgrade() {
                    s.set_note(err.into());
                }
                return;
            }
            svc.send(Cmd::AddAccount(ProviderKind::Ics, ConnectInput::Url { url, name }));
        });
    }
    {
        let svc = service.clone();
        settings.on_ics_url_edited(move |url| svc.send(Cmd::SuggestName(url.to_string())));
    }
    {
        let svc = service.clone();
        settings.on_cancel_login(move || svc.send(Cmd::CancelLogin));
    }
    {
        let (svc, weak) = (service.clone(), settings.as_weak());
        settings.on_sync_account(move |i| {
            if let Some(id) = weak.upgrade().and_then(|s| id_of_account(&s, i)) {
                svc.send(Cmd::SyncAccount(id));
            }
        });
    }
    {
        let (svc, weak) = (service.clone(), settings.as_weak());
        settings.on_reconnect_account(move |i| {
            if let Some(id) = weak.upgrade().and_then(|s| id_of_account(&s, i)) {
                svc.send(Cmd::Reconnect(id));
            }
        });
    }
    {
        let (svc, weak) = (service.clone(), settings.as_weak());
        settings.on_remove_account(move |i| {
            if let Some(id) = weak.upgrade().and_then(|s| id_of_account(&s, i)) {
                svc.send(Cmd::RemoveAccount(id));
            }
        });
    }
    {
        let (svc, weak) = (service.clone(), settings.as_weak());
        settings.on_calendar_toggled(move |i, enabled| {
            if let Some(id) = weak.upgrade().and_then(|s| id_of_calendar(&s, i)) {
                svc.send(Cmd::CalendarEnabled(id, enabled));
            }
        });
    }
    {
        // Starting from the calendar's own list, or from the global one if it has none yet.
        let (svc, weak) = (service.clone(), settings.as_weak());
        settings.on_calendar_lead_toggled(move |i, j, on| {
            let Some(s) = weak.upgrade() else { return };
            let Some(row) = s.get_calendars().row_data(i as usize) else { return };
            let Some(&minutes) = crate::ui::prefs::LEADS.get(j as usize) else { return };
            let current: Vec<bool> = if row.custom_lead { row.leads.iter().collect() } else { s.get_lead_on().iter().collect() };
            let mut leads = crate::ui::prefs::leads_from_flags(&current);
            crate::ui::prefs::set_lead(&mut leads, minutes, on);
            svc.send(Cmd::CalendarLeads(row.id as i64, Some(leads)));
        });
    }
    {
        let (svc, weak) = (service.clone(), settings.as_weak());
        settings.on_calendar_lead_reset(move |i| {
            if let Some(row) = weak.upgrade().and_then(|s| s.get_calendars().row_data(i as usize)) {
                svc.send(Cmd::CalendarLeads(row.id as i64, None));
            }
        });
    }
    {
        let (svc, weak) = (service.clone(), settings.as_weak());
        settings.on_set_calendar_color(move |i, c| {
            if let Some(id) = weak.upgrade().and_then(|s| id_of_calendar(&s, i)) {
                svc.send(Cmd::CalendarColor(id, Some(hex_from_rgb((c.red(), c.green(), c.blue())))));
            }
        });
    }
    {
        // Typed hex; anything that is not a color is ignored.
        let (svc, weak) = (service.clone(), settings.as_weak());
        settings.on_custom_calendar_color(move |i, text| {
            let Some(rgb) = parse_hex(&text) else { return };
            if let Some(id) = weak.upgrade().and_then(|s| id_of_calendar(&s, i)) {
                svc.send(Cmd::CalendarColor(id, Some(hex_from_rgb(rgb))));
            }
        });
    }
    {
        // Back to the color the calendar has upstream.
        let (svc, weak) = (service, settings.as_weak());
        settings.on_reset_calendar_color(move |i| {
            if let Some(id) = weak.upgrade().and_then(|s| id_of_calendar(&s, i)) {
                svc.send(Cmd::CalendarColor(id, None));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(last_sync: Option<i64>, last_error: Option<&str>) -> crate::model::Account {
        crate::model::Account { id: 1, provider: "ics".into(), email: "x".into(), status: crate::model::STATUS_OK.into(), last_sync, last_error: last_error.map(String::from), label: None }
    }

    #[test]
    fn sync_status_reports_freshness_and_problems() {
        assert_eq!(sync_status(&[], 1000), (String::new(), false));
        assert!(sync_status(&[account(Some(990), None)], 1000).0.len() > 3);
        assert!(!sync_status(&[account(Some(990), None)], 1000).1);
        assert!(sync_status(&[account(Some(990), Some("boom"))], 1000).1, "an error is a problem");
        let two = [account(Some(990), None), account(Some(1000 - 7200), None)];
        assert!(sync_status(&two, 1000).0.contains("2h"), "the oldest account counts");
        assert!(!sync_status(&[account(None, None)], 1000).1);
    }

    #[test]
    fn fmt_when_adds_the_date_for_other_days() {
        let ts = 1_781_170_200;
        assert_eq!(fmt_when(ts, ts + 60), fmt_time(ts), "same day: the time only");
        let later = fmt_when(ts, ts + 3 * 86_400);
        assert!(later.contains(", ") && later.ends_with(&fmt_time(ts)), "{later}");
    }

    #[test]
    fn day_marks_collect_distinct_colors_up_to_three() {
        let bounds = [(0, 100), (100, 200)];
        let events = [(10, 20, 'a'), (30, 40, 'a'), (50, 60, 'b'), (70, 80, 'c'), (90, 95, 'd'), (150, 160, 'b')];
        assert_eq!(day_marks(&bounds, events.into_iter()), [vec!['a', 'b', 'c'], vec!['b']]);
    }

    #[test]
    fn day_marks_cover_every_day_an_event_touches() {
        let day = 86_400;
        let bounds: Vec<(i64, i64)> = (0..4).map(|i| (i * day, (i + 1) * day)).collect();
        let busy = |events: &[(i64, i64)]| -> Vec<bool> { day_marks(&bounds, events.iter().map(|(s, e)| (*s, *e, 'x'))).iter().map(|m| !m.is_empty()).collect() };
        assert_eq!(busy(&[(day + 10, day + 20), (2 * day - 5, 3 * day + 5)]), [false, true, true, true]);
        assert_eq!(busy(&[(0, 0)]), [true, false, false, false], "zero length");
    }

    #[test]
    fn notes_lose_markup_and_keep_line_breaks() {
        assert_eq!(plain_text("Agenda:<br>1. Status<br/><br/><br/>Bring <b>slides</b> &amp; notes"), "Agenda:\n1. Status\n\nBring slides & notes");
        assert_eq!(plain_text("<p>One</p><p>Two</p>"), "One\n\nTwo", "paragraphs are set apart");
        assert_eq!(plain_text("  \n "), "");
        assert_eq!(plain_text("It&#8217;s &#x41; &apos;ok&apos; &amp;lt; AT&T &unknown; & done"), "It\u{2019}s A 'ok' &lt; AT&T &unknown; & done");
        let long = plain_text(&"x".repeat(900));
        assert_eq!(long.chars().count(), 501);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn guests_hide_rooms_and_cap_the_list() {
        let mut e = stored("Sync", 100, 200, false);
        e.event.attendees = (0..13)
            .map(|i| crate::model::Attendee { name: format!("g{i}"), email: format!("g{i}@x.com"), response: "accepted".into(), organizer: false, is_self: false, optional: false, resource: i == 0 })
            .collect();
        let (item, _) = to_item(&e, 0, true);
        // 12 people besides the room: 10 shown, 2 more.
        assert_eq!((item.attendees.row_count(), item.more_attendees), (10, 2));
    }
    use crate::model::{EventRec, MeetingLink};

    fn stored(title: &str, start: i64, end: i64, all_day: bool) -> StoredEvent {
        StoredEvent {
            event: EventRec {
                title: title.into(),
                start,
                end,
                all_day,
                html_link: "https://cal/e".into(),
                links: vec![MeetingLink { kind: "Meet".into(), url: "https://meet.google.com/x".into(), code: None }],
                ..Default::default()
            },
            calendar_id: 1,
            calendar_name: "Work".into(),
            calendar_color: "#5b6bb5".into(),
            account_email: "me@x.com".into(),
            provider: "google".into(),
            calendar_leads: None,
        }
    }

    #[test]
    fn spans_and_countdowns() {
        assert_eq!(fmt_span(30), "<1m");
        assert_eq!(fmt_span(45 * 60), "45m");
        assert_eq!(fmt_span(2 * 3600), "2h");
        assert_eq!(fmt_span(6300), "1h 45m");
        assert_eq!(fmt_span(23 * 3600 + 59 * 60), "23h 59m");
        assert_eq!(fmt_span(24 * 3600), "1d");
        // From a day up the minutes are dropped, not rounded.
        assert_eq!(fmt_span(24 * 3600 + 30 * 60), "1d");
        assert_eq!(fmt_span(24 * 3600 + 59 * 60), "1d");
        assert_eq!(fmt_span(25 * 3600 + 59 * 60), "1d 1h");
        assert_eq!(fmt_span(64 * 3600 + 29 * 60), "2d 16h");
        assert_eq!(fmt_countdown(1000 + 3 * 86_400, 1000), "in 3d");
        assert_eq!(fmt_countdown(1000 + 3600, 1000), "in 1h");
        assert_eq!(fmt_countdown(1000, 1030), "now");
        assert_eq!(fmt_countdown(1000, 1000 + 300), "started 5m ago");
    }

    #[test]
    fn hex_parsing_is_strict() {
        assert_eq!(parse_hex("#5b6bb5"), Some((0x5b, 0x6b, 0xb5)));
        assert_eq!(parse_hex("  FFAA00 "), Some((255, 170, 0)));
        assert_eq!(parse_hex("#fff"), None);
        assert_eq!(parse_hex("#gg0000"), None);
        assert_eq!(parse_hex("#5b6bb5aa"), None);
        assert_eq!(parse_hex("ééé"), None);
    }

    #[test]
    fn colors() {
        assert_eq!(color_from_hex("#5b6bb5"), Color::from_rgb_u8(0x5b, 0x6b, 0xb5));
        assert_eq!(color_from_hex("garbage"), Color::from_rgb_u8(0x6b, 0x77, 0x85));
        assert_eq!(hex_from_rgb((0x5b, 0x6b, 0xb5)), "#5b6bb5");
    }

    #[test]
    fn today_view_picks_first_timed_event_as_next() {
        let now = 10_000;
        let v = build_day_view(
            vec![stored("Holiday", 0, 86_400, true), stored("Standup", now - 60, now + 900, false), stored("Review", now + 3600, now + 7200, false)],
            0,
            now,
        );
        let (next, next_in, urls) = v.next.unwrap();
        assert_eq!(next.title.as_str(), "Standup");
        assert!(next.live);
        assert_eq!(next_in, "started 1m ago");
        assert_eq!(urls.join, "https://meet.google.com/x");
        assert_eq!(urls.details, "https://cal/e");
        assert_eq!(v.list.iter().map(|(e, _)| e.title.to_string()).collect::<Vec<_>>(), ["Holiday", "Review"]);
        assert_eq!(v.list[0].0.start.as_str(), "All day");
        assert_eq!(v.list[0].0.end.as_str(), "");
        assert_eq!(v.list[1].0.link.as_str(), "Meet");
    }

    #[test]
    fn other_days_have_no_next_card() {
        let v = build_day_view(vec![stored("A", 100, 200, false)], 1, 0);
        assert!(v.next.is_none());
        assert_eq!(v.list.len(), 1);
        assert_eq!(v.label, "Tomorrow");
    }

    #[test]
    fn progress_runs_from_start_to_end() {
        assert_eq!(progress_of(100, 200, 50), 0.0);
        assert_eq!(progress_of(100, 200, 150), 0.5);
        assert_eq!(progress_of(100, 200, 300), 1.0);
        assert_eq!(progress_of(100, 100, 100), 0.0, "zero length");
    }

    #[test]
    fn day_bounds_are_consecutive() {
        let (a, b) = day_bounds(0);
        let (c, _) = day_bounds(1);
        assert_eq!(b, c);
        assert!(b - a >= 23 * 3600 && b - a <= 25 * 3600);
    }

    #[test]
    fn clock_times_use_the_12_or_24_hour_format() {
        let t = jiff::civil::date(2026, 12, 11).at(14, 5, 0, 0);
        assert_eq!(t.strftime("%-I:%M %p").to_string(), "2:05 PM");
        assert_eq!(t.strftime("%H:%M").to_string(), "14:05");
        let night = jiff::civil::date(2026, 12, 11).at(0, 5, 0, 0);
        assert_eq!(night.strftime("%-I:%M %p").to_string(), "12:05 AM");
        assert_eq!(night.strftime("%H:%M").to_string(), "00:05");
    }

    #[test]
    fn local_time_round_trips_through_a_timestamp() {
        let ts = 1_781_170_200;
        let dt = local(ts);
        let back = dt.to_zoned_datetime(TimeZone::system()).map(|z| z.timestamp().as_second()).unwrap();
        assert_eq!(back, ts);
    }

    #[test]
    fn the_system_time_zone_can_be_read() {
        // If this fails, every time shown would be UTC; see `log_time_zone`.
        assert!(TimeZone::try_system().is_ok());
    }

    #[test]
    fn local_times_follow_the_system_offset() {
        let ts = 1_781_170_200;
        let zoned = Timestamp::from_second(ts).unwrap().to_zoned_datetime(TimeZone::system());
        let utc = Timestamp::from_second(ts).unwrap().to_zoned_datetime(TimeZone::UTC).datetime();
        let offset = i64::from(zoned.offset().seconds());
        let shown = local(ts);
        assert_eq!(shown, zoned.datetime());
        assert_eq!(shown.to_zoned_datetime(TimeZone::UTC).unwrap().timestamp().as_second() - utc.to_zoned_datetime(TimeZone::UTC).unwrap().timestamp().as_second(), offset);
    }
}
