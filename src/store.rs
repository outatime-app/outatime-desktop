//! SQLite cache: accounts, calendars, events, attendees.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{params, Connection, OptionalExtension};

use crate::model::*;

/// Locking that survives a thread that panicked while holding the lock. A plain `lock().unwrap()`
/// would make every later user of the store panic too, taking the whole app down; the data behind
/// these locks (the SQLite cache, a pending list) stays usable after such a panic.
pub trait LockExt<T> {
    fn lock_recover(&self) -> MutexGuard<'_, T>;
}

impl<T> LockExt<T> for Mutex<T> {
    fn lock_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE accounts (
    id INTEGER PRIMARY KEY,
    provider TEXT NOT NULL,
    email TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'ok',
    last_sync INTEGER,
    last_error TEXT,
    UNIQUE(provider, email)
);
CREATE TABLE calendars (
    id INTEGER PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    remote_id TEXT NOT NULL,
    name TEXT NOT NULL,
    google_color TEXT NOT NULL,
    color_override TEXT,
    enabled INTEGER NOT NULL,
    is_primary INTEGER NOT NULL,
    access_role TEXT NOT NULL,
    time_zone TEXT NOT NULL,
    sync_token TEXT,
    UNIQUE(account_id, remote_id)
);
CREATE TABLE events (
    id INTEGER PRIMARY KEY,
    calendar_id INTEGER NOT NULL REFERENCES calendars(id) ON DELETE CASCADE,
    remote_id TEXT NOT NULL,
    ical_uid TEXT NOT NULL,
    html_link TEXT NOT NULL,
    title TEXT NOT NULL,
    start_ts INTEGER NOT NULL,
    end_ts INTEGER NOT NULL,
    all_day INTEGER NOT NULL,
    start_tz TEXT NOT NULL,
    location TEXT NOT NULL,
    description TEXT NOT NULL,
    status TEXT NOT NULL,
    recurring_id TEXT NOT NULL,
    organizer_email TEXT NOT NULL,
    organizer_self INTEGER NOT NULL,
    creator_email TEXT NOT NULL,
    creator_self INTEGER NOT NULL,
    my_response TEXT NOT NULL,
    transparency TEXT NOT NULL,
    visibility TEXT NOT NULL,
    event_type TEXT NOT NULL,
    updated TEXT NOT NULL,
    attachments_json TEXT NOT NULL,
    links_json TEXT NOT NULL,
    raw TEXT NOT NULL,
    UNIQUE(calendar_id, remote_id)
);
CREATE INDEX events_time ON events(start_ts, end_ts);
CREATE TABLE attendees (
    event_id INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    email TEXT NOT NULL,
    response TEXT NOT NULL,
    organizer INTEGER NOT NULL,
    is_self INTEGER NOT NULL,
    optional INTEGER NOT NULL,
    resource INTEGER NOT NULL
);
CREATE INDEX attendees_event ON attendees(event_id);
"#, r#"
CREATE TABLE alert_state (
    calendar_id INTEGER NOT NULL REFERENCES calendars(id) ON DELETE CASCADE,
    remote_id TEXT NOT NULL,
    start_ts INTEGER NOT NULL,
    dismissed INTEGER NOT NULL DEFAULT 0,
    snoozed_until INTEGER,
    postponed_until INTEGER,
    fired TEXT NOT NULL DEFAULT '',
    PRIMARY KEY(calendar_id, remote_id)
);
"#, r#"
ALTER TABLE calendars ADD COLUMN lead_minutes TEXT;
"#, r#"
ALTER TABLE calendars ADD COLUMN full_at INTEGER;
"#, r#"
ALTER TABLE calendars RENAME COLUMN google_color TO provider_color;
"#, r#"
ALTER TABLE accounts ADD COLUMN label TEXT;
"#, r#"
ALTER TABLE calendars ADD COLUMN fingerprint INTEGER;
"#];

/// A number that stands for a set of downloaded events, whatever their order. `raw` is left out: it
/// carries version tags that may change while the event stays the same. Another version of the app
/// may compute another number, which only means that the events are written once more.
fn fingerprint(events: &[EventRec]) -> i64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut each: Vec<u64> = events
        .iter()
        .map(|e| {
            // Every field is named, so a new one cannot be forgotten here.
            let EventRec {
                remote_id, ical_uid, html_link, title, start, end, all_day, start_tz, location, description, status, recurring_id, organizer_email, organizer_self,
                creator_email, creator_self, my_response, transparency, visibility, event_type, updated, attachments_json, attendees, links, raw: _,
            } = e;
            let mut h = DefaultHasher::new();
            (remote_id, ical_uid, html_link, title, start, end, all_day, start_tz, location, description).hash(&mut h);
            (status, recurring_id, organizer_email, organizer_self, creator_email, creator_self).hash(&mut h);
            (my_response, transparency, visibility, event_type, updated, attachments_json, attendees, links).hash(&mut h);
            h.finish()
        })
        .collect();
    each.sort_unstable();
    let mut h = DefaultHasher::new();
    each.hash(&mut h);
    h.finish() as i64
}

pub struct Store {
    conn: Connection,
}

type Result<T> = rusqlite::Result<T>;

const ACCOUNT_COLS: &str = "id, provider, email, status, last_sync, last_error, label";

fn account_row(r: &rusqlite::Row) -> Result<Account> {
    Ok(Account { id: r.get(0)?, provider: r.get(1)?, email: r.get(2)?, status: r.get(3)?, last_sync: r.get(4)?, last_error: r.get(5)?, label: r.get(6)? })
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = Connection::open(path)?;
        let check: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if check != "ok" {
            return Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT), Some(check)));
        }
        Self::init(conn)
    }

    /// Open the database; if the file is damaged, keep it aside as `.bad-<time>` and start a new
    /// one. Everything in it can be fetched again from the calendar provider; only alert state
    /// (dismissed, snoozed) is lost.
    pub fn open_or_recover(path: &Path) -> Result<Store> {
        match Self::open(path) {
            Ok(s) => Ok(s),
            Err(err) => {
                tracing::error!("database is damaged ({err}), starting a new one");
                let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                for suffix in ["", "-wal", "-shm"] {
                    let from = format!("{}{suffix}", path.display());
                    let _ = std::fs::rename(&from, format!("{}.bad-{stamp}{suffix}", path.display()));
                }
                Self::open(path)
            }
        }
    }

    #[cfg(test)]
    pub fn open_memory() -> Result<Store> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Store> {
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        let version = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
            tx.commit()?;
        }
        Ok(Store { conn })
    }

    // ---- accounts ----

    /// Insert the account, or mark an existing one healthy again. Returns its id.
    pub fn upsert_account(&self, provider: &str, email: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO accounts(provider, email) VALUES(?1, ?2)
             ON CONFLICT(provider, email) DO UPDATE SET status='ok', last_error=NULL",
            params![provider, email],
        )?;
        self.conn.query_row("SELECT id FROM accounts WHERE provider=?1 AND email=?2", params![provider, email], |r| r.get(0))
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        let mut st = self.conn.prepare(&format!("SELECT {ACCOUNT_COLS} FROM accounts ORDER BY id"))?;
        let rows = st.query_map([], account_row)?;
        rows.collect()
    }

    pub fn account(&self, id: i64) -> Result<Option<Account>> {
        self.conn.query_row(&format!("SELECT {ACCOUNT_COLS} FROM accounts WHERE id=?1"), params![id], account_row).optional()
    }

    pub fn set_account_status(&self, id: i64, status: &str, error: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE accounts SET status=?2, last_error=?3 WHERE id=?1", params![id, status, error])?;
        Ok(())
    }

    pub fn set_account_label(&self, id: i64, label: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE accounts SET label=?2 WHERE id=?1", params![id, label])?;
        Ok(())
    }

    pub fn set_account_synced(&self, id: i64, at: i64) -> Result<()> {
        self.conn.execute("UPDATE accounts SET last_sync=?2, last_error=NULL WHERE id=?1", params![id, at])?;
        Ok(())
    }

    pub fn set_account_error(&self, id: i64, error: &str) -> Result<()> {
        self.conn.execute("UPDATE accounts SET last_error=?2 WHERE id=?1", params![id, error])?;
        Ok(())
    }

    /// Removes the account with its calendars, events and attendees.
    pub fn delete_account(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM accounts WHERE id=?1", params![id])?;
        Ok(())
    }

    // ---- calendars ----

    /// Merge the provider's calendar list. New calendars are enabled when primary or selected;
    /// existing ones keep their enabled flag and color override. Calendars gone from the
    /// provider are deleted with their events.
    pub fn sync_calendars(&mut self, account_id: i64, remote: &[RemoteCalendar]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for c in remote {
            tx.execute(
                "INSERT INTO calendars(account_id, remote_id, name, provider_color, enabled, is_primary, access_role, time_zone)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
                 ON CONFLICT(account_id, remote_id) DO UPDATE SET
                   name=excluded.name, provider_color=excluded.provider_color,
                   is_primary=excluded.is_primary, access_role=excluded.access_role, time_zone=excluded.time_zone",
                params![account_id, c.remote_id, c.name, c.color, c.primary || c.selected, c.primary, c.access_role, c.time_zone],
            )?;
        }
        let keep: Vec<&str> = remote.iter().map(|c| c.remote_id.as_str()).collect();
        let existing: Vec<(i64, String)> = {
            let mut st = tx.prepare("SELECT id, remote_id FROM calendars WHERE account_id=?1")?;
            let rows = st.query_map(params![account_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<_>>()?
        };
        for (id, remote_id) in existing {
            if !keep.contains(&remote_id.as_str()) {
                tx.execute("DELETE FROM calendars WHERE id=?1", params![id])?;
            }
        }
        tx.commit()
    }

    pub fn calendars(&self) -> Result<Vec<Calendar>> {
        let mut st = self.conn.prepare(
            "SELECT c.id, c.account_id, c.remote_id, c.name, COALESCE(NULLIF(a.label, ''), a.email), c.provider_color, c.color_override, c.enabled, c.sync_token, c.lead_minutes, c.full_at, a.provider
             FROM calendars c JOIN accounts a ON a.id = c.account_id
             ORDER BY a.id, c.is_primary DESC, c.name COLLATE NOCASE",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Calendar {
                id: r.get(0)?,
                account_id: r.get(1)?,
                remote_id: r.get(2)?,
                name: r.get(3)?,
                account_email: r.get(4)?,
                provider_color: r.get(5)?,
                color_override: r.get(6)?,
                enabled: r.get(7)?,
                sync_token: r.get(8)?,
                lead_minutes: r.get::<_, Option<String>>(9)?.map(|s| parse_leads(&s)),
                full_at: r.get(10)?,
                provider: r.get(11)?,
            })
        })?;
        rows.collect()
    }

    /// The enabled calendars of one account.
    pub fn enabled_calendars_of(&self, account_id: i64) -> Result<Vec<Calendar>> {
        Ok(self.calendars()?.into_iter().filter(|c| c.account_id == account_id && c.enabled).collect())
    }

    pub fn set_calendar_enabled(&self, id: i64, enabled: bool) -> Result<()> {
        self.conn.execute("UPDATE calendars SET enabled=?2 WHERE id=?1", params![id, enabled])?;
        Ok(())
    }

    pub fn set_calendar_color(&self, id: i64, color: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE calendars SET color_override=?2 WHERE id=?1", params![id, color])?;
        Ok(())
    }

    /// Set this calendar's own lead times; None goes back to the global ones. An empty list
    /// means no reminders before the start (the final alert still applies).
    pub fn set_calendar_leads(&self, id: i64, leads: Option<&[u32]>) -> Result<()> {
        let text = leads.map(join_leads);
        self.conn.execute("UPDATE calendars SET lead_minutes=?2 WHERE id=?1", params![id, text])?;
        Ok(())
    }

    // ---- events ----

    /// Apply one sync result atomically. `full` replaces every stored event of the calendar, unless
    /// the source has no sync token and sent the same events as last time (Outlook sends the whole
    /// window at every poll): then nothing is written.
    pub fn apply_events(&mut self, calendar_id: i64, full: bool, upserts: &[EventRec], deleted: &[String], token: Option<&str>) -> Result<()> {
        let tx = self.conn.transaction()?;
        // Changes since the last sync leave no number: what is stored is no longer what was hashed.
        let print = (full && token.is_none()).then(|| fingerprint(upserts));
        if print.is_some() && print == tx.query_row("SELECT fingerprint FROM calendars WHERE id=?1", params![calendar_id], |r| r.get(0)).optional()?.flatten() {
            return Ok(());
        }
        if full {
            tx.execute("DELETE FROM events WHERE calendar_id=?1", params![calendar_id])?;
        }
        const DELETE_ONE: &str = "DELETE FROM events WHERE calendar_id=?1 AND remote_id=?2";
        for id in deleted {
            tx.prepare_cached(DELETE_ONE)?.execute(params![calendar_id, id])?;
        }
        for e in upserts {
            tx.prepare_cached(DELETE_ONE)?.execute(params![calendar_id, e.remote_id])?;
            let links = serde_json::to_string(&e.links.iter().map(|l| (&l.kind, &l.url, &l.code)).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into());
            tx.prepare_cached(
                "INSERT INTO events(calendar_id, remote_id, ical_uid, html_link, title, start_ts, end_ts, all_day, start_tz, location,
                   description, status, recurring_id, organizer_email, organizer_self, creator_email, creator_self, my_response,
                   transparency, visibility, event_type, updated, attachments_json, links_json, raw)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25)",
            )?
            .execute(params![
                    calendar_id, e.remote_id, e.ical_uid, e.html_link, e.title, e.start, e.end, e.all_day, e.start_tz, e.location,
                    e.description, e.status, e.recurring_id, e.organizer_email, e.organizer_self, e.creator_email, e.creator_self,
                    e.my_response, e.transparency, e.visibility, e.event_type, e.updated, e.attachments_json, links, e.raw
                ])?;
            let event_id = tx.last_insert_rowid();
            for a in &e.attendees {
                tx.prepare_cached("INSERT INTO attendees(event_id, name, email, response, organizer, is_self, optional, resource) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")?
                    .execute(params![event_id, a.name, a.email, a.response, a.organizer, a.is_self, a.optional, a.resource])?;
            }
        }
        // A full download also stamps the time, so `sync_calendar` knows when the next one is due.
        tx.execute("UPDATE calendars SET sync_token=?2, full_at=CASE WHEN ?3 THEN CAST(strftime('%s','now') AS INTEGER) ELSE full_at END, fingerprint=?4 WHERE id=?1", params![calendar_id, token, full, print])?;
        tx.commit()
    }

    /// Delete events that ended before `before`, then the alert state of events that are gone.
    /// State follows the event, so a multi-day event keeps its dismissed/snooze flags until it ends.
    pub fn prune(&self, before: i64) -> Result<usize> {
        let removed = self.conn.execute("DELETE FROM events WHERE end_ts < ?1", params![before])?;
        self.conn.execute(
            "DELETE FROM alert_state WHERE NOT EXISTS (SELECT 1 FROM events e WHERE e.calendar_id = alert_state.calendar_id AND e.remote_id = alert_state.remote_id)",
            [],
        )?;
        Ok(removed)
    }

    // ---- alert state ----

    pub fn alert_state(&self, calendar_id: i64, remote_id: &str) -> Result<Option<AlertState>> {
        self.conn
            .query_row(
                "SELECT start_ts, dismissed, snoozed_until, postponed_until, fired FROM alert_state WHERE calendar_id=?1 AND remote_id=?2",
                params![calendar_id, remote_id],
                |r| {
                    let fired: String = r.get(4)?;
                    Ok(AlertState {
                        start: r.get(0)?,
                        dismissed: r.get(1)?,
                        snoozed_until: r.get(2)?,
                        postponed_until: r.get(3)?,
                        fired: fired.split(',').filter_map(|s| s.parse().ok()).collect(),
                    })
                },
            )
            .optional()
    }

    pub fn save_alert_state(&self, calendar_id: i64, remote_id: &str, s: &AlertState) -> Result<()> {
        let fired = s.fired.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        self.conn.execute(
            "INSERT INTO alert_state(calendar_id, remote_id, start_ts, dismissed, snoozed_until, postponed_until, fired)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(calendar_id, remote_id) DO UPDATE SET
               start_ts=excluded.start_ts, dismissed=excluded.dismissed, snoozed_until=excluded.snoozed_until,
               postponed_until=excluded.postponed_until, fired=excluded.fired",
            params![calendar_id, remote_id, s.start, s.dismissed, s.snoozed_until, s.postponed_until, fired],
        )?;
        Ok(())
    }

    /// `(start, end, calendar color)` of the events of enabled calendars overlapping [from, to).
    /// Just what the day picker needs: no descriptions, links or guests are read.
    pub fn event_spans(&self, from: i64, to: i64) -> Result<Vec<(i64, i64, String)>> {
        let mut st = self.conn.prepare(
            "SELECT e.start_ts, e.end_ts, COALESCE(c.color_override, c.provider_color)
             FROM events e JOIN calendars c ON c.id = e.calendar_id
             WHERE c.enabled = 1 AND e.status != 'cancelled' /* model::EVENT_CANCELLED */ AND e.start_ts < ?2 AND e.end_ts > ?1",
        )?;
        let rows = st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect::<rusqlite::Result<_>>()
    }

    /// Events of enabled calendars overlapping [from, to), earliest first.
    /// Cancelled events are skipped. `raw` stays empty: it is big, only kept to look into problems.
    pub fn events_between(&self, from: i64, to: i64) -> Result<Vec<StoredEvent>> {
        let mut st = self.conn.prepare_cached(
            "SELECT e.id, e.remote_id, e.ical_uid, e.html_link, e.title, e.start_ts, e.end_ts, e.all_day, e.start_tz, e.location,
                    e.description, e.status, e.recurring_id, e.organizer_email, e.organizer_self, e.creator_email, e.creator_self,
                    e.my_response, e.transparency, e.visibility, e.event_type, e.updated, e.attachments_json, e.links_json, '',
                    c.id, c.name, COALESCE(c.color_override, c.provider_color), COALESCE(NULLIF(a.label, ''), a.email), c.lead_minutes, a.provider
             FROM events e JOIN calendars c ON c.id = e.calendar_id JOIN accounts a ON a.id = c.account_id
             WHERE c.enabled = 1 AND e.status != 'cancelled' /* model::EVENT_CANCELLED */ AND e.start_ts < ?2 AND e.end_ts > ?1
             ORDER BY e.start_ts, e.end_ts, e.title",
        )?;
        let rows = st.query_map(params![from, to], |r| {
            let links_json: String = r.get(23)?;
            let links: Vec<(String, String, Option<String>)> = serde_json::from_str(&links_json).unwrap_or_default();
            Ok((
                r.get::<_, i64>(0)?,
                StoredEvent {
                    event: EventRec {
                        remote_id: r.get(1)?,
                        ical_uid: r.get(2)?,
                        html_link: r.get(3)?,
                        title: r.get(4)?,
                        start: r.get(5)?,
                        end: r.get(6)?,
                        all_day: r.get(7)?,
                        start_tz: r.get(8)?,
                        location: r.get(9)?,
                        description: r.get(10)?,
                        status: r.get(11)?,
                        recurring_id: r.get(12)?,
                        organizer_email: r.get(13)?,
                        organizer_self: r.get(14)?,
                        creator_email: r.get(15)?,
                        creator_self: r.get(16)?,
                        my_response: r.get(17)?,
                        transparency: r.get(18)?,
                        visibility: r.get(19)?,
                        event_type: r.get(20)?,
                        updated: r.get(21)?,
                        attachments_json: r.get(22)?,
                        attendees: Vec::new(),
                        links: links.into_iter().map(|(kind, url, code)| MeetingLink { kind, url, code }).collect(),
                        raw: r.get(24)?,
                    },
                    calendar_id: r.get(25)?,
                    calendar_name: r.get(26)?,
                    calendar_color: r.get(27)?,
                    account_email: r.get(28)?,
                    provider: r.get(30)?,
                    calendar_leads: r.get::<_, Option<String>>(29)?.map(|s| parse_leads(&s)),
                },
            ))
        })?;
        let mut ids = Vec::new();
        let mut out = Vec::new();
        for row in rows {
            let (event_id, ev) = row?;
            ids.push(event_id);
            out.push(ev);
        }
        // One query for everyone, not one per event.
        let mut by_event = self.attendees(&ids)?;
        for (id, ev) in ids.iter().zip(out.iter_mut()) {
            ev.event.attendees = by_event.remove(id).unwrap_or_default();
        }
        Ok(out)
    }

    fn attendees(&self, event_ids: &[i64]) -> Result<std::collections::HashMap<i64, Vec<Attendee>>> {
        let mut map: std::collections::HashMap<i64, Vec<Attendee>> = std::collections::HashMap::new();
        // SQLite caps the number of parameters, so ask in chunks.
        for chunk in event_ids.chunks(500) {
            let marks = vec!["?"; chunk.len()].join(",");
            let mut st = self
                .conn
                .prepare(&format!("SELECT event_id, name, email, response, organizer, is_self, optional, resource FROM attendees WHERE event_id IN ({marks}) ORDER BY rowid"))?;
            let rows = st.query_map(rusqlite::params_from_iter(chunk), |r| {
                Ok((r.get::<_, i64>(0)?, Attendee { name: r.get(1)?, email: r.get(2)?, response: r.get(3)?, organizer: r.get(4)?, is_self: r.get(5)?, optional: r.get(6)?, resource: r.get(7)? }))
            })?;
            for row in rows {
                let (id, a) = row?;
                map.entry(id).or_default().push(a);
            }
        }
        Ok(map)
    }

    #[cfg(test)]
    fn count(&self, table: &str) -> i64 {
        self.conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).optional().unwrap().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(id: &str, primary: bool, selected: bool) -> RemoteCalendar {
        RemoteCalendar {
            remote_id: id.into(),
            name: id.into(),
            color: "#112233".into(),
            primary,
            selected,
            access_role: "owner".into(),
            time_zone: "Europe/Rome".into(),
        }
    }

    fn event(id: &str, start: i64, end: i64) -> EventRec {
        EventRec {
            remote_id: id.into(),
            title: format!("ev {id}"),
            start,
            end,
            status: "confirmed".into(),
            attendees: vec![Attendee { email: "a@x.com".into(), ..Default::default() }],
            links: vec![MeetingLink { kind: "Meet".into(), url: "https://meet.google.com/x".into(), code: None }],
            ..Default::default()
        }
    }

    fn setup() -> (Store, i64, i64) {
        let mut s = Store::open_memory().unwrap();
        let acc = s.upsert_account("google", "me@x.com").unwrap();
        s.sync_calendars(acc, &[remote("main", true, true), remote("other", false, false)]).unwrap();
        let cal = s.calendars().unwrap().into_iter().find(|c| c.remote_id == "main").unwrap().id;
        (s, acc, cal)
    }

    #[test]
    fn a_labelled_account_shows_its_label_not_its_id() {
        let mut s = Store::open_memory().unwrap();
        let acc = s.upsert_account("ics", "ics-abc123").unwrap();
        s.set_account_label(acc, Some("Team Rome")).unwrap();
        s.sync_calendars(
            acc,
            &[RemoteCalendar { remote_id: "feed".into(), name: "Team Rome".into(), color: "#000000".into(), primary: true, selected: true, access_role: "reader".into(), time_zone: "UTC".into() }],
        )
        .unwrap();
        assert_eq!(s.calendars().unwrap()[0].account_email, "Team Rome");
        assert_eq!(s.account(acc).unwrap().unwrap().title(), "Team Rome");
        s.set_account_label(acc, None).unwrap();
        assert_eq!(s.calendars().unwrap()[0].account_email, "ics-abc123");
    }

    #[test]
    fn calendar_color_column_is_renamed_keeping_the_data() {
        let conn = Connection::open_in_memory().unwrap();
        let rename = MIGRATIONS.iter().position(|m| m.contains("RENAME COLUMN google_color")).unwrap();
        for (i, sql) in MIGRATIONS.iter().enumerate().take(rename) {
            conn.execute_batch(sql).unwrap();
            conn.execute_batch(&format!("PRAGMA user_version = {}", i + 1)).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO accounts(provider, email) VALUES('google', 'me@x.com');
             INSERT INTO calendars(account_id, remote_id, name, google_color, enabled, is_primary, access_role, time_zone)
             VALUES(1, 'main', 'Main', '#123456', 1, 1, 'owner', 'UTC');",
        )
        .unwrap();
        let s = Store::init(conn).unwrap();
        assert_eq!(s.calendars().unwrap()[0].provider_color, "#123456");
    }

    #[test]
    fn damaged_database_is_set_aside_and_replaced() {
        let dir = std::env::temp_dir().join(format!("outatime-db-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("outatime.db");
        std::fs::write(&path, b"this is not a sqlite database, not even close, just text that is long enough to look like a header").unwrap();
        let s = Store::open_or_recover(&path).expect("recovers");
        assert!(s.calendars().unwrap().is_empty());
        let kept = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).any(|e| e.file_name().to_string_lossy().contains(".bad-"));
        assert!(kept, "the damaged file is kept");
        drop(s);
        // A healthy file is opened as it is.
        let s = Store::open_or_recover(&path).unwrap();
        s.upsert_account("google", "a@b.c").unwrap();
        drop(s);
        assert_eq!(Store::open_or_recover(&path).unwrap().accounts().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn calendar_lead_times_reach_events_and_survive_sync() {
        let (mut s, acc, cal) = setup();
        s.apply_events(cal, true, &[event("e1", 1000, 2000)], &[], None).unwrap();
        let leads = |s: &Store| s.events_between(0, 5000).unwrap()[0].calendar_leads.clone();
        assert_eq!(leads(&s), None, "no own lead times by default");
        s.set_calendar_leads(cal, Some(&[5, 1])).unwrap();
        assert_eq!(leads(&s), Some(vec![5, 1]));
        s.sync_calendars(acc, &[remote("main", true, true)]).unwrap();
        assert_eq!(s.calendars().unwrap()[0].lead_minutes, Some(vec![5, 1]), "sync keeps them");
        s.set_calendar_leads(cal, Some(&[])).unwrap();
        assert_eq!(leads(&s), Some(vec![]), "empty list = no reminders");
        s.set_calendar_leads(cal, None).unwrap();
        assert_eq!(leads(&s), None);
    }

    #[test]
    fn event_spans_match_events_between_and_follow_color_and_enabled() {
        let (mut s, _acc, cal) = setup();
        s.apply_events(cal, true, &[event("e1", 1000, 2000), event("e2", 3000, 4000)], &[], None).unwrap();
        let spans = |s: &Store, from, to| -> Vec<(i64, i64)> {
            let mut v: Vec<_> = s.event_spans(from, to).unwrap().into_iter().map(|(a, b, _)| (a, b)).collect();
            v.sort();
            v
        };
        let full: Vec<(i64, i64)> = s.events_between(0, 5000).unwrap().iter().map(|e| (e.event.start, e.event.end)).collect();
        assert_eq!(spans(&s, 0, 5000), full, "same events as the full query");
        assert_eq!(spans(&s, 1500, 3500), [(1000, 2000), (3000, 4000)], "overlap at either edge counts");
        assert!(spans(&s, 2000, 3000).is_empty(), "the span between is empty");
        s.set_calendar_color(cal, Some("#abcdef")).unwrap();
        assert_eq!(s.event_spans(0, 5000).unwrap()[0].2, "#abcdef", "the color override wins");
        s.set_calendar_enabled(cal, false).unwrap();
        assert!(s.event_spans(0, 5000).unwrap().is_empty(), "a disabled calendar adds none");
    }

    #[test]
    fn lead_list_text_roundtrip() {
        assert_eq!(parse_leads("10, 5,x,1"), [10, 5, 1]);
        assert_eq!(parse_leads(""), Vec::<u32>::new());
        assert_eq!(join_leads(&[10, 5]), "10,5");
    }
    #[test]
    fn calendar_defaults_and_merge_keep_user_choices() {
        let (mut s, acc, cal) = setup();
        let cals = s.calendars().unwrap();
        assert!(cals.iter().find(|c| c.remote_id == "main").unwrap().enabled);
        assert!(!cals.iter().find(|c| c.remote_id == "other").unwrap().enabled);
        s.set_calendar_enabled(cal, false).unwrap();
        s.set_calendar_color(cal, Some("#abcdef")).unwrap();
        let mut renamed = remote("main", true, true);
        renamed.name = "Renamed".into();
        s.sync_calendars(acc, &[renamed]).unwrap();
        let cals = s.calendars().unwrap();
        assert_eq!(cals.len(), 1, "calendar missing upstream is removed");
        assert_eq!(cals[0].name, "Renamed");
        assert!(!cals[0].enabled);
        assert_eq!(cals[0].color(), "#abcdef");
    }

    #[test]
    fn upsert_delete_and_read_back() {
        let (mut s, _, cal) = setup();
        s.apply_events(cal, true, &[event("a", 100, 200), event("b", 300, 400)], &[], Some("tok1")).unwrap();
        let mut changed = event("a", 150, 250);
        changed.title = "moved".into();
        s.apply_events(cal, false, &[changed], &["b".into()], Some("tok2")).unwrap();
        let evs = s.events_between(0, 1000).unwrap();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].event.title, "moved");
        assert_eq!(evs[0].event.start, 150);
        assert_eq!(evs[0].event.attendees.len(), 1);
        assert_eq!(evs[0].event.links[0].kind, "Meet");
        assert_eq!(s.calendars().unwrap().iter().find(|c| c.id == cal).unwrap().sync_token.as_deref(), Some("tok2"));
        assert_eq!(s.count("attendees"), 1, "old attendee rows are replaced, not accumulated");
    }

    #[test]
    fn the_same_full_download_is_not_written_again() {
        let (mut s, _, cal) = setup();
        let count = |s: &Store, filter: &str| -> i64 { s.conn.query_row(&format!("SELECT COUNT(*) FROM events WHERE {filter}"), [], |r| r.get(0)).unwrap() };
        let (a, b) = (event("a", 100, 200), event("b", 300, 400));
        s.apply_events(cal, true, &[a.clone(), b.clone()], &[], None).unwrap();
        // A row that is written again loses this mark.
        s.conn.execute("UPDATE events SET raw = 'mark'", []).unwrap();
        let tagged = EventRec { raw: "another version tag".into(), ..a.clone() };
        s.apply_events(cal, true, &[b.clone(), tagged], &[], None).unwrap();
        assert_eq!(count(&s, "raw = 'mark'"), 2, "same events in another order: nothing written");

        let guest = crate::model::Attendee { email: "x@x.com".into(), response: "accepted".into(), ..Default::default() };
        let answered = EventRec { attendees: vec![guest], ..a.clone() };
        s.apply_events(cal, true, &[answered, b.clone()], &[], None).unwrap();
        assert_eq!((count(&s, "raw = 'mark'"), count(&s, "1")), (0, 2), "a guest answered: written");

        s.apply_events(cal, true, std::slice::from_ref(&b), &[], None).unwrap();
        assert_eq!(count(&s, "1"), 1, "an event that is gone is removed");

        // After a partial change the stored events are not the hashed ones any more.
        s.apply_events(cal, false, &[a], &[], None).unwrap();
        s.apply_events(cal, true, &[b], &[], None).unwrap();
        assert_eq!(count(&s, "1"), 1);
    }

    #[test]
    fn full_sync_replaces_and_window_query_filters() {
        let (mut s, _, cal) = setup();
        s.apply_events(cal, true, &[event("a", 100, 200)], &[], None).unwrap();
        s.apply_events(cal, true, &[event("b", 500, 600)], &[], None).unwrap();
        assert_eq!(s.events_between(0, 1000).unwrap().len(), 1);
        assert!(s.events_between(0, 500).unwrap().is_empty(), "start is exclusive upper bound");
        assert!(s.events_between(600, 900).unwrap().is_empty(), "end is exclusive lower bound");
        assert_eq!(s.events_between(550, 900).unwrap().len(), 1, "overlap counts");
    }

    #[test]
    fn disabled_and_cancelled_are_hidden_and_remove_cascades() {
        let (mut s, acc, cal) = setup();
        let mut cancelled = event("c", 100, 200);
        cancelled.status = "cancelled".into();
        s.apply_events(cal, true, &[event("a", 100, 200), cancelled], &[], None).unwrap();
        assert_eq!(s.events_between(0, 1000).unwrap().len(), 1);
        s.set_calendar_enabled(cal, false).unwrap();
        assert!(s.events_between(0, 1000).unwrap().is_empty());
        s.delete_account(acc).unwrap();
        assert_eq!((s.count("calendars"), s.count("events"), s.count("attendees")), (0, 0, 0));
    }

    #[test]
    fn alert_state_roundtrip_and_cascade() {
        let (mut s, acc, cal) = setup();
        assert_eq!(s.alert_state(cal, "a").unwrap(), None);
        let st = AlertState { start: 500, dismissed: true, snoozed_until: Some(400), postponed_until: None, fired: vec![100, 200] };
        s.save_alert_state(cal, "a", &st).unwrap();
        assert_eq!(s.alert_state(cal, "a").unwrap(), Some(st));
        let upd = AlertState::fresh(900);
        s.save_alert_state(cal, "a", &upd).unwrap();
        assert_eq!(s.alert_state(cal, "a").unwrap(), Some(upd));
        s.apply_events(cal, true, &[], &[], None).unwrap();
        s.prune(1000).unwrap();
        assert_eq!(s.count("alert_state"), 0, "old state is pruned");
        s.save_alert_state(cal, "b", &AlertState::fresh(5000)).unwrap();
        s.delete_account(acc).unwrap();
        assert_eq!(s.count("alert_state"), 0, "removed with the account");
    }

    #[test]
    fn prune_and_account_status() {
        let (mut s, acc, cal) = setup();
        s.apply_events(cal, true, &[event("old", 10, 20), event("new", 500, 600)], &[], None).unwrap();
        let state = AlertState { dismissed: true, ..AlertState::fresh(10) };
        s.save_alert_state(cal, "old", &state).unwrap();
        s.save_alert_state(cal, "new", &AlertState { dismissed: true, ..AlertState::fresh(500) }).unwrap();
        // A long event that started before the cut but has not ended keeps its state.
        s.apply_events(cal, false, &[event("long", 0, 900)], &[], None).unwrap();
        s.save_alert_state(cal, "long", &AlertState { dismissed: true, ..AlertState::fresh(0) }).unwrap();
        assert_eq!(s.prune(100).unwrap(), 1);
        assert!(s.alert_state(cal, "old").unwrap().is_none(), "state of a removed event goes");
        assert!(s.alert_state(cal, "new").unwrap().is_some());
        assert!(s.alert_state(cal, "long").unwrap().is_some(), "still running: state stays");
        s.set_account_status(acc, STATUS_REAUTH, Some("invalid_grant")).unwrap();
        assert_eq!(s.account(acc).unwrap().unwrap().status, "reauth");
        assert_eq!(s.upsert_account("google", "me@x.com").unwrap(), acc);
        assert_eq!(s.account(acc).unwrap().unwrap().status, "ok", "signing in again clears reauth");
    }
}
