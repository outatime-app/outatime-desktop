//! Background service: sign-in, token handling and periodic calendar sync.
//! Runs on its own thread with a tokio runtime; the UI talks to it through `Service`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::task::AbortHandle;

use crate::t;
use crate::auth::{self, Tokens};
use crate::google::GoogleProvider;
use crate::model::{Account, Calendar, STATUS_OK, STATUS_REAUTH};
use crate::provider::{ApiError, CalendarProvider, EventsRequest};
use crate::store::Store;

const POLL: Duration = Duration::from_secs(300);
const BACKOFF_MIN: Duration = Duration::from_secs(30);
const BACKOFF_MAX: Duration = Duration::from_secs(600);
/// Events window kept locally: from one day ago to 60 days ahead.
const PAST_SECS: i64 = 86_400;
const FUTURE_SECS: i64 = 60 * 86_400;
/// Incremental sync only reports changes, so instances of recurring events that come into the
/// window as time passes would never appear. A full download this often brings them in.
const FULL_RESYNC_SECS: i64 = 7 * 86_400;

#[derive(Debug)]
pub enum Cmd {
    AddAccount,
    Reconnect(i64),
    CancelLogin,
    RemoveAccount(i64),
    /// Sync one account now, leaving the regular schedule alone.
    SyncAccount(i64),
    CalendarEnabled(i64, bool),
    CalendarColor(i64, Option<String>),
    CalendarLeads(i64, Option<Vec<u32>>),
}

/// What the service tells the UI.
#[derive(Debug, Clone)]
pub enum Note {
    /// Stored data changed: re-read accounts, calendars and events.
    Changed,
    LoginPending(bool),
    Message(String),
    /// A one-off sync of one account finished.
    SyncDone { id: i64, ok: bool },
}

enum Msg {
    Cmd(Cmd),
    LoginDone { reconnect: Option<i64>, result: Result<(Tokens, String), String> },
}

pub struct Service {
    tx: UnboundedSender<Msg>,
}

impl Service {
    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(Msg::Cmd(cmd));
    }
}

pub fn start(store: Arc<Mutex<Store>>, notify: Arc<dyn Fn(Note) + Send + Sync>) -> Service {
    let (tx, rx) = mpsc::unbounded_channel();
    let worker = Worker { store: store.clone(), notify, tx: tx.clone(), tokens: HashMap::new(), login: None, only: None };
    std::thread::Builder::new()
        .name("sync".into())
        .spawn(move || match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
            Ok(rt) => rt.block_on(worker.run(rx)),
            Err(e) => tracing::error!("cannot start sync runtime: {e}"),
        })
        .expect("spawn sync thread");
    Service { tx }
}

struct Worker {
    store: Arc<Mutex<Store>>,
    notify: Arc<dyn Fn(Note) + Send + Sync>,
    tx: UnboundedSender<Msg>,
    /// Cached access tokens by account id.
    tokens: HashMap<i64, (String, Instant)>,
    login: Option<AbortHandle>,
    /// Account of a pending one-off sync (`Cmd::SyncAccount`).
    only: Option<i64>,
}

fn now() -> i64 {
    Utc::now().timestamp()
}

impl Worker {
    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<Msg>) {
        let http = match reqwest::Client::builder().timeout(Duration::from_secs(30)).build() {
            Ok(c) => c,
            Err(e) => return tracing::error!("cannot build http client: {e}"),
        };
        let provider = GoogleProvider::new(http.clone());
        let mut next_sync = Instant::now();
        let mut backoff = BACKOFF_MIN;
        let mut last_tick = Instant::now();
        let mut tick = tokio::time::interval(Duration::from_secs(30));
        loop {
            let sync_now = tokio::select! {
                msg = rx.recv() => match msg {
                    None => return,
                    Some(Msg::Cmd(cmd)) => self.command(cmd, &http),
                    Some(Msg::LoginDone { reconnect, result }) => self.login_done(reconnect, result).await,
                },
                _ = tick.tick() => {
                    // A gap far longer than the tick means the machine slept: sync on wake.
                    if last_tick.elapsed() > Duration::from_secs(90) {
                        next_sync = Instant::now();
                    }
                    Instant::now() >= next_sync
                }
            };
            last_tick = Instant::now();
            if sync_now {
                let only = self.only.take();
                let result = self.sync_all(only, &provider, &http).await;
                if let Some(id) = only {
                    let ok = self.account(id).is_some_and(|a| a.status == STATUS_OK && a.last_error.is_none());
                    (self.notify)(Note::SyncDone { id, ok });
                }
                // A one-off sync of a single account does not move the regular schedule.
                if only.is_none() {
                    match result {
                        Ok(()) => {
                            backoff = BACKOFF_MIN;
                            next_sync = Instant::now() + POLL;
                        }
                        Err(()) => {
                            next_sync = Instant::now() + backoff;
                            backoff = (backoff * 2).min(BACKOFF_MAX);
                        }
                    }
                }
                (self.notify)(Note::Changed);
            }
        }
    }

    /// Handle a UI command. Returns true when a sync should run now.
    fn account(&self, id: i64) -> Option<Account> {
        self.store.lock().unwrap().account(id).ok().flatten()
    }

    fn command(&mut self, cmd: Cmd, http: &reqwest::Client) -> bool {
        match cmd {
            Cmd::AddAccount => self.start_login(None, http),
            Cmd::Reconnect(id) => self.start_login(Some(id), http),
            Cmd::CancelLogin => {
                if let Some(h) = self.login.take() {
                    h.abort();
                    (self.notify)(Note::LoginPending(false));
                }
                false
            }
            Cmd::RemoveAccount(id) => {
                let acc = self.account(id);
                if let Some(acc) = acc {
                    auth::delete_refresh_token(&acc.email);
                    let _ = self.store.lock().unwrap().delete_account(id);
                    self.tokens.remove(&id);
                    (self.notify)(Note::Changed);
                }
                false
            }
            Cmd::SyncAccount(id) => {
                self.only = Some(id);
                true
            }
            Cmd::CalendarEnabled(id, enabled) => {
                let _ = self.store.lock().unwrap().set_calendar_enabled(id, enabled);
                (self.notify)(Note::Changed);
                enabled
            }
            Cmd::CalendarLeads(id, leads) => {
                let _ = self.store.lock().unwrap().set_calendar_leads(id, leads.as_deref());
                (self.notify)(Note::Changed);
                false
            }
            Cmd::CalendarColor(id, color) => {
                let _ = self.store.lock().unwrap().set_calendar_color(id, color.as_deref());
                (self.notify)(Note::Changed);
                false
            }
        }
    }

    fn start_login(&mut self, reconnect: Option<i64>, http: &reqwest::Client) -> bool {
        if self.login.is_some() {
            return false;
        }
        if !auth::configured() {
            (self.notify)(Note::Message(t!("This build has no Google client configured (see secrets/google_client.json).")));
            return false;
        }
        let hint = reconnect.and_then(|id| self.account(id)).map(|a| a.email);
        let (http, tx) = (http.clone(), self.tx.clone());
        let task = tokio::spawn(async move {
            let provider = GoogleProvider::new(http.clone());
            let result = async {
                let tokens = auth::login(&http, hint.as_deref()).await?;
                let email = provider.account_email(&tokens.access_token).await.map_err(|e| e.to_string())?;
                Ok((tokens, email))
            }
            .await;
            let _ = tx.send(Msg::LoginDone { reconnect, result });
        });
        self.login = Some(task.abort_handle());
        (self.notify)(Note::LoginPending(true));
        false
    }

    async fn login_done(&mut self, reconnect: Option<i64>, result: Result<(Tokens, String), String>) -> bool {
        self.login = None;
        (self.notify)(Note::LoginPending(false));
        let (tokens, email) = match result {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("sign-in failed: {e}");
                (self.notify)(Note::Message(t!("Sign-in failed: {}", e)));
                return false;
            }
        };
        if let Some(id) = reconnect {
            let expected = self.account(id).map(|a| a.email);
            if expected.as_deref() != Some(email.as_str()) {
                (self.notify)(Note::Message(t!("You signed in as {}, but this account is {}.", email, expected.unwrap_or_default())));
                return false;
            }
        }
        let Some(refresh) = tokens.refresh_token.as_deref() else {
            (self.notify)(Note::Message(t!("Google did not return a refresh token. Remove the app's access in your Google account and try again.")));
            return false;
        };
        if let Err(e) = auth::save_refresh_token(&email, refresh) {
            (self.notify)(Note::Message(t!("Cannot store the sign-in securely: {}", e)));
            return false;
        }
        match self.store.lock().unwrap().upsert_account("google", &email) {
            Ok(id) => {
                self.tokens.insert(id, (tokens.access_token, Instant::now() + Duration::from_secs(tokens.expires_in)));
                tracing::info!("account connected");
                (self.notify)(Note::Changed);
                true
            }
            Err(e) => {
                tracing::error!("cannot save account: {e}");
                false
            }
        }
    }

    async fn access_token(&mut self, acc: &Account, http: &reqwest::Client) -> Result<String, ApiError> {
        if let Some((t, exp)) = self.tokens.get(&acc.id) {
            if *exp > Instant::now() + Duration::from_secs(60) {
                return Ok(t.clone());
            }
        }
        let refresh = auth::load_refresh_token(&acc.email).ok_or(ApiError::ReauthRequired)?;
        let t = auth::refresh(http, &refresh).await?;
        self.tokens.insert(acc.id, (t.access_token.clone(), Instant::now() + Duration::from_secs(t.expires_in)));
        Ok(t.access_token)
    }

    /// Sync every healthy account, or just `only`. Err(()) when something failed and a retry is due.
    async fn sync_all(&mut self, only: Option<i64>, provider: &GoogleProvider, http: &reqwest::Client) -> Result<(), ()> {
        let accounts = self.store.lock().unwrap().accounts().unwrap_or_default();
        let mut failed = false;
        for acc in accounts.iter().filter(|a| a.status == STATUS_OK && only.is_none_or(|id| id == a.id)) {
            if let Err(e) = self.sync_account(acc, provider, http).await {
                match e {
                    ApiError::ReauthRequired => {
                        tracing::warn!("account needs sign-in again");
                        let _ = self.store.lock().unwrap().set_account_status(acc.id, STATUS_REAUTH, Some(&ApiError::ReauthRequired.code()));
                        self.tokens.remove(&acc.id);
                    }
                    e => {
                        tracing::warn!("sync failed: {e}");
                        let _ = self.store.lock().unwrap().set_account_error(acc.id, &e.code());
                        failed = true;
                    }
                }
            }
        }
        let _ = self.store.lock().unwrap().prune(now() - PAST_SECS);
        if failed {
            Err(())
        } else {
            Ok(())
        }
    }

    async fn sync_account(&mut self, acc: &Account, provider: &GoogleProvider, http: &reqwest::Client) -> Result<(), ApiError> {
        let mut token = self.access_token(acc, http).await?;
        let remote = match provider.list_calendars(&token).await {
            Err(ApiError::Unauthorized) => {
                self.tokens.remove(&acc.id);
                token = self.access_token(acc, http).await?;
                provider.list_calendars(&token).await?
            }
            r => r?,
        };
        self.store.lock().unwrap().sync_calendars(acc.id, &remote).map_err(|e| ApiError::Other(e.to_string()))?;
        let calendars: Vec<Calendar> = self.store.lock().unwrap().enabled_calendars_of(acc.id).map_err(|e| ApiError::Other(e.to_string()))?;
        let mut first_err = None;
        let mut any_ok = calendars.is_empty();
        for cal in &calendars {
            let mut result = sync_calendar(provider, &token, &self.store, cal, now()).await;
            if matches!(result, Err(ApiError::Unauthorized)) {
                self.tokens.remove(&acc.id);
                token = self.access_token(acc, http).await?;
                result = sync_calendar(provider, &token, &self.store, cal, now()).await;
            }
            match result {
                Ok(()) => any_ok = true,
                Err(e) => {
                    tracing::warn!("calendar sync failed: {e}");
                    first_err.get_or_insert(e);
                }
            }
        }
        // One calendar that keeps failing must not make the whole account look stale.
        if any_ok {
            self.store.lock().unwrap().set_account_synced(acc.id, now()).map_err(|e| ApiError::Other(e.to_string()))?;
        }
        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

/// Download one calendar and store the result. Uses the sync token when there is one; an
/// expired token (410) falls back to a full download of the window.
pub async fn sync_calendar<P: CalendarProvider>(provider: &P, token: &str, store: &Mutex<Store>, cal: &Calendar, now: i64) -> Result<(), ApiError> {
    let window = EventsRequest::Window { from: now - PAST_SECS, to: now + FUTURE_SECS };
    let due = cal.full_at.is_none_or(|t| now - t > FULL_RESYNC_SECS);
    let (res, full) = match cal.sync_token.as_ref().filter(|_| !due) {
        Some(t) => match provider.fetch_events(token, &cal.remote_id, &EventsRequest::Incremental { sync_token: t.clone() }).await {
            Err(ApiError::Gone) => (provider.fetch_events(token, &cal.remote_id, &window).await?, true),
            r => (r?, false),
        },
        None => (provider.fetch_events(token, &cal.remote_id, &window).await?, true),
    };
    store
        .lock()
        .unwrap()
        .apply_events(cal.id, full, &res.upserts, &res.deleted, res.next_sync_token.as_deref())
        .map_err(|e| ApiError::Other(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{EventRec, RemoteCalendar};
    use crate::provider::EventsResult;

    /// Scripted provider: returns the queued results in order and records the requests.
    struct Fake {
        results: Mutex<Vec<Result<EventsResult, ApiError>>>,
        seen: Mutex<Vec<String>>,
    }

    impl CalendarProvider for Fake {
        async fn list_calendars(&self, _: &str) -> Result<Vec<RemoteCalendar>, ApiError> {
            Ok(vec![])
        }
        async fn fetch_events(&self, _: &str, _: &str, req: &EventsRequest) -> Result<EventsResult, ApiError> {
            self.seen.lock().unwrap().push(match req {
                EventsRequest::Window { .. } => "window".into(),
                EventsRequest::Incremental { sync_token } => format!("inc:{sync_token}"),
            });
            self.results.lock().unwrap().remove(0)
        }
    }

    fn ev(id: &str) -> EventRec {
        EventRec { remote_id: id.into(), title: id.into(), start: 1000, end: 2000, status: "confirmed".into(), ..Default::default() }
    }

    fn setup() -> (Mutex<Store>, Calendar) {
        let mut s = Store::open_memory().unwrap();
        let acc = s.upsert_account("google", "me@x.com").unwrap();
        s.sync_calendars(
            acc,
            &[RemoteCalendar { remote_id: "main".into(), name: "main".into(), color: "#000000".into(), primary: true, selected: true, access_role: "owner".into(), time_zone: "UTC".into() }],
        )
        .unwrap();
        let cal = s.calendars().unwrap().remove(0);
        (Mutex::new(s), cal)
    }

    fn block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
    }

    #[test]
    fn first_sync_is_full_then_incremental() {
        let (store, mut cal) = setup();
        let fake = Fake {
            results: Mutex::new(vec![
                Ok(EventsResult { upserts: vec![ev("a"), ev("b")], deleted: vec![], next_sync_token: Some("t1".into()) }),
                Ok(EventsResult { upserts: vec![], deleted: vec!["a".into()], next_sync_token: Some("t2".into()) }),
            ]),
            seen: Mutex::new(vec![]),
        };
        block(sync_calendar(&fake, "tok", &store, &cal, 0)).unwrap();
        let stored = store.lock().unwrap().calendars().unwrap().remove(0);
        (cal.sync_token, cal.full_at) = (stored.sync_token, stored.full_at);
        assert_eq!(cal.sync_token.as_deref(), Some("t1"));
        block(sync_calendar(&fake, "tok", &store, &cal, 0)).unwrap();
        assert_eq!(*fake.seen.lock().unwrap(), ["window", "inc:t1"]);
        let evs = store.lock().unwrap().events_between(0, 10_000).unwrap();
        assert_eq!(evs.iter().map(|e| e.event.remote_id.as_str()).collect::<Vec<_>>(), ["b"]);
    }

    #[test]
    fn a_week_old_full_download_is_repeated_even_with_a_token() {
        let (store, mut cal) = setup();
        cal.sync_token = Some("t".into());
        cal.full_at = Some(1_000);
        let fake = Fake { results: Mutex::new(vec![Ok(EventsResult { upserts: vec![ev("a")], deleted: vec![], next_sync_token: Some("t2".into()) })]), seen: Mutex::new(vec![]) };
        block(sync_calendar(&fake, "tok", &store, &cal, 1_000 + FULL_RESYNC_SECS + 1)).unwrap();
        assert_eq!(*fake.seen.lock().unwrap(), ["window"]);
        let fresh = Fake { results: Mutex::new(vec![Ok(EventsResult::default())]), seen: Mutex::new(vec![]) };
        block(sync_calendar(&fresh, "tok", &store, &cal, 1_000 + FULL_RESYNC_SECS)).unwrap();
        assert_eq!(*fresh.seen.lock().unwrap(), ["inc:t"]);
    }

    #[test]
    fn gone_falls_back_to_full_and_replaces_everything() {
        let (store, mut cal) = setup();
        store.lock().unwrap().apply_events(cal.id, true, &[ev("stale")], &[], Some("old")).unwrap();
        cal.sync_token = Some("old".into());
        cal.full_at = Some(0);
        let fake = Fake {
            results: Mutex::new(vec![Err(ApiError::Gone), Ok(EventsResult { upserts: vec![ev("fresh")], deleted: vec![], next_sync_token: Some("new".into()) })]),
            seen: Mutex::new(vec![]),
        };
        block(sync_calendar(&fake, "tok", &store, &cal, 0)).unwrap();
        assert_eq!(*fake.seen.lock().unwrap(), ["inc:old", "window"]);
        let evs = store.lock().unwrap().events_between(0, 10_000).unwrap();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].event.remote_id, "fresh");
    }

    #[test]
    fn network_error_keeps_cache_untouched() {
        let (store, cal) = setup();
        store.lock().unwrap().apply_events(cal.id, true, &[ev("keep")], &[], Some("t")).unwrap();
        let fake = Fake { results: Mutex::new(vec![Err(ApiError::Network("offline".into()))]), seen: Mutex::new(vec![]) };
        let mut c = cal.clone();
        c.sync_token = Some("t".into());
        assert!(block(sync_calendar(&fake, "tok", &store, &c, 0)).is_err());
        assert_eq!(store.lock().unwrap().events_between(0, 10_000).unwrap().len(), 1);
    }
}
