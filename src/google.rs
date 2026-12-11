//! Google Calendar API v3 (read-only).

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde_json::Value;

use crate::links::{self, EntryPoint};
use crate::model::{Attendee, EventRec, RemoteCalendar};
use crate::provider::{ApiError, CalendarProvider, EventsRequest, EventsResult};

const API: &str = "https://www.googleapis.com/calendar/v3";

pub struct GoogleProvider {
    http: reqwest::Client,
}

impl GoogleProvider {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }

    async fn get(&self, token: &str, url: &str, query: &[(&str, String)]) -> Result<Value, ApiError> {
        let resp = self
            .http
            .get(url)
            .bearer_auth(token)
            .query(query)
            .send()
            .await
            .map_err(|e| ApiError::Network(e.without_url().to_string()))?;
        let status = resp.status().as_u16();
        match status {
            200 => resp.json::<Value>().await.map_err(|e| ApiError::Other(crate::t!("bad response: {}", e))),
            401 => Err(ApiError::Unauthorized),
            410 => Err(ApiError::Gone),
            _ => {
                let body = resp.text().await.unwrap_or_default();
                let msg = serde_json::from_str::<Value>(&body)
                    .ok()
                    .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
                    .unwrap_or_default();
                Err(ApiError::Http(status, msg))
            }
        }
    }

    /// Email address of the signed-in account.
    pub async fn account_email(&self, token: &str) -> Result<String, ApiError> {
        let v = self.get(token, "https://openidconnect.googleapis.com/v1/userinfo", &[]).await?;
        v["email"].as_str().map(str::to_lowercase).ok_or_else(|| ApiError::Other("account has no email".into()))
    }
}

impl CalendarProvider for GoogleProvider {
    async fn list_calendars(&self, token: &str) -> Result<Vec<RemoteCalendar>, ApiError> {
        let mut out = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let mut q = vec![("maxResults", "250".to_string()), ("showHidden", "false".to_string())];
            if let Some(p) = &page {
                q.push(("pageToken", p.clone()));
            }
            let v = self.get(token, &format!("{API}/users/me/calendarList"), &q).await?;
            out.extend(parse_calendar_list(&v));
            page = v["nextPageToken"].as_str().map(str::to_owned);
            if page.is_none() {
                return Ok(out);
            }
        }
    }

    async fn fetch_events(&self, token: &str, calendar_id: &str, req: &EventsRequest) -> Result<EventsResult, ApiError> {
        let url = format!("{API}/calendars/{}/events", encode_path(calendar_id));
        let mut result = EventsResult::default();
        let mut page: Option<String> = None;
        loop {
            let mut q = vec![
                ("singleEvents", "true".to_string()),
                ("showDeleted", "true".to_string()),
                ("maxResults", "250".to_string()),
            ];
            match req {
                EventsRequest::Window { from, to } => {
                    q.push(("timeMin", rfc3339(*from)));
                    q.push(("timeMax", rfc3339(*to)));
                }
                EventsRequest::Incremental { sync_token } => q.push(("syncToken", sync_token.clone())),
            }
            if let Some(p) = &page {
                q.push(("pageToken", p.clone()));
            }
            let v = self.get(token, &url, &q).await?;
            let (mut up, mut del) = parse_events_page(&v);
            result.upserts.append(&mut up);
            result.deleted.append(&mut del);
            page = v["nextPageToken"].as_str().map(str::to_owned);
            if page.is_none() {
                result.next_sync_token = v["nextSyncToken"].as_str().map(str::to_owned);
                return Ok(result);
            }
        }
    }
}

fn rfc3339(ts: i64) -> String {
    Timestamp::from_second(ts).unwrap_or(Timestamp::UNIX_EPOCH).to_string()
}

/// Percent-encode a calendar id for use as a URL path segment ("@" and "#" are common in ids).
fn encode_path(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn parse_calendar_list(v: &Value) -> Vec<RemoteCalendar> {
    let s = |x: &Value| x.as_str().unwrap_or_default().to_string();
    v["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|c| !c["deleted"].as_bool().unwrap_or(false) && !c["hidden"].as_bool().unwrap_or(false))
                .filter(|c| c["id"].is_string())
                .map(|c| RemoteCalendar {
                    remote_id: s(&c["id"]),
                    name: if c["summaryOverride"].is_string() { s(&c["summaryOverride"]) } else { s(&c["summary"]) },
                    color: if c["backgroundColor"].is_string() { s(&c["backgroundColor"]) } else { "#5b6bb5".into() },
                    primary: c["primary"].as_bool().unwrap_or(false),
                    selected: c["selected"].as_bool().unwrap_or(false),
                    access_role: s(&c["accessRole"]),
                    time_zone: s(&c["timeZone"]),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Returns (events to store, ids of removed events).
pub fn parse_events_page(v: &Value) -> (Vec<EventRec>, Vec<String>) {
    let mut up = Vec::new();
    let mut del = Vec::new();
    for item in v["items"].as_array().into_iter().flatten() {
        let id = item["id"].as_str().unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        if item["status"].as_str() == Some(crate::model::EVENT_CANCELLED) {
            del.push(id.to_string());
        } else if let Some(e) = parse_event(item) {
            up.push(e);
        }
    }
    (up, del)
}

/// (unix seconds, all-day, time zone name)
fn parse_when(w: &Value) -> Option<(i64, bool, String)> {
    if let Some(dt) = w["dateTime"].as_str() {
        let ts = dt.parse::<Timestamp>().ok()?.as_second();
        return Some((ts, false, w["timeZone"].as_str().unwrap_or_default().to_string()));
    }
    let d: Date = w["date"].as_str()?.parse().ok()?;
    Some((local_day_start(d)?, true, w["timeZone"].as_str().unwrap_or_default().to_string()))
}

/// Unix time of the first moment of `d` in the local zone. Where a DST change skips midnight,
/// the first hour that exists is used instead of dropping the event.
pub(crate) fn local_day_start(d: Date) -> Option<i64> {
    d.to_zoned_datetime(TimeZone::system()).ok().map(|z| z.timestamp().as_second())
}

pub fn parse_event(e: &Value) -> Option<EventRec> {
    let s = |x: &Value| x.as_str().unwrap_or_default().to_string();
    let (start, all_day, start_tz) = parse_when(&e["start"])?;
    let (end, _, _) = parse_when(&e["end"]).unwrap_or((start, all_day, String::new()));

    let attendees: Vec<Attendee> = e["attendees"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| Attendee {
                    name: s(&x["displayName"]),
                    email: s(&x["email"]),
                    response: s(&x["responseStatus"]),
                    organizer: x["organizer"].as_bool().unwrap_or(false),
                    is_self: x["self"].as_bool().unwrap_or(false),
                    optional: x["optional"].as_bool().unwrap_or(false),
                    resource: x["resource"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default();
    let my_response = attendees.iter().find(|a| a.is_self).map(|a| a.response.clone()).unwrap_or_default();

    let entry_points: Vec<EntryPoint> = e["conferenceData"]["entryPoints"]
        .as_array()
        .map(|eps| {
            eps.iter()
                .filter(|p| p["entryPointType"].as_str() == Some("video"))
                .filter_map(|p| {
                    Some(EntryPoint {
                        uri: p["uri"].as_str()?.to_string(),
                        code: p["meetingCode"].as_str().or_else(|| p["pin"].as_str()).map(str::to_owned),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let location = s(&e["location"]);
    let description = s(&e["description"]);
    let links = links::extract(&entry_points, e["hangoutLink"].as_str().unwrap_or_default(), &location, &description);

    Some(EventRec {
        remote_id: s(&e["id"]),
        ical_uid: s(&e["iCalUID"]),
        html_link: s(&e["htmlLink"]),
        title: if e["summary"].is_string() { s(&e["summary"]) } else { "(No title)".into() },
        start,
        end,
        all_day,
        start_tz,
        location,
        description,
        status: s(&e["status"]),
        recurring_id: s(&e["recurringEventId"]),
        organizer_email: s(&e["organizer"]["email"]),
        organizer_self: e["organizer"]["self"].as_bool().unwrap_or(false),
        creator_email: s(&e["creator"]["email"]),
        creator_self: e["creator"]["self"].as_bool().unwrap_or(false),
        my_response,
        transparency: if e["transparency"].is_string() { s(&e["transparency"]) } else { "opaque".into() },
        visibility: s(&e["visibility"]),
        event_type: if e["eventType"].is_string() { s(&e["eventType"]) } else { "default".into() },
        updated: s(&e["updated"]),
        attachments_json: e["attachments"].to_string(),
        attendees,
        links,
        raw: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn simple_timed_event_with_meet() {
        let e = json!({
            "id": "e1", "iCalUID": "e1@google.com", "status": "confirmed", "summary": "Standup",
            "htmlLink": "https://www.google.com/calendar/event?eid=abc",
            "start": {"dateTime": "2026-12-11T09:30:00+01:00", "timeZone": "Europe/Rome"},
            "end": {"dateTime": "2026-12-11T09:45:00+01:00"},
            "organizer": {"email": "boss@x.com"}, "creator": {"email": "boss@x.com", "self": false},
            "hangoutLink": "https://meet.google.com/abc-defg-hij",
            "conferenceData": {"entryPoints": [
                {"entryPointType": "video", "uri": "https://meet.google.com/abc-defg-hij", "meetingCode": "abc-defg-hij"},
                {"entryPointType": "phone", "uri": "tel:+39123"}]},
            "attendees": [
                {"email": "me@x.com", "self": true, "responseStatus": "accepted"},
                {"email": "boss@x.com", "displayName": "Boss", "organizer": true, "responseStatus": "accepted"}]
        });
        let r = parse_event(&e).unwrap();
        assert_eq!(r.title, "Standup");
        assert_eq!(r.end - r.start, 900);
        assert!(!r.all_day);
        assert_eq!(r.start_tz, "Europe/Rome");
        assert_eq!(r.my_response, "accepted");
        assert_eq!(r.attendees.len(), 2);
        assert!(r.attendees[1].organizer);
        assert_eq!(r.links.len(), 1, "phone entry ignored, hangout deduplicated");
        assert_eq!(r.links[0].kind, "Meet");
        assert_eq!(r.transparency, "opaque");
        assert!(r.raw.contains("\"iCalUID\""));
    }

    #[test]
    fn all_day_event_and_missing_title() {
        let e = json!({"id": "d1", "status": "confirmed", "start": {"date": "2026-12-25"}, "end": {"date": "2026-12-26"}});
        let r = parse_event(&e).unwrap();
        assert!(r.all_day);
        assert_eq!(r.title, "(No title)");
        assert_eq!(r.end - r.start, 86400, "local midnight to midnight (no DST change on this date)");
    }

    #[test]
    fn zoom_in_description_without_conference_data() {
        let e = json!({
            "id": "z1", "summary": "Review", "status": "confirmed",
            "start": {"dateTime": "2026-12-11T11:00:00Z"}, "end": {"dateTime": "2026-12-11T12:00:00Z"},
            "description": "Join https://acme.zoom.us/j/123456789?pwd=abc"
        });
        let r = parse_event(&e).unwrap();
        assert_eq!(r.links[0].kind, "Zoom");
    }

    #[test]
    fn cancelled_goes_to_deleted_and_bad_dates_are_skipped() {
        let page = json!({"items": [
            {"id": "gone", "status": "cancelled"},
            {"id": "ok", "status": "confirmed", "start": {"dateTime": "2026-12-11T11:00:00Z"}, "end": {"dateTime": "2026-12-11T12:00:00Z"}},
            {"id": "broken", "status": "confirmed", "start": {"dateTime": "garbage"}, "end": {}}
        ]});
        let (up, del) = parse_events_page(&page);
        assert_eq!(del, ["gone"]);
        assert_eq!(up.len(), 1);
        assert_eq!(up[0].remote_id, "ok");
    }

    #[test]
    fn calendar_list_parsing() {
        let v = json!({"items": [
            {"id": "me@x.com", "summary": "me@x.com", "primary": true, "backgroundColor": "#9fe1e7", "accessRole": "owner", "timeZone": "Europe/Rome", "selected": true},
            {"id": "team@group.calendar.google.com", "summary": "Team", "summaryOverride": "My Team", "accessRole": "reader"},
            {"id": "old", "summary": "Old", "deleted": true},
            {"id": "hid", "summary": "Hidden", "hidden": true}
        ]});
        let c = parse_calendar_list(&v);
        assert_eq!(c.len(), 2);
        assert!(c[0].primary && c[0].selected);
        assert_eq!(c[0].color, "#9fe1e7");
        assert_eq!(c[1].name, "My Team");
        assert!(!c[1].selected);
    }

    #[test]
    fn path_encoding() {
        assert_eq!(encode_path("a@b.com"), "a%40b.com");
        assert_eq!(encode_path("x#holiday@group.v.calendar.google.com"), "x%23holiday%40group.v.calendar.google.com");
    }

    #[test]
    fn rfc3339_has_whole_seconds_and_a_z() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_781_170_200), "2026-06-11T09:30:00Z");
    }

    #[test]
    fn times_parse_with_offsets_fractions_and_z() {
        let w = |s: &str| parse_when(&json!({ "dateTime": s })).map(|r| r.0);
        let base = w("2026-12-11T08:30:00Z").unwrap();
        assert_eq!(w("2026-12-11T09:30:00+01:00"), Some(base));
        assert_eq!(w("2026-12-11T03:30:00-05:00"), Some(base));
        assert_eq!(w("2026-12-11T08:30:00.250Z"), Some(base), "fractions are dropped");
        assert_eq!(w("2026-12-11 08:30"), None);
        assert_eq!(w(""), None);
    }

    #[test]
    fn all_day_dates_must_be_real_dates() {
        let d = |s: &str| parse_when(&json!({ "date": s }));
        assert!(d("2026-12-11").is_some_and(|r| r.1), "flagged all-day");
        assert!(d("2026-02-30").is_none());
        assert!(d("2026-13-01").is_none());
        assert!(d("11/12/2026").is_none());
    }

    #[test]
    fn a_local_day_starts_before_the_next_one() {
        let a = local_day_start(jiff::civil::date(2026, 12, 11)).unwrap();
        let b = local_day_start(jiff::civil::date(2026, 12, 12)).unwrap();
        assert!((23 * 3600..=25 * 3600).contains(&(b - a)));
    }
}
