//! Background service: sign-in, token handling and periodic calendar sync.
//! Runs on its own thread with a tokio runtime; the UI talks to it through `Service`.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::task::AbortHandle;

use crate::t;
use crate::model::{Account, Calendar, Health, ProviderKind, STATUS_OK, STATUS_REAUTH};
use crate::providers::provider::{ApiError, CalendarSource, ConnectInput, Connected, Credential, EventsRequest, Provider};
use crate::providers::Registry;
use crate::store::{LockExt, Store};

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
    AddAccount(ProviderKind, ConnectInput),
    Reconnect(i64),
    CancelLogin,
    RemoveAccount(i64),
    /// Sync one account now, leaving the regular schedule alone.
    SyncAccount(i64),
    CalendarEnabled(i64, bool),
    CalendarColor(i64, Option<String>),
    CalendarLeads(i64, Option<Vec<u32>>),
    /// The user is typing the address of an ICS calendar: look up the name the feed gives itself.
    SuggestName(String),
}

/// What the service tells the UI.
#[derive(Debug, Clone)]
pub enum Note {
    /// Stored data changed: re-read accounts, calendars and events.
    Changed,
    LoginPending(bool),
    Message(String),
    /// A new account was connected.
    Connected,
    /// The name a calendar feed gives itself, for the address the user typed.
    SuggestedName { url: String, name: String },
    /// A one-off sync of one account finished.
    SyncDone { id: i64, ok: bool },
    /// An account keeps failing to sync (or its sign-in expired): tell the user, once.
    SyncFailed { id: i64, title: String, reason: String, reauth: bool },
}

/// Failures in a row before the user is told about an error that may pass by itself (a network
/// hiccup, a server having a bad minute). A sign-in that expired never gets better alone.
const FAILS_BEFORE_NOTICE: u32 = 2;

/// Decides when a sync failure is worth a notice: once per run of failures, until it works again.
#[derive(Default)]
struct FailTracker {
    fails: HashMap<i64, u32>,
    told: HashSet<i64>,
}

impl FailTracker {
    /// The account synced fine: the next failure counts from scratch.
    fn ok(&mut self, id: i64) {
        self.fails.remove(&id);
        self.told.remove(&id);
    }

    /// The account failed. True when the user should be told now.
    fn failed(&mut self, id: i64, reauth: bool) -> bool {
        let n = self.fails.entry(id).or_insert(0);
        *n += 1;
        let due = reauth || *n >= FAILS_BEFORE_NOTICE;
        due && self.told.insert(id)
    }
}

enum Msg {
    Cmd(Cmd),
    LoginDone { kind: ProviderKind, result: Result<Connected, String> },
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
    let tx_service = tx.clone();
    std::thread::Builder::new()
        .name("sync".into())
        .spawn(move || {
            let http = match reqwest::Client::builder().timeout(Duration::from_secs(30)).build() {
                Ok(c) => c,
                Err(e) => return tracing::error!("cannot build http client: {e}"),
            };
            let worker = Worker { store, notify, tx, registry: Registry::new(&http), http, peek: None, creds: HashMap::new(), login: None, only: None, fails: FailTracker::default(), listed: HashMap::new() };
            match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
                Ok(rt) => rt.block_on(worker.run(rx)),
                Err(e) => tracing::error!("cannot start sync runtime: {e}"),
            }
        })
        .expect("spawn sync thread");
    Service { tx: tx_service }
}

struct Worker {
    store: Arc<Mutex<Store>>,
    notify: Arc<dyn Fn(Note) + Send + Sync>,
    tx: UnboundedSender<Msg>,
    http: reqwest::Client,
    registry: Registry,
    /// Lookup of a suggested name in progress; replaced by the next keystroke.
    peek: Option<AbortHandle>,
    /// Cached credentials by account id.
    creds: HashMap<i64, Credential>,
    login: Option<AbortHandle>,
    /// Account of a pending one-off sync (`Cmd::SyncAccount`).
    only: Option<i64>,
    fails: FailTracker,
    /// When the calendar list of each account was last refreshed.
    listed: HashMap<i64, i64>,
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

impl Worker {
    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<Msg>) {
        let mut next_sync = Instant::now();
        let mut backoff = BACKOFF_MIN;
        let mut last_tick = Instant::now();
        let mut tick = tokio::time::interval(Duration::from_secs(30));
        loop {
            let sync_now = tokio::select! {
                msg = rx.recv() => match msg {
                    None => return,
                    Some(Msg::Cmd(cmd)) => self.command(cmd),
                    Some(Msg::LoginDone { kind, result }) => self.login_done(kind, result),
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
                let result = self.sync_all(only).await;
                if let Some(id) = only {
                    let ok = self.account(id).is_some_and(|a| a.health() == Health::Ok);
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
        self.store.lock_recover().account(id).ok().flatten()
    }

    fn command(&mut self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::AddAccount(kind, input) => self.start_login(kind, input, None),
            Cmd::Reconnect(id) => match self.account(id).and_then(|a| a.kind()) {
                Some(kind) => self.start_login(kind, ConnectInput::Interactive, Some(id)),
                None => false,
            },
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
                    if let Some(provider) = acc.kind().and_then(|k| self.registry.get(k)) {
                        provider.forget(&acc);
                    }
                    let _ = self.store.lock_recover().delete_account(id);
                    self.creds.remove(&id);
                    (self.notify)(Note::Changed);
                }
                false
            }
            Cmd::SyncAccount(id) => {
                self.only = Some(id);
                true
            }
            Cmd::CalendarEnabled(id, enabled) => {
                let _ = self.store.lock_recover().set_calendar_enabled(id, enabled);
                (self.notify)(Note::Changed);
                enabled
            }
            Cmd::CalendarLeads(id, leads) => {
                let _ = self.store.lock_recover().set_calendar_leads(id, leads.as_deref());
                (self.notify)(Note::Changed);
                false
            }
            Cmd::SuggestName(url) => {
                if let Some(h) = self.peek.take() {
                    h.abort();
                }
                let (http, notify) = (self.http.clone(), self.notify.clone());
                self.peek = Some(
                    tokio::spawn(async move {
                        // Wait for the typing to stop, so half-typed addresses are not requested.
                        tokio::time::sleep(Duration::from_millis(700)).await;
                        if let Some(name) = crate::providers::ics::peek_name(&http, &url).await {
                            notify(Note::SuggestedName { url, name });
                        }
                    })
                    .abort_handle(),
                );
                false
            }
            Cmd::CalendarColor(id, color) => {
                let _ = self.store.lock_recover().set_calendar_color(id, color.as_deref());
                (self.notify)(Note::Changed);
                false
            }
        }
    }

    fn start_login(&mut self, kind: ProviderKind, input: ConnectInput, reconnect: Option<i64>) -> bool {
        if self.login.is_some() {
            return false;
        }
        let Some(provider) = self.registry.get(kind) else { return false };
        let expect = reconnect.and_then(|id| self.account(id)).map(|a| a.email);
        let tx = self.tx.clone();
        let task = tokio::spawn(async move {
            let result = provider.connect(input, expect.as_deref()).await;
            let _ = tx.send(Msg::LoginDone { kind, result });
        });
        self.login = Some(task.abort_handle());
        (self.notify)(Note::LoginPending(true));
        false
    }

    fn login_done(&mut self, kind: ProviderKind, result: Result<Connected, String>) -> bool {
        self.login = None;
        (self.notify)(Note::LoginPending(false));
        let connected = match result {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("sign-in failed: {e}");
                // An address problem is not a "sign-in" problem: only browser sign-ins get that prefix.
                (self.notify)(Note::Message(if kind == ProviderKind::Ics { e } else { t!("Sign-in failed: {}", e) }));
                return false;
            }
        };
        // Not `match store.lock()...`: the guard would live through the arms and the second lock
        // below would wait for the first one forever, freezing every window that reads the store.
        let saved = self.store.lock_recover().upsert_account(kind.as_str(), &connected.identity);
        match saved {
            Ok(id) => {
                let _ = self.store.lock_recover().set_account_label(id, connected.label.as_deref());
                self.creds.insert(id, connected.credential);
                tracing::info!("account connected");
                (self.notify)(Note::Connected);
                (self.notify)(Note::Changed);
                true
            }
            Err(e) => {
                tracing::error!("cannot save account: {e}");
                false
            }
        }
    }

    /// A credential for the account: the cached one while it is fresh, else a renewed one.
    async fn credential(&mut self, acc: &Account, provider: &dyn Provider) -> Result<Credential, ApiError> {
        if let Some(c) = self.creds.get(&acc.id).filter(|c| c.is_fresh()) {
            return Ok(c.clone());
        }
        let c = provider.authorize(acc).await?;
        self.creds.insert(acc.id, c.clone());
        Ok(c)
    }

    /// Sync every healthy account, or just `only`. Err(()) when something failed and a retry is due.
    async fn sync_all(&mut self, only: Option<i64>) -> Result<(), ()> {
        let accounts = self.store.lock_recover().accounts().unwrap_or_default();
        let mut failed = false;
        let due: Vec<Account> = accounts.into_iter().filter(|a| a.status == STATUS_OK && only.is_none_or(|id| id == a.id)).collect();
        for (acc, result) in self.sync_accounts(&due, only.is_some()).await {
            let acc = &acc;
            let err = match result {
                Ok(()) => {
                    self.fails.ok(acc.id);
                    continue;
                }
                Err(e) => e,
            };
            let reauth = matches!(err, ApiError::ReauthRequired);
            if reauth {
                tracing::warn!("account needs sign-in again");
                let _ = self.store.lock_recover().set_account_status(acc.id, STATUS_REAUTH, Some(&ApiError::ReauthRequired.code()));
                self.creds.remove(&acc.id);
            } else {
                tracing::warn!("sync failed: {err}");
                let _ = self.store.lock_recover().set_account_error(acc.id, &err.code());
                failed = true;
            }
            // A sync the user asked for shows its own result; the notice is for the background ones.
            if only.is_none() && self.fails.failed(acc.id, reauth) {
                (self.notify)(Note::SyncFailed { id: acc.id, title: format!("{} ({})", acc.title(), acc.kind().map_or("?", ProviderKind::display_name)), reason: err.to_string(), reauth });
            }
        }
        let _ = self.store.lock_recover().prune(now() - PAST_SECS);
        if failed {
            Err(())
        } else {
            Ok(())
        }
    }

    /// Sync the accounts side by side (a slow feed does not hold the others up). Credentials are
    /// resolved first, one by one, because they live in the worker; a refused token gets one
    /// renewal and a second go. The results come back in the order of `accounts`.
    /// With `manual` the list of calendars is refreshed too, which is otherwise done once a day.
    async fn sync_accounts(&mut self, accounts: &[Account], manual: bool) -> Vec<(Account, Result<(), ApiError>)> {
        let at = now();
        let refresh = |listed: &HashMap<i64, i64>, id: i64| manual || listed.get(&id).is_none_or(|t| at - t > LIST_EVERY_SECS);
        let mut results: Vec<Option<Result<(), ApiError>>> = (0..accounts.len()).map(|_| None).collect();
        let mut ready: Vec<(usize, Arc<dyn Provider>, Credential)> = Vec::new();
        for (i, acc) in accounts.iter().enumerate() {
            let Some(provider) = acc.kind().and_then(|k| self.registry.get(k)) else {
                results[i] = Some(Err(ApiError::Other(format!("unknown provider {}", acc.provider))));
                continue;
            };
            match self.credential(acc, &*provider).await {
                Ok(cred) => ready.push((i, provider, cred)),
                Err(e) => results[i] = Some(Err(e)),
            }
        }
        let limit = Arc::new(tokio::sync::Semaphore::new(ACCOUNTS_AT_ONCE));
        let mut tasks = tokio::task::JoinSet::new();
        for (i, provider, cred) in ready.iter().cloned() {
            let (acc, store, limit) = (accounts[i].clone(), self.store.clone(), limit.clone());
            let list = refresh(&self.listed, acc.id);
            tasks.spawn(async move {
                let _slot = limit.acquire_owned().await;
                (i, sync_account_with(provider, &acc, &cred, &store, list).await)
            });
        }
        while let Some(done) = tasks.join_next().await {
            match done {
                Ok((i, result)) => results[i] = Some(result),
                Err(e) => tracing::error!("account sync task failed: {e}"),
            }
        }
        // The token was refused: get a fresh one and go through that account once more.
        for (i, provider, _) in ready {
            if !matches!(results[i], Some(Err(ApiError::Unauthorized))) {
                continue;
            }
            let acc = &accounts[i];
            self.creds.remove(&acc.id);
            results[i] = Some(match self.credential(acc, &*provider).await {
                Ok(cred) => sync_account_with(provider, acc, &cred, &self.store, true).await,
                Err(e) => Err(e),
            });
        }
        for (acc, r) in accounts.iter().zip(&results) {
            if matches!(r, Some(Ok(()))) && refresh(&self.listed, acc.id) {
                self.listed.insert(acc.id, at);
            }
        }
        accounts.iter().cloned().zip(results).map(|(acc, r)| (acc, r.unwrap_or_else(|| Err(ApiError::Other("sync did not finish".into()))))).collect()
    }
}

/// How many accounts are synced at the same time.
const ACCOUNTS_AT_ONCE: usize = 3;

/// The list of calendars of an account is asked for again this often (and at a manual sync).
const LIST_EVERY_SECS: i64 = 86_400;

/// How many calendars of one account are downloaded at the same time.
const CALENDARS_AT_ONCE: usize = 4;

/// Download the enabled calendars of an account side by side, after refreshing the list of
/// calendars when `list` says so (or when there is none to download yet).
/// `Unauthorized` wins over other errors, so the caller can renew the credential and retry.
pub async fn sync_account_with(provider: Arc<dyn CalendarSource>, acc: &Account, cred: &Credential, store: &Arc<Mutex<Store>>, list: bool) -> Result<(), ApiError> {
    let stored = |store: &Arc<Mutex<Store>>| -> Result<Vec<Calendar>, ApiError> { store.lock_recover().enabled_calendars_of(acc.id).map_err(|e| ApiError::Other(e.to_string())) };
    let mut calendars = stored(store)?;
    if list || calendars.is_empty() {
        let remote = provider.list_calendars(acc, cred).await?;
        store.lock_recover().sync_calendars(acc.id, &remote).map_err(|e| ApiError::Other(e.to_string()))?;
        calendars = stored(store)?;
    }
    let mut any_ok = calendars.is_empty();
    let (at, limit) = (now(), Arc::new(tokio::sync::Semaphore::new(CALENDARS_AT_ONCE)));
    let mut tasks = tokio::task::JoinSet::new();
    for cal in calendars {
        let (provider, acc, cred, store, limit) = (provider.clone(), acc.clone(), cred.clone(), store.clone(), limit.clone());
        tasks.spawn(async move {
            let _slot = limit.acquire_owned().await;
            sync_calendar(&*provider, &acc, &cred, &store, &cal, at).await
        });
    }
    let mut first_err: Option<ApiError> = None;
    while let Some(done) = tasks.join_next().await {
        match done.map_err(|e| ApiError::Other(e.to_string())).and_then(|r| r) {
            Ok(()) => any_ok = true,
            Err(e) => {
                tracing::warn!("calendar sync failed: {e}");
                if first_err.is_none() || matches!(e, ApiError::Unauthorized) {
                    first_err = Some(e);
                }
            }
        }
    }
    // One calendar that keeps failing must not make the whole account look stale.
    if any_ok {
        store.lock_recover().set_account_synced(acc.id, now()).map_err(|e| ApiError::Other(e.to_string()))?;
    }
    first_err.map_or(Ok(()), Err)
}

/// Download one calendar and store the result. Uses the sync token when there is one; an
/// expired token (410) falls back to a full download of the window.
pub async fn sync_calendar(provider: &dyn CalendarSource, acc: &Account, cred: &Credential, store: &Mutex<Store>, cal: &Calendar, now: i64) -> Result<(), ApiError> {
    let window = EventsRequest::Window { from: now - PAST_SECS, to: now + FUTURE_SECS };
    let due = cal.full_at.is_none_or(|t| now - t > FULL_RESYNC_SECS);
    let (res, full) = match cal.sync_token.as_ref().filter(|_| !due) {
        Some(t) => match provider.fetch_events(acc, cred, &cal.remote_id, &EventsRequest::Incremental { sync_token: t.clone() }).await {
            Err(ApiError::Gone) => (provider.fetch_events(acc, cred, &cal.remote_id, &window).await?, true),
            r => (r?, false),
        },
        None => (provider.fetch_events(acc, cred, &cal.remote_id, &window).await?, true),
    };
    // Nothing new from a source we already stored in full: skip rewriting every event.
    if res.unchanged && full && cal.full_at.is_some() {
        return Ok(());
    }
    store
        .lock_recover()
        .apply_events(cal.id, full, &res.upserts, &res.deleted, res.next_sync_token.as_deref())
        .map_err(|e| ApiError::Other(e.to_string()))?;
    provider.stored(acc, &window);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_failure_is_announced_once_and_only_when_it_lasts() {
        let mut t = super::FailTracker::default();
        assert!(!t.failed(1, false), "one failure may pass by itself");
        assert!(t.failed(1, false), "the second in a row is told");
        assert!(!t.failed(1, false), "and only once");
        t.ok(1);
        assert!(!t.failed(1, false), "after working again it counts from scratch");
        assert!(t.failed(1, false));
    }

    #[test]
    fn an_expired_sign_in_is_announced_at_once() {
        let mut t = super::FailTracker::default();
        assert!(t.failed(7, true));
        assert!(!t.failed(7, true));
        assert!(!t.failed(8, false), "accounts are counted apart");
    }

    use super::*;
    use crate::model::{EventRec, RemoteCalendar};
    use crate::providers::provider::EventsResult;

    /// Scripted provider: returns the queued results in order and records the requests.
    struct Fake {
        results: Mutex<Vec<Result<EventsResult, ApiError>>>,
        seen: Mutex<Vec<String>>,
    }

    #[async_trait::async_trait]
    impl CalendarSource for Fake {
        async fn list_calendars(&self, _: &Account, _: &Credential) -> Result<Vec<RemoteCalendar>, ApiError> {
            Ok(vec![])
        }
        async fn fetch_events(&self, _: &Account, _: &Credential, _: &str, req: &EventsRequest) -> Result<EventsResult, ApiError> {
            self.seen.lock_recover().push(match req {
                EventsRequest::Window { .. } => "window".into(),
                EventsRequest::Incremental { sync_token } => format!("inc:{sync_token}"),
            });
            self.results.lock_recover().remove(0)
        }
    }

    fn acc() -> Account {
        Account { id: 1, provider: "google".into(), email: "me@x.com".into(), status: STATUS_OK.into(), last_sync: None, last_error: None, label: None }
    }

    /// Adding an account saves its label right after creating it, both under the store lock.
    #[test]
    fn connecting_an_account_does_not_deadlock_and_saves_the_label() {
        let store = Arc::new(Mutex::new(Store::open_memory().unwrap()));
        let (tx, rx) = std::sync::mpsc::channel();
        let (store2, tx2) = (store.clone(), tx.clone());
        std::thread::spawn(move || {
            let (utx, _urx) = mpsc::unbounded_channel();
            let http = reqwest::Client::new();
            let mut worker = Worker { store: store2, notify: Arc::new(|_| {}), tx: utx, registry: Registry::new(&http), http, peek: None, creds: HashMap::new(), login: None, only: None, fails: FailTracker::default(), listed: HashMap::new() };
            let connected = Connected { identity: "ics-abc".into(), label: Some("Team Rome".into()), credential: Credential::None };
            let sync_now = worker.login_done(ProviderKind::Ics, Ok(connected));
            let _ = tx2.send(sync_now);
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(true), "login_done hung");
        let acc = store.lock_recover().accounts().unwrap().remove(0);
        assert_eq!(acc.provider, "ics");
        assert_eq!(acc.label.as_deref(), Some("Team Rome"));
        drop(tx);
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
                Ok(EventsResult { upserts: vec![ev("a"), ev("b")], deleted: vec![], next_sync_token: Some("t1".into()), ..Default::default() }),
                Ok(EventsResult { upserts: vec![], deleted: vec!["a".into()], next_sync_token: Some("t2".into()), ..Default::default() }),
            ]),
            seen: Mutex::new(vec![]),
        };
        block(sync_calendar(&fake, &acc(), &Credential::None, &store, &cal, 0)).unwrap();
        let stored = store.lock_recover().calendars().unwrap().remove(0);
        (cal.sync_token, cal.full_at) = (stored.sync_token, stored.full_at);
        assert_eq!(cal.sync_token.as_deref(), Some("t1"));
        block(sync_calendar(&fake, &acc(), &Credential::None, &store, &cal, 0)).unwrap();
        assert_eq!(*fake.seen.lock_recover(), ["window", "inc:t1"]);
        let evs = store.lock_recover().events_between(0, 10_000).unwrap();
        assert_eq!(evs.iter().map(|e| e.event.remote_id.as_str()).collect::<Vec<_>>(), ["b"]);
    }

    #[test]
    fn a_week_old_full_download_is_repeated_even_with_a_token() {
        let (store, mut cal) = setup();
        cal.sync_token = Some("t".into());
        cal.full_at = Some(1_000);
        let fake = Fake { results: Mutex::new(vec![Ok(EventsResult { upserts: vec![ev("a")], deleted: vec![], next_sync_token: Some("t2".into()), ..Default::default() })]), seen: Mutex::new(vec![]) };
        block(sync_calendar(&fake, &acc(), &Credential::None, &store, &cal, 1_000 + FULL_RESYNC_SECS + 1)).unwrap();
        assert_eq!(*fake.seen.lock_recover(), ["window"]);
        let fresh = Fake { results: Mutex::new(vec![Ok(EventsResult::default())]), seen: Mutex::new(vec![]) };
        block(sync_calendar(&fresh, &acc(), &Credential::None, &store, &cal, 1_000 + FULL_RESYNC_SECS)).unwrap();
        assert_eq!(*fresh.seen.lock_recover(), ["inc:t"]);
    }

    #[test]
    fn an_unchanged_source_is_not_stored_again_unless_it_was_never_stored() {
        let (store, mut cal) = setup();
        let unchanged = || Fake { results: Mutex::new(vec![Ok(EventsResult { unchanged: true, ..Default::default() })]), seen: Mutex::new(vec![]) };
        // Never stored in full (full_at is empty): the empty result is applied as it is.
        store.lock_recover().apply_events(cal.id, true, &[ev("a")], &[], None).unwrap();
        block(sync_calendar(&unchanged(), &acc(), &Credential::None, &store, &cal, 0)).unwrap();
        assert!(store.lock_recover().events_between(0, 10_000).unwrap().is_empty(), "no earlier full download: stored as given");
        // Stored in full before: left alone.
        store.lock_recover().apply_events(cal.id, true, &[ev("a")], &[], None).unwrap();
        cal.full_at = Some(1);
        block(sync_calendar(&unchanged(), &acc(), &Credential::None, &store, &cal, 0)).unwrap();
        assert_eq!(store.lock_recover().events_between(0, 10_000).unwrap().len(), 1, "unchanged: nothing rewritten");
    }

    /// Three calendars, each download takes a moment; records how many ran together.
    struct Slow {
        running: std::sync::atomic::AtomicUsize,
        peak: std::sync::atomic::AtomicUsize,
        refuse: Option<&'static str>,
    }

    #[async_trait::async_trait]
    impl CalendarSource for Slow {
        async fn list_calendars(&self, _: &Account, _: &Credential) -> Result<Vec<RemoteCalendar>, ApiError> {
            let cal = |id: &str| RemoteCalendar { remote_id: id.into(), name: id.into(), color: "#000000".into(), primary: false, selected: true, access_role: "owner".into(), time_zone: "UTC".into() };
            Ok(vec![cal("c1"), cal("c2"), cal("c3")])
        }
        async fn fetch_events(&self, _: &Account, _: &Credential, calendar_id: &str, _: &EventsRequest) -> Result<EventsResult, ApiError> {
            use std::sync::atomic::Ordering::SeqCst;
            let now = self.running.fetch_add(1, SeqCst) + 1;
            self.peak.fetch_max(now, SeqCst);
            tokio::time::sleep(Duration::from_millis(50)).await;
            self.running.fetch_sub(1, SeqCst);
            if self.refuse == Some(calendar_id) {
                return Err(ApiError::Unauthorized);
            }
            Ok(EventsResult { upserts: vec![ev(calendar_id)], ..Default::default() })
        }
    }

    #[test]
    fn calendars_of_an_account_download_together_and_all_get_stored() {
        let (store, _) = setup();
        let store = Arc::new(store);
        let slow = Arc::new(Slow { running: Default::default(), peak: Default::default(), refuse: None });
        block(sync_account_with(slow.clone(), &acc(), &Credential::None, &store, true)).unwrap();
        assert_eq!(slow.peak.load(std::sync::atomic::Ordering::SeqCst), 3, "side by side");
        assert_eq!(store.lock_recover().events_between(0, 10_000).unwrap().len(), 3);
        assert!(store.lock_recover().accounts().unwrap()[0].last_sync.is_some());
    }

    #[test]
    fn a_refused_token_is_reported_even_when_other_calendars_work() {
        let (store, _) = setup();
        let store = Arc::new(store);
        let slow = Arc::new(Slow { running: Default::default(), peak: Default::default(), refuse: Some("c2") });
        let result = block(sync_account_with(slow, &acc(), &Credential::None, &store, true));
        assert!(matches!(result, Err(ApiError::Unauthorized)), "{result:?}");
        assert_eq!(store.lock_recover().events_between(0, 10_000).unwrap().len(), 2, "the others are kept");
    }

    /// Stands in for the ICS provider: every list takes a moment, the account "b" is refused once.
    struct Accounts {
        running: std::sync::atomic::AtomicUsize,
        peak: std::sync::atomic::AtomicUsize,
        authorized: std::sync::atomic::AtomicUsize,
        b_refused: std::sync::atomic::AtomicBool,
    }

    #[async_trait::async_trait]
    impl CalendarSource for Accounts {
        async fn list_calendars(&self, acc: &Account, _: &Credential) -> Result<Vec<RemoteCalendar>, ApiError> {
            use std::sync::atomic::Ordering::SeqCst;
            let now = self.running.fetch_add(1, SeqCst) + 1;
            self.peak.fetch_max(now, SeqCst);
            tokio::time::sleep(Duration::from_millis(50)).await;
            self.running.fetch_sub(1, SeqCst);
            if acc.email == "b" && self.b_refused.swap(false, SeqCst) {
                return Err(ApiError::Unauthorized);
            }
            if acc.email == "c" {
                return Err(ApiError::Network("offline".into()));
            }
            Ok(vec![])
        }
        async fn fetch_events(&self, _: &Account, _: &Credential, _: &str, _: &EventsRequest) -> Result<EventsResult, ApiError> {
            Ok(EventsResult::default())
        }
    }

    #[async_trait::async_trait]
    impl Provider for Accounts {
        fn kind(&self) -> ProviderKind {
            ProviderKind::Ics
        }
        async fn connect(&self, _: crate::providers::provider::ConnectInput, _: Option<&str>) -> Result<Connected, String> {
            Err("not used".into())
        }
        async fn authorize(&self, _: &Account) -> Result<Credential, ApiError> {
            self.authorized.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Credential::None)
        }
        fn forget(&self, _: &Account) {}
    }

    #[test]
    fn accounts_sync_together_each_with_its_own_result() {
        use std::sync::atomic::Ordering::SeqCst;
        let fake = Arc::new(Accounts { running: Default::default(), peak: Default::default(), authorized: Default::default(), b_refused: true.into() });
        let (utx, _urx) = mpsc::unbounded_channel();
        let http = reqwest::Client::new();
        let store = Arc::new(Mutex::new(Store::open_memory().unwrap()));
        let mut worker = Worker { store, notify: Arc::new(|_| {}), tx: utx, registry: Registry::with(vec![fake.clone()]), http, peek: None, creds: HashMap::new(), login: None, only: None, fails: FailTracker::default(), listed: HashMap::new() };
        let account = |id: i64, email: &str| Account { id, provider: "ics".into(), email: email.into(), status: STATUS_OK.into(), last_sync: None, last_error: None, label: None };
        let accounts = [account(1, "a"), account(2, "b"), account(3, "c")];
        let results = block(worker.sync_accounts(&accounts, false));
        assert_eq!(fake.peak.load(SeqCst), 3, "side by side");
        assert_eq!(results.iter().map(|(a, _)| a.email.as_str()).collect::<Vec<_>>(), ["a", "b", "c"], "in the order given");
        assert!(results[0].1.is_ok());
        assert!(results[1].1.is_ok(), "a refused token is renewed and tried again: {:?}", results[1].1);
        assert!(matches!(results[2].1, Err(ApiError::Network(_))), "one failing account does not touch the others");
        assert_eq!(fake.authorized.load(SeqCst), 4, "three credentials, one renewed");
    }

    #[test]
    fn gone_falls_back_to_full_and_replaces_everything() {
        let (store, mut cal) = setup();
        store.lock_recover().apply_events(cal.id, true, &[ev("stale")], &[], Some("old")).unwrap();
        cal.sync_token = Some("old".into());
        cal.full_at = Some(0);
        let fake = Fake {
            results: Mutex::new(vec![Err(ApiError::Gone), Ok(EventsResult { upserts: vec![ev("fresh")], deleted: vec![], next_sync_token: Some("new".into()), ..Default::default() })]),
            seen: Mutex::new(vec![]),
        };
        block(sync_calendar(&fake, &acc(), &Credential::None, &store, &cal, 0)).unwrap();
        assert_eq!(*fake.seen.lock_recover(), ["inc:old", "window"]);
        let evs = store.lock_recover().events_between(0, 10_000).unwrap();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].event.remote_id, "fresh");
    }

    #[test]
    fn network_error_keeps_cache_untouched() {
        let (store, cal) = setup();
        store.lock_recover().apply_events(cal.id, true, &[ev("keep")], &[], Some("t")).unwrap();
        let fake = Fake { results: Mutex::new(vec![Err(ApiError::Network("offline".into()))]), seen: Mutex::new(vec![]) };
        let mut c = cal.clone();
        c.sync_token = Some("t".into());
        assert!(block(sync_calendar(&fake, &acc(), &Credential::None, &store, &c, 0)).is_err());
        assert_eq!(store.lock_recover().events_between(0, 10_000).unwrap().len(), 1);
    }
}
