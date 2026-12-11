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
