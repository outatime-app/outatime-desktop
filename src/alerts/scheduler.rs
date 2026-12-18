//! Decides when an alert is due. Pure functions: no clock, no database, no UI.

use jiff::tz::TimeZone;
use jiff::Timestamp;

use crate::model::{AlertState, EventRec};
use crate::alerts::quiet::Quiet;

/// An alert whose time was missed (app closed, PC asleep) still shows if the event started
/// no more than this long ago.
pub const CATCHUP_SECS: i64 = 300;

#[derive(Debug, Clone)]
pub struct Params {
    pub leads_minutes: Vec<u32>,
    /// 0 = no final alert.
    pub final_secs: u32,
    pub quiet: Quiet,
    pub only_with_link: bool,
    pub skip_all_day: bool,
    pub skip_declined: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Lead,
    Final,
    Snooze,
    Postpone,
}

/// An alert that must be shown now.
#[derive(Debug, Clone, PartialEq)]
pub struct Fire {
    pub trigger: Trigger,
    /// Alert times covered by this alert; mark them as shown.
    pub consumed: Vec<i64>,
    pub clear_snooze: bool,
    pub clear_postpone: bool,
}

fn local_naive(ts: i64) -> jiff::civil::DateTime {
    Timestamp::from_second(ts).map(|t| t.to_zoned_datetime(TimeZone::system()).datetime()).unwrap_or_else(|_| jiff::civil::date(1970, 1, 1).at(0, 0, 0, 0))
}

/// Events the user's filters rule out: they never alert (and the tray does not count down to them).
pub fn is_filtered(ev: &EventRec, p: &Params) -> bool {
    (ev.all_day && p.skip_all_day) || (ev.my_response == "declined" && p.skip_declined) || (p.only_with_link && ev.links.is_empty())
}

/// Is an alert due for this event at `now`? Several due alerts collapse into one (the final
/// alert wins, then postpone, snooze, and the latest lead).
pub fn evaluate(ev: &EventRec, state: &AlertState, now: i64, p: &Params) -> Option<Fire> {
    if is_filtered(ev, p) || ev.status == crate::model::EVENT_CANCELLED || now >= ev.end {
        return None;
    }
    let state = if state.start == ev.start { state.clone() } else { AlertState::fresh(ev.start) };
    if state.dismissed || p.quiet.is_muted(local_naive(now)) {
        return None;
    }

    let mut consumed = Vec::new();
    let mut trigger: Option<Trigger> = None;
    let mut bump = |t: Trigger| {
        let rank = |t: Trigger| match t {
            Trigger::Final => 3,
            Trigger::Postpone => 2,
            Trigger::Snooze => 1,
            Trigger::Lead => 0,
        };
        if trigger.is_none_or(|cur| rank(t) > rank(cur)) {
            trigger = Some(t);
        }
    };

    if now <= ev.start + CATCHUP_SECS {
        for &l in &p.leads_minutes {
            let t = ev.start - i64::from(l) * 60;
            if t <= now && !state.fired.contains(&t) {
                consumed.push(t);
                bump(Trigger::Lead);
            }
        }
        if p.final_secs > 0 {
            let t = ev.start - i64::from(p.final_secs);
            if t <= now && !state.fired.contains(&t) {
                consumed.push(t);
                bump(Trigger::Final);
            }
        }
    }
    let clear_snooze = state.snoozed_until.is_some_and(|u| u <= now);
    if clear_snooze {
        bump(Trigger::Snooze);
    }
    let clear_postpone = state.postponed_until.is_some_and(|u| u <= now);
    if clear_postpone {
        bump(Trigger::Postpone);
    }

    trigger.map(|trigger| Fire { trigger, consumed, clear_snooze, clear_postpone })
}

/// Record that `fire` was shown.
pub fn apply_fire(state: &mut AlertState, ev: &EventRec, fire: &Fire) {
    if state.start != ev.start {
        *state = AlertState::fresh(ev.start);
    }
    state.fired.extend(&fire.consumed);
    if fire.clear_snooze {
        state.snoozed_until = None;
    }
    if fire.clear_postpone {
        state.postponed_until = None;
    }
}

/// Postpone `ev` until `at`. Reminders (leads and the final alert) that would have fired before
/// `at` are skipped, so the popup comes back when the user asked and not earlier.
pub fn postpone(state: &mut AlertState, ev: &EventRec, now: i64, at: i64, p: &Params) {
    if state.start != ev.start {
        *state = AlertState::fresh(ev.start);
    }
    state.postponed_until = Some(at);
    let leads = p.leads_minutes.iter().map(|&l| ev.start - i64::from(l) * 60);
    let last = (p.final_secs > 0).then_some(ev.start - i64::from(p.final_secs));
    for t in leads.chain(last) {
        if t > now && t <= at && !state.fired.contains(&t) {
            state.fired.push(t);
        }
    }
}

/// Seconds until a snooze should end, or None when there is no room for one: it never goes past
/// the final alert, and under 30 s it is not worth offering.
pub fn snooze_secs(start: i64, now: i64, snooze_minutes: u32, final_secs: u32) -> Option<i64> {
    let room = start - i64::from(final_secs) - now;
    let s = (i64::from(snooze_minutes) * 60).min(room);
    (s >= 30).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 1_000_000;

    fn ev() -> EventRec {
        EventRec { remote_id: "e".into(), title: "Meeting".into(), start: START, end: START + 1800, status: "confirmed".into(), ..Default::default() }
    }

    fn params() -> Params {
        let mut quiet = Quiet::from_config(&crate::config::Config::default());
        quiet.enabled = false;
        Params { leads_minutes: vec![10], final_secs: 30, quiet, only_with_link: false, skip_all_day: true, skip_declined: true }
    }

    fn st() -> AlertState {
        AlertState::fresh(START)
    }

    #[test]
    fn nothing_before_the_first_alert_time() {
        assert_eq!(evaluate(&ev(), &st(), START - 601, &params()), None);
    }

    #[test]
    fn lead_alert_fires_once() {
        let mut s = st();
        let f = evaluate(&ev(), &s, START - 600, &params()).unwrap();
        assert_eq!(f.trigger, Trigger::Lead);
        assert_eq!(f.consumed, [START - 600]);
        apply_fire(&mut s, &ev(), &f);
        assert_eq!(evaluate(&ev(), &s, START - 500, &params()), None);
    }

    #[test]
    fn final_alert_fires_even_after_a_close() {
        let mut s = st();
        let f = evaluate(&ev(), &s, START - 600, &params()).unwrap();
        apply_fire(&mut s, &ev(), &f);
        // user pressed Close: nothing stored. The final alert still comes.
        let f = evaluate(&ev(), &s, START - 30, &params()).unwrap();
        assert_eq!(f.trigger, Trigger::Final);
    }

    #[test]
    fn dismissed_never_fires() {
        let mut s = st();
        s.dismissed = true;
        assert_eq!(evaluate(&ev(), &s, START - 30, &params()), None);
        assert_eq!(evaluate(&ev(), &s, START, &params()), None);
    }

    #[test]
    fn final_off_means_no_final_alert() {
        let mut p = params();
        p.final_secs = 0;
        let mut s = st();
        s.fired.push(START - 600);
        assert_eq!(evaluate(&ev(), &s, START - 10, &p), None);
    }

    #[test]
    fn late_discovery_collapses_into_the_final_alert() {
        // App opened 20 s before the start: lead and final are both overdue.
        let f = evaluate(&ev(), &st(), START - 20, &params()).unwrap();
        assert_eq!(f.trigger, Trigger::Final);
        assert_eq!(f.consumed.len(), 2);
    }

    #[test]
    fn catch_up_window() {
        assert!(evaluate(&ev(), &st(), START + 299, &params()).is_some());
        assert_eq!(evaluate(&ev(), &st(), START + 301, &params()), None, "started long ago: stay silent");
        assert_eq!(evaluate(&ev(), &st(), START + 1800, &params()), None, "ended");
    }

    #[test]
    fn snooze_and_postpone_fire_when_their_time_comes() {
        let mut s = st();
        s.fired = vec![START - 600];
        s.snoozed_until = Some(START - 400);
        assert_eq!(evaluate(&ev(), &s, START - 401, &params()), None);
        let f = evaluate(&ev(), &s, START - 400, &params()).unwrap();
        assert_eq!((f.trigger, f.clear_snooze), (Trigger::Snooze, true));

        let mut s = st();
        s.fired = vec![START - 600, START - 30];
        s.postponed_until = Some(START + 300);
        let f = evaluate(&ev(), &s, START + 300, &params()).unwrap();
        assert_eq!((f.trigger, f.clear_postpone), (Trigger::Postpone, true));
        let mut s2 = s.clone();
        apply_fire(&mut s2, &ev(), &f);
        assert_eq!(evaluate(&ev(), &s2, START + 301, &params()), None);
    }

    #[test]
    fn muted_alerts_wait_and_show_when_quiet_ends() {
        let mut p = params();
        p.quiet.enabled = true;
        p.quiet.from = 0;
        p.quiet.to = 24 * 60 - 1; // muted almost all day
        assert_eq!(evaluate(&ev(), &st(), START - 600, &p), None);
        // Quiet over (rule disabled) while the event is still ahead: the overdue alert shows.
        p.quiet.enabled = false;
        assert!(evaluate(&ev(), &st(), START - 200, &p).is_some());
    }

    #[test]
    fn declined_all_day_and_cancelled_are_skipped() {
        let mut e = ev();
        e.my_response = "declined".into();
        assert_eq!(evaluate(&e, &st(), START - 30, &params()), None);
        let mut e = ev();
        e.all_day = true;
        assert_eq!(evaluate(&e, &st(), START - 30, &params()), None);
        let mut e = ev();
        e.status = "cancelled".into();
        assert_eq!(evaluate(&e, &st(), START - 30, &params()), None);
    }

    #[test]
    fn moved_event_resets_old_state() {
        let mut s = st();
        s.dismissed = true;
        s.fired = vec![START - 600];
        let mut moved = ev();
        moved.start = START + 3600;
        moved.end = START + 5400;
        let f = evaluate(&moved, &s, START + 3000, &params()).unwrap();
        assert_eq!(f.trigger, Trigger::Lead);
    }

    #[test]
    fn snooze_never_passes_the_final_alert() {
        assert_eq!(snooze_secs(START, START - 600, 2, 30), Some(120));
        assert_eq!(snooze_secs(START, START - 100, 2, 30), Some(70));
        assert_eq!(snooze_secs(START, START - 50, 2, 30), None, "only 20 s of room");
        assert_eq!(snooze_secs(START, START - 600, 10, 0), Some(600));
    }

    #[test]
    fn postpone_past_the_start_skips_final_and_comes_back_on_time() {
        let (ev, p) = (ev(), params());
        let now = START - 240;
        let mut s = AlertState::fresh(START);
        s.fired.push(START - 600); // the 10 min reminder is what the user just saw
        postpone(&mut s, &ev, now, now + 600, &p);
        assert_eq!(s.postponed_until, Some(now + 600));
        assert!(evaluate(&ev, &s, START - 30, &p).is_none(), "final alert skipped");
        assert!(evaluate(&ev, &s, now + 599, &p).is_none());
        let f = evaluate(&ev, &s, now + 600, &p).expect("comes back");
        assert_eq!(f.trigger, Trigger::Postpone);
    }

    #[test]
    fn short_postpone_keeps_the_final_alert() {
        let (ev, p) = (ev(), params());
        let now = START - 240;
        let mut s = AlertState::fresh(START);
        s.fired.push(START - 600); // the 10 min reminder is what the user just saw
        postpone(&mut s, &ev, now, now + 120, &p);
        let f = evaluate(&ev, &s, START - 30, &p).expect("final still fires");
        assert_eq!(f.trigger, Trigger::Final);
    }

    #[test]
    fn filters_are_switchable() {
        let mut declined = ev();
        declined.my_response = "declined".into();
        let mut p = params();
        assert!(evaluate(&declined, &st(), START - 600, &p).is_none());
        p.skip_declined = false;
        assert!(evaluate(&declined, &st(), START - 600, &p).is_some());

        let mut all_day = ev();
        all_day.all_day = true;
        let mut p = params();
        assert!(evaluate(&all_day, &st(), START - 600, &p).is_none());
        p.skip_all_day = false;
        assert!(evaluate(&all_day, &st(), START - 600, &p).is_some());
    }

    #[test]
    fn only_with_link_skips_events_without_one() {
        let mut p = params();
        p.only_with_link = true;
        let mut e = ev();
        assert!(e.links.is_empty());
        assert!(evaluate(&e, &st(), START - 600, &p).is_none());
        e.links.push(crate::model::MeetingLink { kind: "Meet".into(), url: "https://meet.google.com/abc".into(), code: None });
        assert!(evaluate(&e, &st(), START - 600, &p).is_some());
    }

    /// Run the way the app does: evaluate, record the fire, repeat.
    fn step(s: &mut AlertState, now: i64) -> Option<Trigger> {
        let (ev, p) = (ev(), params());
        let fire = evaluate(&ev, s, now, &p)?;
        apply_fire(s, &ev, &fire);
        Some(fire.trigger)
    }

    #[test]
    fn waking_just_before_start_shows_one_alert_not_several() {
        // The PC slept through the 10 min reminder and the final alert time is not here yet.
        let mut s = st();
        assert_eq!(step(&mut s, START - 20), Some(Trigger::Final), "final wins over the missed lead");
        assert_eq!(step(&mut s, START - 19), None, "and nothing repeats");
        assert_eq!(step(&mut s, START + 60), None);
    }

    #[test]
    fn waking_a_few_minutes_after_start_still_alerts_once() {
        let mut s = st();
        assert!(step(&mut s, START + 240).is_some());
        assert_eq!(step(&mut s, START + 245), None);
    }

    #[test]
    fn waking_long_after_start_is_silent() {
        let mut s = st();
        assert_eq!(step(&mut s, START + CATCHUP_SECS + 1), None, "missed meeting, too late for a reminder");
        assert_eq!(step(&mut s, START + 1800), None, "event over");
    }

    #[test]
    fn clock_going_backwards_does_not_repeat_alerts() {
        let mut s = st();
        assert!(step(&mut s, START - 590).is_some());
        assert_eq!(step(&mut s, START - 3600), None, "clock set back an hour");
        assert_eq!(step(&mut s, START - 590), None, "same moment again, already shown");
    }

    #[test]
    fn moved_event_gets_fresh_alerts() {
        let mut s = st();
        assert!(step(&mut s, START - 590).is_some());
        let mut moved = ev();
        moved.start += 3600;
        moved.end += 3600;
        let p = params();
        assert!(evaluate(&moved, &s, START + 3600 - 590, &p).is_some(), "new start, old state ignored");
    }
}