//! What the user did about an event that has started, so the tray icon can stop shouting about it.
//! Kept in memory only: it matters while the event runs, and a restart can forget it.

use std::sync::Mutex;

use crate::model::StoredEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Joined the meeting: the tray shows that it is in progress.
    Joined,
    /// Closed or dismissed: the tray moves on to the next event.
    Handled,
}

/// (calendar, event, start, end, what was done)
type Entry = (i64, String, i64, i64, Outcome);

static LOG: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

/// Note what was done about `e`. Joining is never downgraded by a later close.
pub fn record(e: &StoredEvent, outcome: Outcome) {
    let now = jiff::Timestamp::now().as_second();
    let mut log = LOG.lock().unwrap_or_else(|p| p.into_inner());
    log.retain(|x| x.3 > now);
    match log.iter_mut().find(|x| x.0 == e.calendar_id && x.1 == e.event.remote_id && x.2 == e.event.start) {
        Some(x) => x.4 = if x.4 == Outcome::Joined { Outcome::Joined } else { outcome },
        None => log.push((e.calendar_id, e.event.remote_id.clone(), e.event.start, e.event.end, outcome)),
    }
    drop(log);
    crate::ui::tray::request_refresh();
}

pub fn outcome(e: &StoredEvent) -> Option<Outcome> {
    let log = LOG.lock().unwrap_or_else(|p| p.into_inner());
    log.iter().find(|x| x.0 == e.calendar_id && x.1 == e.event.remote_id && x.2 == e.event.start).map(|x| x.4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EventRec;

    // A calendar id of its own: the log is shared by every test in the process.
    fn ev(id: &str) -> StoredEvent {
        let event = EventRec { remote_id: id.into(), start: 1000, end: i64::MAX, ..Default::default() };
        StoredEvent { event, calendar_id: 9_001, calendar_name: String::new(), calendar_color: String::new(), account_email: String::new(), provider: String::new(), calendar_leads: None }
    }

    #[test]
    fn an_event_nobody_touched_has_no_outcome() {
        assert_eq!(outcome(&ev("untouched")), None);
    }

    #[test]
    fn close_and_dismiss_are_handled_join_is_joined() {
        record(&ev("a"), Outcome::Handled);
        record(&ev("b"), Outcome::Joined);
        assert_eq!((outcome(&ev("a")), outcome(&ev("b"))), (Some(Outcome::Handled), Some(Outcome::Joined)));
    }

    #[test]
    fn closing_after_joining_does_not_undo_the_join() {
        record(&ev("c"), Outcome::Joined);
        record(&ev("c"), Outcome::Handled);
        assert_eq!(outcome(&ev("c")), Some(Outcome::Joined));
    }

    #[test]
    fn joining_after_closing_counts_as_joined() {
        record(&ev("d"), Outcome::Handled);
        record(&ev("d"), Outcome::Joined);
        assert_eq!(outcome(&ev("d")), Some(Outcome::Joined));
    }

    #[test]
    fn a_moved_event_is_a_new_one() {
        record(&ev("e"), Outcome::Handled);
        let mut moved = ev("e");
        moved.event.start = 5000;
        assert_eq!(outcome(&moved), None);
    }
}
