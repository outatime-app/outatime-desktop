//! Fake data used until real calendars are connected (M2).

use std::rc::Rc;

use slint::{Color, Model, ModelRc, VecModel};

use crate::ui::{AccountItem, AttendeeItem, CalendarItem, EventItem, SettingsWindow};
use crate::ui::build::{DaySource, DayView, Urls};

pub const DAYS: [(&str, &str); 7] = [
    ("Today", "Thu 10 Dec"),
    ("Tomorrow", "Fri 11 Dec"),
    ("Saturday", "Sat 12 Dec"),
    ("Sunday", "Sun 13 Dec"),
    ("Monday", "Mon 14 Dec"),
    ("Tuesday", "Tue 15 Dec"),
    ("Wednesday", "Wed 16 Dec"),
];

/// Calendar color palette (muted, readable on both themes).
pub const PALETTE: [(u8, u8, u8); 8] = [
    (0x5b, 0x6b, 0xb5), // indigo
    (0x3f, 0x8a, 0x8a), // teal
    (0x7d, 0x8a, 0x3c), // olive
    (0xc0, 0x8a, 0x2c), // ochre
    (0xb5, 0x52, 0x7a), // rose
    (0x8a, 0x5b, 0xb5), // violet
    (0x6b, 0x77, 0x85), // slate
    (0x8a, 0x6a, 0x4a), // brown
];

pub fn pal(i: usize) -> Color {
    let (r, g, b) = PALETTE[i];
    Color::from_rgb_u8(r, g, b)
}

struct Ev<'a> {
    start: &'a str,
    end: &'a str,
    duration: &'a str,
    title: &'a str,
    calendar: &'a str,
    tone: usize,
    link: &'a str,
}

fn ev(e: Ev) -> EventItem {
    EventItem {
        start: e.start.into(),
        clock: crate::ui::live::split_time(e.start).0.into(),
        suffix: crate::ui::live::split_time(e.start).1.into(),
        end: e.end.into(),
        duration: e.duration.into(),
        title: e.title.into(),
        calendar: e.calendar.into(),
        source: ["google", "microsoft", "ics"][e.tone % 3].into(),
        tone: pal(e.tone),
        link: e.link.into(),
        live: false,
        progress: 0.0,
        location: "".into(),
        description: "".into(),
        organizer: "".into(),
        attendees: Default::default(),
        more_attendees: 0,
    }
}

/// Details for the preview of the expandable section.
fn with_details(mut item: EventItem) -> EventItem {
    let guest = |name: &str, status: i32, text: &str| AttendeeItem { name: name.into(), status, status_text: text.into() };
    item.location = "Meeting room 3 · Via Roma 12, Milano".into();
    item.organizer = "Anna Rossi".into();
    item.description = "Agenda:\n1. Status update\n2. Next steps\n\nPlease read the brief before the call.".into();
    item.attendees = ModelRc::new(VecModel::from(vec![
        guest("Anna Rossi", 1, "yes"),
        guest("Luca Bianchi", 1, "yes"),
        guest("Marco Verdi", 3, "maybe"),
        guest("Sara Neri", 2, "no"),
        guest("giulia@example.com", 0, ""),
    ]));
    item.more_attendees = 3;
    item
}

pub fn events_for(day: usize) -> Vec<EventItem> {
    let (work, personal, team) = (("Work", 0), ("Personal", 3), ("Team calendar", 1));
    match day {
        0 => vec![
            with_details(ev(Ev { start: "2:45 PM", end: "4:30 PM", duration: "1h 45m", title: "Product sync", calendar: work.0, tone: work.1, link: "Meet" })),
            with_details(ev(Ev { start: "5:00 PM", end: "5:45 PM", duration: "45m", title: "Weekly planning", calendar: team.0, tone: team.1, link: "Teams" })),
            ev(Ev { start: "6:15 PM", end: "7:00 PM", duration: "45m", title: "Dentist", calendar: personal.0, tone: personal.1, link: "" }),
        ],
        1 => vec![
            ev(Ev { start: "9:30 AM", end: "9:45 AM", duration: "15m", title: "Standup", calendar: work.0, tone: work.1, link: "Meet" }),
            ev(Ev { start: "11:00 AM", end: "12:00 PM", duration: "1h", title: "Design review", calendar: work.0, tone: work.1, link: "Zoom" }),
            ev(Ev { start: "3:00 PM", end: "3:30 PM", duration: "30m", title: "1:1 with Anna", calendar: work.0, tone: work.1, link: "Meet" }),
        ],
        2 | 3 => vec![],
        4 => vec![ev(Ev { start: "10:00 AM", end: "12:00 PM", duration: "2h", title: "Quarterly kickoff", calendar: work.0, tone: work.1, link: "Teams" })],
        _ => vec![
            ev(Ev { start: "9:30 AM", end: "9:45 AM", duration: "15m", title: "Standup", calendar: work.0, tone: work.1, link: "Meet" }),
            ev(Ev { start: "4:00 PM", end: "4:30 PM", duration: "30m", title: "Release sync", calendar: team.0, tone: team.1, link: "Webex" }),
        ],
    }
}

pub fn accounts() -> Vec<AccountItem> {
    let acc = |id: i32, email: &str, kind: &str| AccountItem { id, email: email.into(), provider: if kind == "google" { "Google" } else { "Microsoft" }.into(), kind: kind.into(), status: "Connected".into(), needs_reauth: false, failing: false, calendars: "2 of 3 calendars on".into() };
    let ics = AccountItem { id: 3, email: "Team Rome".into(), provider: "ICS".into(), kind: "ics".into(), status: "Connected".into(), needs_reauth: false, failing: false, calendars: "1 of 1 calendars on".into() };
    vec![acc(1, "matteo@example.com", "google"), acc(2, "team@example.org", "microsoft"), ics]
}

pub struct DemoSource;

impl DaySource for DemoSource {
    fn days(&self) -> usize {
        DAYS.len()
    }

    fn marks(&self) -> Vec<Vec<slint::Color>> {
        (0..DAYS.len())
            .map(|d| {
                let mut tones: Vec<slint::Color> = Vec::new();
                for e in events_for(d) {
                    if tones.len() < crate::ui::build::MAX_MARKS && !tones.contains(&e.tone) {
                        tones.push(e.tone);
                    }
                }
                tones
            })
            .collect()
    }

    fn view(&self, day: usize) -> DayView {
        let day = day.min(DAYS.len() - 1);
        let mut list = events_for(day);
        let next = if day == 0 && !list.is_empty() { Some((list.remove(0), "in 1h 12m".to_string(), Urls::default())) } else { None };
        DayView {
            label: DAYS[day].0.into(),
            sub: DAYS[day].1.into(),
            next,
            list: list.into_iter().map(|e| (e, Urls::default())).collect(),
        }
    }
}

/// Fill the settings window with fake accounts and calendars; a click on a swatch opens the color picker.
pub fn fill_settings(settings: &SettingsWindow) {
    let rows = calendars();
    let calendars = Rc::new(VecModel::from(rows));
    settings.set_accounts(ModelRc::new(VecModel::from(accounts())));
    settings.set_calendars(ModelRc::from(calendars.clone()));
    settings.on_set_calendar_color(move |i, c| {
        if let Some(mut row) = calendars.row_data(i as usize) {
            row.tone = c;
            calendars.set_row_data(i as usize, row);
        }
    });}

pub fn calendars() -> Vec<CalendarItem> {
    let cal = |name: &str, account: &str, tone: usize, enabled: bool, lead: &str| CalendarItem {
        id: 0,
        name: name.into(),
        account: account.into(),
        account_id: if account == "matteo@example.com" { 1 } else if account == "team@example.org" { 2 } else { 3 },
        tone: pal(tone),
        hex: "".into(),
        enabled,
        lead: lead.into(),
        custom_lead: !lead.is_empty() && lead != "off",
        leads: ModelRc::new(VecModel::from(vec![false, false, false, !lead.is_empty() && lead != "off", false])),
    };
    vec![
        cal("Work", "matteo@example.com", 0, true, "10m  2m"),
        cal("Personal", "matteo@example.com", 3, true, "10m"),
        cal("Team calendar", "team@example.org", 1, true, "5m"),
        cal("Birthdays", "matteo@example.com", 4, false, "off"),
        cal("Holidays in Italy", "matteo@example.com", 2, false, "off"),
    ]
}
