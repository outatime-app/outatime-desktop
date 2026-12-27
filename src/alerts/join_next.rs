//! The "join the next meeting" shortcut: which meeting it opens, and the note when there is none.

use std::time::Duration;

use slint::ComponentHandle;

use super::scheduler::{self, Params};
use super::toast::Countdown;
use crate::model::{StoredEvent, EVENT_CANCELLED};
use crate::ui::{JoinToast, Theme};
use crate::{platform, ui::tray};

/// A meeting this close to its start counts as joined when opened.
const SOON_SECS: i64 = 10 * 60;

const SHOW_FOR: Duration = Duration::from_secs(6);

/// Whether opening a meeting that starts at `start` means joining it, so that it stops alerting.
/// Opening one hours ahead (or by mistake) must keep its alerts.
pub fn counts_as_joined(start: i64, now: i64) -> bool {
    start - now <= SOON_SECS
}

/// The meeting to open at `now`: the one running (the latest started), else the next one that
/// starts before `day_end` or within `SOON_SECS` (just after midnight). Only meetings with a
/// link that the user's filters let through; all-day events never.
pub fn pick<'a>(events: &'a [StoredEvent], now: i64, day_end: i64, p: &Params) -> Option<&'a StoredEvent> {
    let usable = || {
        events.iter().filter(|e| {
            let ev = &e.event;
            !ev.links.is_empty() && !ev.all_day && ev.end > now && ev.status != EVENT_CANCELLED && !scheduler::is_filtered(ev, p)
        })
    };
    let next = usable().filter(|e| e.event.start > now).min_by_key(|e| e.event.start);
    let running = usable().filter(|e| e.event.start <= now).max_by_key(|e| e.event.start);
    running.or(next.filter(|n| n.event.start < day_end || counts_as_joined(n.event.start, now)))
}

/// The "no meeting" note, created the first time it is needed.
pub struct Note {
    toast: JoinToast,
    countdown: Countdown,
}

impl Note {
    pub fn new() -> Option<Note> {
        let toast = JoinToast::new().map_err(|e| tracing::error!("cannot create the join note: {e}")).ok()?;
        let weak = toast.as_weak();
        toast.on_dismiss(move || {
            if let Some(t) = weak.upgrade() {
                let _ = t.hide();
            }
        });
        Some(Note { toast, countdown: Countdown::new(SHOW_FOR) })
    }

    pub fn show(&self, theme_mode: i32) {
        self.toast.global::<Theme>().set_mode(theme_mode);
        if !self.toast.window().is_visible() {
            platform::show_toast(self.toast.window(), tray::last_rect());
        }
        self.countdown.start(&self.toast, JoinToast::set_progress);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{EventRec, MeetingLink};

    const NOW: i64 = 100_000;
    const DAY_END: i64 = NOW + 36_000;

    fn meeting(id: &str, start: i64, end: i64) -> StoredEvent {
        let link = MeetingLink { kind: "Meet".into(), url: "https://meet.google.com/x".into(), code: None };
        StoredEvent {
            event: EventRec { remote_id: id.into(), start, end, status: "confirmed".into(), links: vec![link], ..Default::default() },
            calendar_id: 1,
            calendar_name: "Work".into(),
            calendar_color: "#336699".into(),
            account_email: "a@example.com".into(),
            provider: "google".into(),
            calendar_leads: None,
        }
    }

    fn picked(events: &[StoredEvent]) -> Option<&str> {
        let p = crate::alerts::params(&crate::config::Config::default());
        pick(events, NOW, DAY_END, &p).map(|e| e.event.remote_id.as_str())
    }

    #[test]
    fn the_running_meeting_wins_over_a_later_one() {
        let e = [meeting("run", NOW - 600, NOW + 600), meeting("later", NOW + 3600, NOW + 5400)];
        assert_eq!(picked(&e), Some("run"));
    }

    #[test]
    fn a_running_meeting_can_be_rejoined_just_before_the_next_one() {
        let e = [meeting("run", NOW - 3000, NOW + 600), meeting("soon", NOW + 60, NOW + 5400)];
        assert_eq!(picked(&e), Some("run"));
    }

    #[test]
    fn a_meeting_just_past_the_end_of_the_day_is_found_when_close() {
        let e = [meeting("midnight", NOW + 300, NOW + 900)];
        let p = crate::alerts::params(&crate::config::Config::default());
        assert!(pick(&e, NOW, NOW + 60, &p).is_some());
    }

    #[test]
    fn only_a_running_or_imminent_meeting_counts_as_joined() {
        assert!(counts_as_joined(NOW - 3600, NOW));
        assert!(counts_as_joined(NOW + SOON_SECS, NOW));
        assert!(!counts_as_joined(NOW + SOON_SECS + 1, NOW));
        assert!(!counts_as_joined(NOW + 8 * 3600, NOW));
    }

    #[test]
    fn of_two_running_meetings_the_latest_started_wins() {
        let e = [meeting("long", NOW - 7200, NOW + 7200), meeting("call", NOW - 60, NOW + 600)];
        assert_eq!(picked(&e), Some("call"));
    }

    #[test]
    fn otherwise_the_next_one_today_but_not_another_day() {
        assert_eq!(picked(&[meeting("next", NOW + 7200, NOW + 9000)]), Some("next"));
        assert_eq!(picked(&[meeting("tomorrow", DAY_END + 3600, DAY_END + 7200)]), None);
    }

    #[test]
    fn ended_linkless_and_all_day_events_are_ignored() {
        let mut no_link = meeting("nolink", NOW - 60, NOW + 600);
        no_link.event.links.clear();
        let mut all_day = meeting("allday", NOW - 60, NOW + 600);
        all_day.event.all_day = true;
        assert_eq!(picked(&[meeting("over", NOW - 600, NOW), no_link, all_day]), None);
    }
}
