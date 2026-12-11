//! Calendar provider abstraction. Google is the only implementation for now.

use std::fmt;

use crate::model::{EventRec, RemoteCalendar};

#[derive(Debug)]
pub enum ApiError {
    /// Sync token no longer valid (HTTP 410): do a full sync.
    Gone,
    /// Access token rejected (HTTP 401).
    Unauthorized,
    /// Refresh token revoked or expired: the user must sign in again.
    ReauthRequired,
    Network(String),
    Http(u16, String),
    Other(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Gone => write!(f, "{}", crate::t!("sync token expired")),
            ApiError::Unauthorized => write!(f, "{}", crate::t!("access token rejected")),
            ApiError::ReauthRequired => write!(f, "{}", crate::t!("sign-in expired")),
            ApiError::Network(m) => write!(f, "{}", crate::t!("network error: {}", m)),
            ApiError::Http(c, m) => write!(f, "{}", crate::t!("HTTP {}: {}", c, m)),
            ApiError::Other(m) => write!(f, "{m}"),
        }
    }
}

/// Saved in `accounts.last_error` when the user has to sign in again.
pub const REAUTH_CODE: &str = "reauth";

impl ApiError {
    /// Language-independent form saved in the database; `describe_code` turns it back into text.
    pub fn code(&self) -> String {
        match self {
            ApiError::Gone => "gone".into(),
            ApiError::Unauthorized => "unauthorized".into(),
            ApiError::ReauthRequired => REAUTH_CODE.into(),
            ApiError::Network(m) => format!("network:{m}"),
            ApiError::Http(c, m) => format!("http:{c}:{m}"),
            ApiError::Other(m) => format!("other:{m}"),
        }
    }
}

/// Text, in the current language, for a code made by `ApiError::code`. Text saved by older
/// versions (no known code) is returned as it is.
pub fn describe_code(code: &str) -> String {
    let err = match code {
        "gone" => ApiError::Gone,
        "unauthorized" => ApiError::Unauthorized,
        REAUTH_CODE => ApiError::ReauthRequired,
        _ => {
            if let Some(m) = code.strip_prefix("network:") {
                ApiError::Network(m.to_string())
            } else if let Some(rest) = code.strip_prefix("http:") {
                match rest.split_once(':').and_then(|(c, m)| Some((c.parse().ok()?, m))) {
                    Some((c, m)) => ApiError::Http(c, m.to_string()),
                    None => return code.to_string(),
                }
            } else if let Some(m) = code.strip_prefix("other:") {
                ApiError::Other(m.to_string())
            } else {
                return code.to_string();
            }
        }
    };
    err.to_string()
}

impl std::error::Error for ApiError {}

pub enum EventsRequest {
    /// Full download of a time window (unix seconds).
    Window { from: i64, to: i64 },
    /// Changes since a previous sync.
    Incremental { sync_token: String },
}

#[derive(Debug, Default)]
pub struct EventsResult {
    pub upserts: Vec<EventRec>,
    pub deleted: Vec<String>,
    pub next_sync_token: Option<String>,
}

#[allow(async_fn_in_trait)]
pub trait CalendarProvider {
    async fn list_calendars(&self, access_token: &str) -> Result<Vec<RemoteCalendar>, ApiError>;
    async fn fetch_events(&self, access_token: &str, calendar_id: &str, req: &EventsRequest) -> Result<EventsResult, ApiError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_have_a_stable_language_free_form() {
        assert_eq!(ApiError::Gone.code(), "gone");
        assert_eq!(ApiError::Unauthorized.code(), "unauthorized");
        assert_eq!(ApiError::ReauthRequired.code(), REAUTH_CODE);
        assert_eq!(ApiError::Network("boom".into()).code(), "network:boom");
        assert_eq!(ApiError::Http(503, "down".into()).code(), "http:503:down");
        assert_eq!(ApiError::Other("x".into()).code(), "other:x");
    }

    #[test]
    fn codes_turn_back_into_the_same_text() {
        for e in [
            ApiError::Gone,
            ApiError::Unauthorized,
            ApiError::ReauthRequired,
            ApiError::Network("boom".into()),
            ApiError::Http(404, "not: found".into()),
            ApiError::Other("odd".into()),
        ] {
            assert_eq!(describe_code(&e.code()), e.to_string());
        }
    }

    #[test]
    fn unknown_or_broken_codes_are_shown_as_they_are() {
        assert_eq!(describe_code("Something old"), "Something old");
        assert_eq!(describe_code("http:abc:oops"), "http:abc:oops");
        assert_eq!(describe_code("http:nocolon"), "http:nocolon");
    }

    #[test]
    fn the_http_status_and_message_reach_the_text() {
        let text = describe_code("http:404:not found");
        assert!(text.contains("404") && text.contains("not found"));
    }
}
