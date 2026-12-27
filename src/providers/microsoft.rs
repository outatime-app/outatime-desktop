//! Outlook calendars through Microsoft Graph (read-only), for personal and work/school accounts.

use async_trait::async_trait;
use jiff::civil::Date;
use jiff::Timestamp;
use serde_json::Value;

use crate::model::{Account, Attendee, EventRec, ProviderKind, RemoteCalendar};
use crate::platform::links::{self, EntryPoint};
use crate::providers::oauth::{self, OAuthConfig};
use crate::providers::provider::{self, ApiError, CalendarSource, ConnectInput, Connected, Credential, EventsRequest, EventsResult, Provider};
use crate::timeutil::{local_day_start, rfc3339};
use crate::{providers::http, providers::secrets};

const API: &str = "https://graph.microsoft.com/v1.0";

/// The app registration. A public client has no secret, and its id is not one.
const CLIENT_ID: &str = "d5462334-25f4-4e9d-a693-459f56be1df0";

/// The event fields `parse_event` reads; the whole window is downloaded at every poll.
const FIELDS: &str = "id,iCalUId,subject,start,end,isAllDay,isCancelled,isOrganizer,organizer,attendees,responseStatus,showAs,sensitivity,location,body,onlineMeeting,onlineMeetingUrl,webLink,originalStartTimeZone,seriesMasterId,lastModifiedDateTime";

/// Plain text bodies: the default is a whole HTML page per event.
const PREFER_TEXT: (&str, &str) = ("Prefer", "outlook.body-content-type=\"text\"");

pub struct MicrosoftProvider {
    http: reqwest::Client,
}

fn oauth_config() -> OAuthConfig {
    OAuthConfig {
        name: "Microsoft",
        auth_url: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        token_url: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        scopes: "offline_access User.Read Calendars.Read",
        client_id: CLIENT_ID,
        client_secret: None,
        extra_auth_params: &[("prompt", "select_account")],
    }
}

/// Scopes come back bare or as `https://graph.microsoft.com/...`. An answer without a scope list
/// is accepted.
fn calendar_access_granted(scope: &str) -> bool {
    scope.is_empty() || scope.split_whitespace().any(|s| s.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case("Calendars.Read")))
}

impl MicrosoftProvider {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }

    /// Email address of the signed-in account.
    async fn account_email(&self, token: &str) -> Result<String, ApiError> {
        let v = http::get_json(&self.http, Some(token), &format!("{API}/me"), &[]).await?;
        v["mail"]
            .as_str()
            .or_else(|| v["userPrincipalName"].as_str())
            .map(str::to_lowercase)
            .ok_or_else(|| ApiError::Other("account has no email".into()))
    }

    /// All pages of a Graph collection. The next-page links carry the query themselves.
    async fn get_pages(&self, cred: &Credential, url: String, query: &[(&str, String)]) -> Result<Vec<Value>, ApiError> {
        let mut pages = vec![http::get_json_with(&self.http, cred.token(), &url, query, &[PREFER_TEXT]).await?];
        while let Some(next) = pages.last().and_then(|p| p["@odata.nextLink"].as_str()).map(str::to_owned) {
            // The token only goes to Graph, whatever the answer says.
            if !next.starts_with("https://graph.microsoft.com/") {
                return Err(ApiError::Other("unexpected next page address".into()));
            }
            pages.push(http::get_json_with(&self.http, cred.token(), &next, &[], &[PREFER_TEXT]).await?);
        }
        Ok(pages)
    }
}

#[async_trait]
impl Provider for MicrosoftProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Microsoft
    }

    async fn connect(&self, input: ConnectInput, expect: Option<&str>) -> Result<Connected, String> {
        if !matches!(input, ConnectInput::Interactive) {
            return Err(crate::t!("This account type is added with a sign-in."));
        }
        let tokens = oauth::login(&self.http, &oauth_config(), expect).await?;
        if !calendar_access_granted(&tokens.scope) {
            return Err(crate::t!("Outatime needs permission to read your calendars. Sign in again and accept it."));
        }
        let identity = self.account_email(&tokens.access_token).await.map_err(|e| e.to_string())?;
        if let Some(expected) = expect {
            if expected != identity {
                return Err(provider::identity_mismatch(&identity, expected));
            }
        }
        let Some(refresh) = tokens.refresh_token.as_deref() else {
            return Err(crate::t!("Microsoft did not return a refresh token. Try again."));
        };
        secrets::save(ProviderKind::Microsoft, &identity, refresh).map_err(|e| crate::t!("Cannot store the sign-in securely: {}", e))?;
        Ok(Connected { identity, label: None, credential: Credential::bearer(tokens.access_token, tokens.expires_in) })
    }

    async fn authorize(&self, acc: &Account) -> Result<Credential, ApiError> {
        let refresh = secrets::load(ProviderKind::Microsoft, &acc.email).ok_or(ApiError::ReauthRequired)?;
        let t = oauth::refresh(&self.http, &oauth_config(), &refresh).await?;
        // Microsoft replaces the refresh token as it is used; the newest one lasts longest.
        if let Some(new) = t.refresh_token.as_deref() {
            if let Err(e) = secrets::save(ProviderKind::Microsoft, &acc.email, new) {
                tracing::warn!("cannot store the renewed sign-in: {e}");
            }
        }
        Ok(Credential::bearer(t.access_token, t.expires_in))
    }

    fn forget(&self, acc: &Account) {
        secrets::delete(ProviderKind::Microsoft, &acc.email);
    }
}

#[async_trait]
impl CalendarSource for MicrosoftProvider {
    async fn list_calendars(&self, _acc: &Account, cred: &Credential) -> Result<Vec<RemoteCalendar>, ApiError> {
        let pages = self.get_pages(cred, format!("{API}/me/calendars"), &[("$top", "100".to_string())]).await?;
        Ok(pages.iter().flat_map(parse_calendar_list).collect())
    }

    /// Always the whole window: Graph's delta queries return partial occurrences.
    async fn fetch_events(&self, acc: &Account, cred: &Credential, calendar_id: &str, req: &EventsRequest) -> Result<EventsResult, ApiError> {
        let EventsRequest::Window { from, to } = req else {
            return Err(ApiError::Gone);
        };
        let mut url = url::Url::parse(API).expect("constant address");
        url.path_segments_mut().expect("https address").extend(["me", "calendars", calendar_id, "calendarView"]);
        let query = [("startDateTime", rfc3339(*from)), ("endDateTime", rfc3339(*to)), ("$top", "250".to_string()), ("$select", FIELDS.to_string())];
        let mut result = EventsResult::default();
        for page in self.get_pages(cred, url.into(), &query).await? {
            let (mut up, mut del) = parse_events_page(&page, &acc.email);
            result.upserts.append(&mut up);
            result.deleted.append(&mut del);
        }
        Ok(result)
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

pub fn parse_calendar_list(v: &Value) -> Vec<RemoteCalendar> {
    v["value"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["id"].is_string())
        .map(|c| {
            let primary = c["isDefaultCalendar"].as_bool().unwrap_or(false);
            RemoteCalendar {
                remote_id: text(&c["id"]),
                name: text(&c["name"]),
                // Empty when the calendar has the automatic color.
                color: c["hexColor"].as_str().filter(|h| !h.is_empty()).unwrap_or("#0f6cbd").to_string(),
                primary,
                selected: primary,
                access_role: if c["canEdit"].as_bool().unwrap_or(false) { "owner" } else { "reader" }.into(),
                time_zone: String::new(),
            }
        })
        .collect()
}

/// Returns (events to store, ids of cancelled events).
pub fn parse_events_page(v: &Value, me: &str) -> (Vec<EventRec>, Vec<String>) {
    let mut up = Vec::new();
    let mut del = Vec::new();
    for item in v["value"].as_array().into_iter().flatten() {
        let id = item["id"].as_str().unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        if item["isCancelled"].as_bool().unwrap_or(false) {
            del.push(id.to_string());
        } else if let Some(e) = parse_event(item, me) {
            up.push(e);
        }
    }
    (up, del)
}

/// Unix seconds of a Graph `dateTimeTimeZone`. No time zone is asked for, so it is UTC and has no
/// offset. An all-day event is the local day of its date.
fn parse_when(w: &Value, all_day: bool) -> Option<i64> {
    let dt = w["dateTime"].as_str()?;
    if all_day {
        let date: Date = dt.get(..10)?.parse().ok()?;
        local_day_start(date)
    } else {
        Some(format!("{dt}Z").parse::<Timestamp>().ok()?.as_second())
    }
}

/// Graph's response names in the words the rest of the app uses (Google's).
fn response(r: &Value) -> String {
    match r.as_str().unwrap_or_default() {
        "organizer" | "accepted" => "accepted",
        "tentativelyAccepted" => "tentative",
        "declined" => "declined",
        "notResponded" => "needsAction",
        _ => "",
    }
    .into()
}

pub fn parse_event(e: &Value, me: &str) -> Option<EventRec> {
    let all_day = e["isAllDay"].as_bool().unwrap_or(false);
    let start = parse_when(&e["start"], all_day)?;
    let end = parse_when(&e["end"], all_day).unwrap_or(start);
    let organizer = text(&e["organizer"]["emailAddress"]["address"]);
    let organizer_self = e["isOrganizer"].as_bool().unwrap_or(false);

    let attendees: Vec<Attendee> = e["attendees"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            let email = text(&a["emailAddress"]["address"]);
            Attendee {
                name: text(&a["emailAddress"]["name"]),
                response: response(&a["status"]["response"]),
                organizer: email.eq_ignore_ascii_case(&organizer),
                is_self: email.eq_ignore_ascii_case(me),
                optional: a["type"].as_str() == Some("optional"),
                resource: a["type"].as_str() == Some("resource"),
                email,
            }
        })
        .collect();

    let join = e["onlineMeeting"]["joinUrl"].as_str().or_else(|| e["onlineMeetingUrl"].as_str());
    let entry_points: Vec<EntryPoint> = join.map(|uri| EntryPoint { uri: uri.to_string(), code: None }).into_iter().collect();
    let location = text(&e["location"]["displayName"]);
    let description = text(&e["body"]["content"]);
    let links = links::extract(&entry_points, "", &location, &description);

    Some(EventRec {
        remote_id: text(&e["id"]),
        ical_uid: text(&e["iCalUId"]),
        html_link: text(&e["webLink"]),
        title: e["subject"].as_str().filter(|s| !s.is_empty()).unwrap_or("(No title)").to_string(),
        start,
        end,
        all_day,
        start_tz: text(&e["originalStartTimeZone"]),
        location,
        description,
        status: "confirmed".into(),
        recurring_id: text(&e["seriesMasterId"]),
        organizer_email: organizer.clone(),
        organizer_self,
        creator_email: organizer,
        creator_self: organizer_self,
        // The event's own answer is the user's, also when invited through an alias or a group.
        my_response: response(&e["responseStatus"]["response"]),
        transparency: if e["showAs"].as_str() == Some("free") { "transparent" } else { "opaque" }.into(),
        visibility: if e["sensitivity"].as_str() == Some("private") { "private".into() } else { String::new() },
        event_type: "default".into(),
        updated: text(&e["lastModifiedDateTime"]),
        attachments_json: "null".into(),
        attendees,
        links,
        raw: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn utc(s: &str) -> Value {
        json!({ "dateTime": s, "timeZone": "UTC" })
    }

    #[test]
    fn a_teams_meeting() {
        let e = json!({
            "id": "e1", "iCalUId": "uid1", "subject": "Standup", "isAllDay": false, "isOrganizer": false,
            "start": utc("2026-12-11T08:30:00.0000000"), "end": utc("2026-12-11T08:45:00.0000000"),
            "onlineMeeting": {"joinUrl": "https://teams.microsoft.com/l/meetup-join/abc"},
            "responseStatus": {"response": "tentativelyAccepted"}, "showAs": "busy",
            "organizer": {"emailAddress": {"address": "boss@x.com"}},
            "attendees": [{"type": "optional", "status": {"response": "none"}, "emailAddress": {"address": "Me@x.com", "name": "Me"}}]
        });
        let r = parse_event(&e, "me@x.com").unwrap();
        assert_eq!(r.start, "2026-12-11T08:30:00Z".parse::<Timestamp>().unwrap().as_second());
        assert_eq!(r.end - r.start, 900);
        assert_eq!(r.my_response, "tentative");
        assert_eq!(r.links[0].kind, "Teams");
        assert!(r.attendees[0].is_self && r.attendees[0].optional);
        assert_eq!(r.transparency, "opaque");
    }

    #[test]
    fn all_day_free_and_cancelled() {
        let page = json!({"value": [
            {"id": "d", "isAllDay": true, "showAs": "free", "subject": "",
             "start": utc("2026-12-25T00:00:00.0000000"), "end": utc("2026-12-26T00:00:00.0000000")},
            {"id": "gone", "isCancelled": true},
            {"id": "broken", "start": utc("garbage")}
        ]});
        let (up, del) = parse_events_page(&page, "me@x.com");
        assert_eq!(del, ["gone"]);
        assert_eq!(up.len(), 1);
        assert!(up[0].all_day);
        assert_eq!(up[0].end - up[0].start, 86400);
        assert_eq!(up[0].title, "(No title)");
        assert_eq!(up[0].transparency, "transparent");
    }

    #[test]
    fn calendar_list() {
        let c = parse_calendar_list(&json!({"value": [
            {"id": "a", "name": "Calendar", "isDefaultCalendar": true, "hexColor": "", "canEdit": true},
            {"id": "b", "name": "Team", "hexColor": "#ff0000"}
        ]}));
        assert!(c[0].primary && c[0].selected);
        assert_eq!(c[0].color, "#0f6cbd");
        assert_eq!((c[1].color.as_str(), c[1].selected, c[1].access_role.as_str()), ("#ff0000", false, "reader"));
    }

    #[test]
    fn the_calendar_permission_is_required() {
        assert!(calendar_access_granted(""));
        assert!(calendar_access_granted("User.Read Calendars.Read"));
        assert!(calendar_access_granted("https://graph.microsoft.com/calendars.read openid"));
        assert!(!calendar_access_granted("User.Read Calendars.ReadBasic"));
    }
}
