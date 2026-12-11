//! Provider-independent data model. Times are unix seconds (UTC).

#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub id: i64,
    pub provider: String,
    pub email: String,
    /// "ok" or "reauth" (refresh token revoked or expired).
    pub status: String,
    pub last_sync: Option<i64>,
    pub last_error: Option<String>,
}

pub const STATUS_OK: &str = "ok";
pub const STATUS_REAUTH: &str = "reauth";
/// Status of an event the provider reports as cancelled.
pub const EVENT_CANCELLED: &str = "cancelled";

/// A calendar as reported by the provider.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteCalendar {
    pub remote_id: String,
    pub name: String,
    /// "#rrggbb"
    pub color: String,
    pub primary: bool,
    pub selected: bool,
    pub access_role: String,
    pub time_zone: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Calendar {
    pub id: i64,
    pub account_id: i64,
    pub remote_id: String,
    pub name: String,
    pub account_email: String,
    pub google_color: String,
    pub color_override: Option<String>,
    pub enabled: bool,
    pub sync_token: Option<String>,
    /// When the stored events were last downloaded in full (unix seconds).
    pub full_at: Option<i64>,
    /// Reminder lead times for this calendar; None = use the global ones.
    pub lead_minutes: Option<Vec<u32>>,
}

/// "10,5,1" -> [10, 5, 1]. Empty or junk entries are dropped.
pub fn parse_leads(text: &str) -> Vec<u32> {
    text.split(',').filter_map(|p| p.trim().parse().ok()).collect()
}

pub fn join_leads(leads: &[u32]) -> String {
    leads.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

impl Calendar {
    pub fn color(&self) -> &str {
        self.color_override.as_deref().unwrap_or(&self.google_color)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Attendee {
    pub name: String,
    pub email: String,
    pub response: String,
    pub organizer: bool,
    pub is_self: bool,
    pub optional: bool,
    pub resource: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeetingLink {
    /// "Meet", "Zoom", "Teams", "Webex" or "Link"
    pub kind: String,
    pub url: String,
    pub code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EventRec {
    pub remote_id: String,
    pub ical_uid: String,
    pub html_link: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub start_tz: String,
    pub location: String,
    pub description: String,
    pub status: String,
    pub recurring_id: String,
    pub organizer_email: String,
    pub organizer_self: bool,
    pub creator_email: String,
    pub creator_self: bool,
    pub my_response: String,
    pub transparency: String,
    pub visibility: String,
    pub event_type: String,
    pub updated: String,
    pub attachments_json: String,
    pub attendees: Vec<Attendee>,
    pub links: Vec<MeetingLink>,
    pub raw: String,
}

/// What the user and the scheduler have already done for one event.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AlertState {
    /// Start the state refers to. If the event moves, the state no longer applies.
    pub start: i64,
    pub dismissed: bool,
    pub snoozed_until: Option<i64>,
    pub postponed_until: Option<i64>,
    /// Alert times (unix seconds) that were already shown.
    pub fired: Vec<i64>,
}

impl AlertState {
    pub fn fresh(start: i64) -> Self {
        Self { start, ..Default::default() }
    }
}

/// An event joined with its calendar, as read for display.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredEvent {
    pub event: EventRec,
    pub calendar_id: i64,
    pub calendar_name: String,
    pub calendar_color: String,
    pub account_email: String,
    /// The calendar's own lead times, if it has them.
    pub calendar_leads: Option<Vec<u32>>,
}
