//! Provider-independent data model. Times are unix seconds (UTC).

/// Calendar services the app can connect to. The database stores `as_str()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderKind {
    Ics,
    Google,
    Microsoft,
}

impl ProviderKind {
    /// Every provider, in the order the "Add account" menu lists them.
    pub const ALL: [ProviderKind; 3] = [ProviderKind::Ics, ProviderKind::Google, ProviderKind::Microsoft];

    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::Ics => "ics",
            ProviderKind::Google => "google",
            ProviderKind::Microsoft => "microsoft",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// Product name, not translated.
    pub fn display_name(self) -> &'static str {
        match self {
            ProviderKind::Ics => "ICS",
            ProviderKind::Google => "Google",
            ProviderKind::Microsoft => "Microsoft",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub id: i64,
    pub provider: String,
    /// Stable name of the account: the email for sign-in accounts, a feed id for ICS.
    pub email: String,
    /// Name to show instead of `email`, when the provider has a nicer one.
    pub label: Option<String>,
    /// "ok" or "reauth" (refresh token revoked or expired).
    pub status: String,
    pub last_sync: Option<i64>,
    pub last_error: Option<String>,
}

impl Account {
    /// What the user sees as the account's name.
    pub fn title(&self) -> &str {
        self.label.as_deref().filter(|l| !l.is_empty()).unwrap_or(&self.email)
    }

    /// How the account is doing, from its saved status and last error.
    pub fn health(&self) -> Health {
        if self.status == STATUS_REAUTH {
            Health::Reauth
        } else if self.last_error.is_some() {
            Health::Failing
        } else {
            Health::Ok
        }
    }

    /// None for a provider this version does not know (e.g. written by a newer one).
    pub fn kind(&self) -> Option<ProviderKind> {
        ProviderKind::parse(&self.provider)
    }
}

/// What an account's status and last error add up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Ok,
    /// The last sync failed; it is tried again by itself.
    Failing,
    /// The sign-in is gone; only the user can fix it.
    Reauth,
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
    /// `ProviderKind::as_str` of the account.
    pub provider: String,
    /// Color the provider reports for the calendar ("#rrggbb").
    pub provider_color: String,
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
        self.color_override.as_deref().unwrap_or(&self.provider_color)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Hash)]
pub struct Attendee {
    pub name: String,
    pub email: String,
    pub response: String,
    pub organizer: bool,
    pub is_self: bool,
    pub optional: bool,
    pub resource: bool,
}

#[derive(Debug, Clone, PartialEq, Hash)]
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
    pub provider: String,
    /// The calendar's own lead times, if it has them.
    pub calendar_leads: Option<Vec<u32>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(status: &str, last_error: Option<&str>) -> Account {
        Account { id: 1, provider: "google".into(), email: "a@b.c".into(), label: None, status: status.into(), last_sync: None, last_error: last_error.map(String::from) }
    }

    #[test]
    fn health_tells_failing_from_signed_out() {
        assert_eq!(account(STATUS_OK, None).health(), Health::Ok);
        assert_eq!(account(STATUS_OK, Some("network error")).health(), Health::Failing);
        assert_eq!(account(STATUS_REAUTH, None).health(), Health::Reauth);
        assert_eq!(account(STATUS_REAUTH, Some("invalid_grant")).health(), Health::Reauth, "sign-in wins over the error");
    }
}
