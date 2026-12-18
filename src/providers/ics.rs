//! ICS provider: a calendar published as a web address that returns an iCalendar (`.ics`) file.
//! No sign-in; the address itself is the secret (private feeds), so it lives in the Credential
//! Manager and never in the database or the logs. The file is parsed by `ical`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use sha2::{Digest, Sha256};

use crate::providers::ical::{self, Feed};
use crate::model::{Account, ProviderKind, RemoteCalendar};
use crate::providers::provider::{ApiError, CalendarSource, ConnectInput, Connected, Credential, EventsRequest, EventsResult, Provider};
use crate::providers::secrets;
use crate::store::LockExt;

/// The one calendar of a feed.
const CALENDAR_ID: &str = "feed";
const DEFAULT_COLOR: &str = "#5b6bb5";
/// Feeds larger than this are refused.
const MAX_BYTES: usize = 10 * 1024 * 1024;
/// How much of a feed is read to find its name.
const PEEK_BYTES: usize = 64 * 1024;
/// A feed fetched this recently is reused instead of asked for again (list and events in one sync).
const REUSE: Duration = Duration::from_secs(30);

struct Cached {
    etag: Option<String>,
    feed: Arc<Feed>,
    at: Instant,
    /// The day (since 1970) whose window the events of this download were last handed out for.
    applied_day: Option<i64>,
}

pub struct IcsProvider {
    http: reqwest::Client,
    /// Last download of each feed, by account identity. Lets a `304 Not Modified` skip the
    /// download and the parse. In memory only.
    cache: Mutex<HashMap<String, Cached>>,
}

impl IcsProvider {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http, cache: Mutex::new(HashMap::new()) }
    }

    /// The feed of an account, downloaded now unless fetched a moment ago. The server may answer
    /// "not modified", in which case the parsed copy from the last download is used.
    async fn load(&self, acc: &Account) -> Result<Arc<Feed>, ApiError> {
        if let Some(c) = self.cache.lock_recover().get(&acc.email).filter(|c| c.at.elapsed() < REUSE) {
            return Ok(c.feed.clone());
        }
        let url = secrets::load(ProviderKind::Ics, &acc.email).ok_or_else(|| ApiError::Other(crate::t!("The calendar address is missing. Remove this calendar and add it again.")))?;
        let etag = self.cache.lock_recover().get(&acc.email).and_then(|c| c.etag.clone());
        match fetch(&self.http, &url, etag.as_deref()).await? {
            Fetched::NotModified => {
                let mut cache = self.cache.lock_recover();
                match cache.get_mut(&acc.email) {
                    Some(c) => {
                        c.at = Instant::now();
                        Ok(c.feed.clone())
                    }
                    // Cannot happen without an ETag from us; ask again without one.
                    None => Err(ApiError::Other("unexpected 304".into())),
                }
            }
            Fetched::Body { text, etag } => {
                let feed = Arc::new(parse_off_thread(text).await);
                self.cache.lock_recover().insert(acc.email.clone(), Cached { etag, feed: feed.clone(), at: Instant::now(), applied_day: None });
                Ok(feed)
            }
        }
    }
}

enum Fetched {
    NotModified,
    Body { text: String, etag: Option<String> },
}

/// `webcal://` is `https://` in disguise. Only web addresses are accepted.
pub fn normalize_url(input: &str) -> Result<String, String> {
    let bad = || crate::t!("Enter a valid calendar address (https:// or webcal://).");
    let trimmed = input.trim();
    let lower = trimmed.to_ascii_lowercase();
    let with_scheme = if lower.starts_with("webcal://") {
        format!("https://{}", &trimmed["webcal://".len()..])
    } else if lower.starts_with("webcals://") {
        format!("https://{}", &trimmed["webcals://".len()..])
    } else {
        trimmed.to_string()
    };
    let url = url::Url::parse(&with_scheme).map_err(|_| bad())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err(bad());
    }
    Ok(url.into())
}

/// Stable id of a feed, safe to store and show: a hash of the address, not the address.
fn identity_of(url: &str) -> String {
    let digest = Sha256::digest(url.as_bytes());
    let hex: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
    format!("ics-{hex}")
}

async fn fetch(http: &reqwest::Client, url: &str, etag: Option<&str>) -> Result<Fetched, ApiError> {
    fetch_up_to(http, url, etag, MAX_BYTES, false).await
}

/// Download at most `max` bytes: more is an error, or with `head` just the first `max` bytes.
async fn fetch_up_to(http: &reqwest::Client, url: &str, etag: Option<&str>, max: usize, head: bool) -> Result<Fetched, ApiError> {
    let mut req = http.get(url).header(reqwest::header::ACCEPT, "text/calendar, text/plain;q=0.5, */*;q=0.1");
    if let Some(e) = etag {
        req = req.header(reqwest::header::IF_NONE_MATCH, e);
    }
    let mut resp = req.send().await.map_err(|e| ApiError::Network(e.without_url().to_string()))?;
    let status = resp.status().as_u16();
    match status {
        304 => return Ok(Fetched::NotModified),
        200 => {}
        code => return Err(ApiError::Http(code, String::new())),
    }
    if !head && resp.content_length().is_some_and(|n| n > max as u64) {
        return Err(ApiError::Other(crate::t!("The calendar is too large.")));
    }
    let etag = resp.headers().get(reqwest::header::ETAG).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| ApiError::Network(e.without_url().to_string()))? {
        if body.len() + chunk.len() > max {
            if head {
                body.extend_from_slice(&chunk[..max - body.len()]);
                break;
            }
            return Err(ApiError::Other(crate::t!("The calendar is too large.")));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Fetched::Body { text: String::from_utf8_lossy(&body).into_owned(), etag })
}

/// Parses a feed on a thread meant for blocking work (up to 10 MB of text), so the async workers
/// keep serving the other downloads meanwhile.
async fn parse_off_thread(text: String) -> Feed {
    tokio::task::spawn_blocking(move || ical::parse(&text)).await.unwrap_or_default()
}

fn looks_like_calendar(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim_start().get(..15).is_some_and(|s| s.eq_ignore_ascii_case("BEGIN:VCALENDAR"))
}

/// The name a feed gives itself (`X-WR-CALNAME`), to suggest it while the user types the address.
/// None when the address or the file is not usable, or the feed has no name.
pub async fn peek_name(http: &reqwest::Client, input: &str) -> Option<String> {
    let url = normalize_url(input).ok()?;
    // The name is in the first lines: no need to download (and parse) a big feed at every pause.
    match fetch_up_to(http, &url, None, PEEK_BYTES, true).await.ok()? {
        Fetched::Body { text, .. } if looks_like_calendar(&text) => parse_off_thread(text).await.name,
        _ => None,
    }
}

/// Shortest name a user may give a calendar.
const MIN_NAME_CHARS: usize = 3;

/// A message when `name` (already trimmed, not empty) is too short to be accepted.
pub fn name_error(name: &str) -> Option<String> {
    (name.chars().count() < MIN_NAME_CHARS).then(|| crate::t!("The name needs at least 3 characters."))
}

fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

#[async_trait]
impl Provider for IcsProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Ics
    }

    async fn connect(&self, input: ConnectInput, _expect: Option<&str>) -> Result<Connected, String> {
        let ConnectInput::Url { url, name } = input else {
            return Err(crate::t!("This account type is added with an address."));
        };
        let url = normalize_url(&url)?;
        let fetched = fetch(&self.http, &url, None).await.map_err(|e| match e {
            ApiError::Http(code, _) => crate::t!("The server answered with HTTP {}.", code),
            e => crate::t!("Cannot download the calendar: {}", e),
        })?;
        let Fetched::Body { text, etag } = fetched else {
            return Err(crate::t!("Cannot download the calendar: {}", "unexpected 304"));
        };
        if !looks_like_calendar(&text) {
            return Err(crate::t!("The address does not point to a calendar file (.ics)."));
        }
        let feed = Arc::new(parse_off_thread(text).await);
        let identity = identity_of(&url);
        secrets::save(ProviderKind::Ics, &identity, &url).map_err(|e| crate::t!("Cannot store the sign-in securely: {}", e))?;
        let label = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).or_else(|| feed.name.clone()).or_else(|| Some(host_of(&url)).filter(|h| !h.is_empty()));
        self.cache.lock_recover().insert(identity.clone(), Cached { etag, feed, at: Instant::now(), applied_day: None });
        Ok(Connected { identity, label, credential: Credential::None })
    }

    async fn authorize(&self, _acc: &Account) -> Result<Credential, ApiError> {
        Ok(Credential::None)
    }

    fn forget(&self, acc: &Account) {
        secrets::delete(ProviderKind::Ics, &acc.email);
        self.cache.lock_recover().remove(&acc.email);
    }
}

#[async_trait]
impl CalendarSource for IcsProvider {
    async fn list_calendars(&self, acc: &Account, _cred: &Credential) -> Result<Vec<RemoteCalendar>, ApiError> {
        let feed = self.load(acc).await?;
        Ok(vec![RemoteCalendar {
            remote_id: CALENDAR_ID.into(),
            name: acc.label.clone().filter(|l| !l.is_empty()).or_else(|| feed.name.clone()).unwrap_or_else(|| acc.email.clone()),
            color: feed.color.clone().unwrap_or_else(|| DEFAULT_COLOR.into()),
            primary: true,
            selected: true,
            access_role: "reader".into(),
            time_zone: "UTC".into(),
        }])
    }

    async fn fetch_events(&self, acc: &Account, _cred: &Credential, _calendar_id: &str, req: &EventsRequest) -> Result<EventsResult, ApiError> {
        let EventsRequest::Window { from, to } = req else {
            // A feed has no sync token; if we are asked to continue from one, start over.
            return Err(ApiError::Gone);
        };
        let feed = self.load(acc).await?;
        // The window slides by the day: the same download needs handing out once a day, not at
        // every poll.
        let day = *to / 86_400;
        let seen = self.cache.lock_recover().get(&acc.email).is_some_and(|c| c.applied_day == Some(day));
        if seen {
            return Ok(EventsResult { unchanged: true, ..Default::default() });
        }
        let (from, to) = (*from, *to);
        let expand = feed.clone();
        // Expanding a big feed's recurrences is real work: not on an async worker.
        let upserts = tokio::task::spawn_blocking(move || expand.events(from, to)).await.map_err(|e| ApiError::Other(e.to_string()))?;
        Ok(EventsResult { upserts, ..Default::default() })
    }

    fn stored(&self, acc: &Account, req: &EventsRequest) {
        if let EventsRequest::Window { to, .. } = req {
            if let Some(c) = self.cache.lock_recover().get_mut(&acc.email) {
                c.applied_day = Some(*to / 86_400);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webcal_becomes_https() {
        assert_eq!(normalize_url("webcal://cal.example.com/a.ics").unwrap(), "https://cal.example.com/a.ics");
        assert_eq!(normalize_url("  WEBCALS://cal.example.com/a.ics ").unwrap(), "https://cal.example.com/a.ics");
        assert_eq!(normalize_url("http://cal.example.com/a.ics?x=1").unwrap(), "http://cal.example.com/a.ics?x=1");
    }

    #[test]
    fn only_web_addresses_are_accepted() {
        for bad in ["", "not a url", "file:///c:/a.ics", "ftp://x.com/a.ics", "javascript:alert(1)", "https://", "mailto:a@b.c"] {
            assert!(normalize_url(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn identity_is_stable_and_does_not_contain_the_address() {
        let a = identity_of("https://cal.example.com/private/secret-token.ics");
        assert_eq!(a, identity_of("https://cal.example.com/private/secret-token.ics"));
        assert_ne!(a, identity_of("https://cal.example.com/private/other.ics"));
        assert!(a.starts_with("ics-") && a.len() == 16);
        assert!(!a.contains("secret"));
    }

    #[test]
    fn peek_name_reads_the_feed_name() {
        block(async {
            let body = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Festività Italia\r\nEND:VCALENDAR\r\n";
            let (url, _) = serve(vec![http_response("200 OK", "", body)]).await;
            let http = reqwest::Client::new();
            assert_eq!(peek_name(&http, &url).await.as_deref(), Some("Festività Italia"));
            assert_eq!(peek_name(&http, "not a url").await, None);
            let (url, _) = serve(vec![http_response("200 OK", "", "<html>login</html>")]).await;
            assert_eq!(peek_name(&http, &url).await, None);
        });
    }

    #[test]
    fn peek_name_reads_only_the_start_of_a_big_feed() {
        block(async {
            let mut body = String::from("BEGIN:VCALENDAR\r\nX-WR-CALNAME:Big one\r\n");
            while body.len() < 3 * PEEK_BYTES {
                body.push_str("BEGIN:VEVENT\r\nUID:x\r\nSUMMARY:filler filler filler\r\nEND:VEVENT\r\n");
            }
            let (url, _) = serve(vec![http_response("200 OK", "", &body)]).await;
            assert_eq!(peek_name(&reqwest::Client::new(), &url).await.as_deref(), Some("Big one"));
        });
    }

    fn acc() -> Account {
        Account { id: 1, provider: "ics".into(), email: "ics-test".into(), status: "ok".into(), last_sync: None, last_error: None, label: None }
    }

    #[test]
    fn a_day_is_counted_only_once_the_events_are_stored() {
        block(async {
            let p = IcsProvider::new(reqwest::Client::new());
            p.cache.lock_recover().insert("ics-test".into(), Cached { etag: None, feed: Arc::new(Feed::default()), at: Instant::now(), applied_day: None });
            let day = |d: i64| EventsRequest::Window { from: d * 86_400 - 86_400, to: d * 86_400 };
            let (a, c) = (acc(), Credential::None);
            assert!(!p.fetch_events(&a, &c, CALENDAR_ID, &day(20_000)).await.unwrap().unchanged);
            assert!(!p.fetch_events(&a, &c, CALENDAR_ID, &day(20_000)).await.unwrap().unchanged, "not stored yet: offered again");
            p.stored(&a, &day(20_000));
            assert!(p.fetch_events(&a, &c, CALENDAR_ID, &day(20_000)).await.unwrap().unchanged);
            assert!(!p.fetch_events(&a, &c, CALENDAR_ID, &day(20_001)).await.unwrap().unchanged, "a new day hands the events out again");
        });
    }

    #[test]
    fn calendar_detection() {
        assert!(looks_like_calendar("BEGIN:VCALENDAR\r\nVERSION:2.0"));
        assert!(looks_like_calendar("\u{feff}\r\n  begin:vcalendar"));
        assert!(!looks_like_calendar("<html><body>Sign in</body></html>"));
        assert!(!looks_like_calendar(""));
    }

    /// Serves `responses` one per connection, recording each request's text.
    async fn serve(responses: Vec<Vec<u8>>) -> (String, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/cal.ics", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            for resp in responses {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap();
                log.lock_recover().push(String::from_utf8_lossy(&buf[..n]).into_owned());
                sock.write_all(&resp).await.unwrap();
                let _ = sock.shutdown().await;
            }
        });
        (url, seen)
    }

    fn http_response(status: &str, headers: &str, body: &str) -> Vec<u8> {
        format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}", body.len()).into_bytes()
    }

    fn block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
    }

    #[test]
    fn download_sends_the_etag_back_and_understands_304() {
        block(async {
            let body = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Demo\r\nEND:VCALENDAR\r\n";
            let (url, seen) = serve(vec![http_response("200 OK", "ETag: \"v1\"\r\n", body), http_response("304 Not Modified", "", "")]).await;
            let http = reqwest::Client::new();
            let Fetched::Body { text, etag } = fetch(&http, &url, None).await.unwrap() else { panic!("expected a body") };
            assert!(text.contains("Demo"));
            assert_eq!(etag.as_deref(), Some("\"v1\""));
            assert!(matches!(fetch(&http, &url, etag.as_deref()).await.unwrap(), Fetched::NotModified));
            let requests = seen.lock_recover();
            assert!(!requests[0].to_ascii_lowercase().contains("if-none-match"));
            assert!(requests[1].to_ascii_lowercase().contains("if-none-match: \"v1\""));
        });
    }

    #[test]
    fn http_errors_and_oversized_feeds_are_refused() {
        block(async {
            let (url, _) = serve(vec![http_response("404 Not Found", "", "nope")]).await;
            let http = reqwest::Client::new();
            assert!(matches!(fetch(&http, &url, None).await, Err(ApiError::Http(404, _))));
            let big = "x".repeat(MAX_BYTES + 1);
            let (url, _) = serve(vec![http_response("200 OK", "", &big)]).await;
            assert!(matches!(fetch(&http, &url, None).await, Err(ApiError::Other(_))));
        });
    }

    #[test]
    fn names_need_three_characters() {
        assert!(name_error("ab").is_some());
        assert!(name_error("abc").is_none());
        assert!(name_error("àèì").is_none(), "characters, not bytes");
    }

    #[test]
    fn host_of_address() {
        assert_eq!(host_of("https://cal.example.com/x.ics"), "cal.example.com");
        assert_eq!(host_of("nonsense"), "");
    }
}
