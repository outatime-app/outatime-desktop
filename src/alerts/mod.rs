//! Shows the alert popup when the scheduler says an alert is due, and applies the user's choice.

pub mod scheduler;
pub mod quiet;
pub mod sound;
pub mod voice;
pub mod handled;
pub mod countdown;
pub mod join_next;
pub mod toast;
pub mod sync_alert;
pub mod support;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::config::Config;
use crate::shortcut::hotkeys::{Binding, Hotkeys};
use crate::ui::live::{fmt_span, fmt_time};
use crate::model::{AlertState, EventRec, MeetingLink, StoredEvent};
use crate::platform::{self, MonitorInfo};
use quiet::Quiet;
use scheduler::Params;
use crate::shortcut::{self, Action};
use crate::store::{LockExt, Store};
use crate::ui::{AlertPopup, Motion, Theme, Zoom};

/// Postpone choices, in minutes from the moment of the click.
const POSTPONE_DEFAULT: [i32; 3] = [2, 5, 10];

const TICK: Duration = Duration::from_secs(5);

/// A final alert waits at most this many ticks for the pointer to leave the popup it replaces.
const MAX_SWAP_HOLDS: u8 = 2;

/// How often the connected screens are checked while an alert is on screen.
const SCREENS_POLL: Duration = Duration::from_millis(500);

type Key = (i64, String);

fn key(e: &StoredEvent) -> Key {
    (e.calendar_id, e.event.remote_id.clone())
}

pub(crate) fn params(c: &Config) -> Params {
    Params {
        leads_minutes: c.lead_minutes.clone(),
        final_secs: c.final_alert_secs,
        quiet: Quiet::from_config(c),
        only_with_link: c.only_with_link,
        skip_all_day: c.skip_all_day,
        skip_declined: c.skip_declined,
    }
}

/// The parameters for one event: its calendar may have its own lead times.
fn params_for(base: &Params, e: &StoredEvent) -> Params {
    match &e.calendar_leads {
        Some(leads) => Params { leads_minutes: leads.clone(), ..base.clone() },
        None => base.clone(),
    }
}

/// Calendar id of the sample alert shown from Settings (real calendars have positive ids).
const TEST_CALENDAR: i64 = -1;

/// Postpone choices, longest first (the menu opens upward, so the shortest sits next to the
/// button), never empty.
fn postpone_choices(c: &Config) -> Vec<i32> {
    let mut v: Vec<i32> = c.postpone_mins.iter().filter(|&&m| m > 0).map(|&m| m as i32).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.dedup();
    if v.is_empty() {
        v = POSTPONE_DEFAULT.iter().rev().copied().collect();
    }
    v
}

/// An ignored alert repeats its sound this long after the previous one ended, this many times.
const SOUND_REPEAT_PAUSE: Duration = Duration::from_secs(1);
const SOUND_REPEATS: u8 = 6;

/// How far ahead to look for events that may be due. Calendars may have longer lead times than
/// the global ones; 30 min is the largest choice.
fn horizon_secs(p: &Params) -> i64 {
    i64::from(p.leads_minutes.iter().copied().max().unwrap_or(0).max(30)) * 60 + 60
}

/// An alert behind the one on screen. `is_final` tells the final alert of its event.
#[derive(Debug, Clone)]
struct Waiting {
    event: StoredEvent,
    is_final: bool,
}

impl Waiting {
    /// The final alert of an event still about to start: the most urgent kind.
    fn is_urgent(&self, now: i64) -> bool {
        self.is_final && self.event.event.start >= now
    }
}

/// Put an alert that became due with the waiting ones. One already there gets the new data (the
/// event may have been moved) and stays final if it was, for the same start.
fn enqueue(queue: &mut VecDeque<Waiting>, event: StoredEvent, is_final: bool) {
    match queue.iter_mut().find(|w| key(&w.event) == key(&event)) {
        Some(w) => {
            w.is_final = is_final || (w.is_final && w.event.event.start == event.event.start);
            w.event = event;
        }
        None => queue.push_back(Waiting { event, is_final }),
    }
}

/// Take the most urgent waiting alert (final alerts, then the earliest start), after dropping
/// those that no longer matter: the event is over or was dismissed.
fn next_in_queue(queue: &mut VecDeque<Waiting>, now: i64, dismissed: impl Fn(&StoredEvent) -> bool) -> Option<Waiting> {
    queue.retain(|w| w.event.event.end > now && !dismissed(&w.event));
    let best = (0..queue.len()).min_by_key(|&i| (!queue[i].is_urgent(now), queue[i].event.event.start))?;
    queue.remove(best)
}

/// The screens are not the ones the popups were placed on: one was plugged in or out, or moved,
/// or its size or scale changed. An empty list says nothing (Windows is still switching).
fn screens_changed(placed_on: &[MonitorInfo], now: &[MonitorInfo]) -> bool {
    !now.is_empty() && placed_on != now
}

/// Follow the screens only once two checks in a row saw the same list, because it changes in steps.
fn should_follow(placed_on: &[MonitorInfo], seen: &[MonitorInfo], now: &[MonitorInfo]) -> bool {
    seen == now && screens_changed(placed_on, now)
}

/// The alert on screen gives way to a waiting final one, unless it is itself a final alert whose
/// event has not started or whose sound still plays.
fn may_overtake(urgent_waiting: bool, on_screen_final: bool, start: i64, playing: bool, now: i64) -> bool {
    urgent_waiting && !(on_screen_final && (start >= now || playing))
}

/// Put that change off while the pointer is on the popup, but not forever, and only when the final
/// alert still has time after the next tick: `left` is the seconds to the start of its event.
fn hold_swap(pointed: bool, held: u8, left: i64) -> bool {
    pointed && held < MAX_SWAP_HOLDS && left > 2 * TICK.as_secs() as i64
}

/// What `settle` does about the alerts that came in.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Nothing is on screen: show the most urgent one waiting, if any.
    ShowNext,
    /// A final alert takes the place of the one on screen.
    Swap,
    /// The alert on screen is due again: play its sound.
    Replay,
    /// One plain sound says that another alert waits.
    Chime,
    Nothing,
}

fn next_step(on_screen: bool, overtaken: bool, news: &News, sounding: bool) -> Step {
    if !on_screen {
        Step::ShowNext
    } else if overtaken {
        Step::Swap
    } else if news.refreshed {
        Step::Replay
    } else if news.queued && !sounding {
        // It never cuts the sound that is playing.
        Step::Chime
    } else {
        Step::Nothing
    }
}

/// An alert nobody reacted to plays its sound again, up to `repeats_left` more times.
fn sound_repeat_due(repeats_left: u8, on_screen: bool, since_sound_ended: Option<Duration>) -> bool {
    repeats_left > 0 && on_screen && since_sound_ended.is_some_and(|t| t >= SOUND_REPEAT_PAUSE)
}

/// What the alerts that just became due changed.
#[derive(Default)]
struct News {
    /// The alert on screen is due again.
    refreshed: bool,
    /// An alert joined the queue, or one in it is due again.
    queued: bool,
}

pub struct Alerts {
    popup: AlertPopup,
    store: Arc<Mutex<Store>>,
    config: Rc<RefCell<Config>>,
    /// The alert on screen.
    current: RefCell<Option<StoredEvent>>,
    /// Other events waiting for their turn.
    queue: RefCell<VecDeque<Waiting>>,
    /// How many ticks a final alert has waited because the pointer is on the popup.
    swap_held: Cell<u8>,
    timer: Timer,
    /// Alerts are held back until this time (unix seconds); set from the tray menu.
    muted_until: Cell<i64>,
    /// Popups for the other monitors when alerts go to all screens. Created on demand.
    extras: RefCell<Vec<AlertPopup>>,
    /// The popup was shown before its window existed (the first tick runs before the event
    /// loop), so the monitors were unknown and it still has to be placed.
    needs_placement: Cell<bool>,
    /// The screens as they were when the popups were placed, and as the last check saw them.
    placed_on: RefCell<Vec<MonitorInfo>>,
    seen_screens: RefCell<Vec<MonitorInfo>>,
    screens_timer: Timer,
    privacy: Cell<bool>,
    retry: Timer,
    /// When the alert sound last played, and how many repeats are left while nobody reacts.
    sound_ends: Cell<Option<std::time::Instant>>,
    repeats_left: Cell<u8>,
    /// When the alert on screen first played its sound, and whether it is the final alert.
    alert_started: Cell<Option<std::time::Instant>>,
    final_alert: Cell<bool>,
    /// Global shortcuts (the alert's three and the popover's): the thread that listens for them,
    /// what is registered now, the poll, and what the popover's one does.
    hotkeys: Hotkeys,
    toggle_popover: RefCell<Option<Rc<dyn Fn()>>>,
    open_settings: RefCell<Option<Rc<dyn Fn()>>>,
    armed_keys: RefCell<Vec<Binding>>,
    keys_timer: Timer,
    /// Shown when the join shortcut finds no meeting.
    join_note: RefCell<Option<join_next::Note>>,
    me: Weak<Alerts>,
}

impl Alerts {
    pub fn new(popup: AlertPopup, store: Arc<Mutex<Store>>, config: Rc<RefCell<Config>>) -> Rc<Alerts> {
        let a = Rc::new_cyclic(|me| Alerts {
            popup,
            store,
            config,
            current: RefCell::new(None),
            queue: RefCell::new(VecDeque::new()),
            swap_held: Cell::new(0),
            timer: Timer::default(),
            muted_until: Cell::new(0),
            extras: RefCell::new(Vec::new()),
            needs_placement: Cell::new(false),
            placed_on: RefCell::new(Vec::new()),
            seen_screens: RefCell::new(Vec::new()),
            screens_timer: Timer::default(),
            privacy: Cell::new(false),
            retry: Timer::default(),
            sound_ends: Cell::new(None),
            repeats_left: Cell::new(0),
            alert_started: Cell::new(None),
            final_alert: Cell::new(false),
            hotkeys: Hotkeys::start(),
            toggle_popover: RefCell::new(None),
            open_settings: RefCell::new(None),
            armed_keys: RefCell::new(Vec::new()),
            keys_timer: Timer::default(),
            join_note: RefCell::new(None),
            me: me.clone(),
        });
        a.wire(&a.popup);
        let weak = Rc::downgrade(&a);
        a.keys_timer.start(TimerMode::Repeated, Duration::from_millis(100), move || {
            if let Some(a) = weak.upgrade() {
                a.poll_keys();
            }
        });
        let weak = Rc::downgrade(&a);
        a.screens_timer.start(TimerMode::Repeated, SCREENS_POLL, move || {
            if let Some(a) = weak.upgrade() {
                a.follow_screens();
            }
        });
        let weak = Rc::downgrade(&a);
        a.timer.start(TimerMode::Repeated, TICK, move || {
            if let Some(a) = weak.upgrade() {
                a.tick();
            }
        });
        a
    }

    /// Connect a popup's buttons. Every popup (one per monitor) drives the same alert.
    fn wire(&self, popup: &AlertPopup) {
        let on = |f: fn(&Alerts)| {
            let weak = self.me.clone();
            move || {
                if let Some(a) = weak.upgrade() {
                    f(&a);
                }
            }
        };
        popup.on_join(on(Alerts::join));
        popup.on_close_alert(on(Alerts::close));
        popup.on_dismiss(on(Alerts::dismiss));
        popup.on_snooze(on(Alerts::snooze));
        let weak = self.me.clone();
        popup.on_postpone(move |mins| {
            if let Some(a) = weak.upgrade() {
                a.postpone(mins);
            }
        });
        let weak = self.me.clone();
        popup.on_postpone_menu_opened(move || {
            if let Some(a) = weak.upgrade() {
                a.show_postpone_times();
            }
        });
    }

    /// Run `f` on the main popup and on every extra one.
    fn each(&self, f: impl Fn(&AlertPopup)) {
        f(&self.popup);
        self.extras.borrow().iter().for_each(f);
    }

    pub fn muted_until(&self) -> i64 {
        self.muted_until.get()
    }

    pub fn set_muted_until(&self, ts: i64) {
        self.muted_until.set(ts);
        crate::ui::tray::request_refresh();
    }

    /// Hide event details in the popups until the eye is clicked.
    pub fn set_privacy(&self, on: bool) {
        self.privacy.set(on);
        self.each(|p| {
            p.set_privacy(on);
            p.set_revealed(false);
        });
    }

    pub fn popup(&self) -> &AlertPopup {
        &self.popup
    }

    /// Nothing on screen or waiting, and not muted from the tray menu.
    pub fn is_calm(&self) -> bool {
        self.current.borrow().is_none() && self.queue.borrow().is_empty() && jiff::Timestamp::now().as_second() >= self.muted_until.get()
    }

    /// Look for due alerts. Runs every few seconds.
    pub fn tick(&self) {
        let now = jiff::Timestamp::now().as_second();
        let p = params(&self.config.borrow());
        let horizon = horizon_secs(&p);
        // While muted nothing is shown and nothing is marked as shown, so an alert that is still
        // relevant when the mute ends appears then.
        let hold_setting = self.config.borrow().hold_in_fullscreen;
        // Read the events and their saved state under one lock; the lock is free again before any UI work.
        let events: Vec<(StoredEvent, Option<AlertState>)> = if now < self.muted_until.get() {
            Vec::new()
        } else {
            let store = self.store.lock_recover();
            let events = store.events_between(now, now + horizon).unwrap_or_default();
            events
                .into_iter()
                .map(|e| {
                    let saved = store.alert_state(e.calendar_id, &e.event.remote_id).ok().flatten();
                    (e, saved)
                })
                .collect()
        };
        let mut news = News::default();
        for (e, saved) in events {
            let state = saved.unwrap_or_else(|| AlertState::fresh(e.event.start));
            let Some(fire) = scheduler::evaluate(&e.event, &state, now, &params_for(&p, &e)) else { continue };
            if hold_setting && fire.trigger != scheduler::Trigger::Final && platform::fullscreen_busy() {
                // Not marked as shown: it appears once the full-screen app is gone, if still relevant.
                continue;
            }
            tracing::info!("alert due: {:?}", fire.trigger);
            let mut state = state;
            scheduler::apply_fire(&mut state, &e.event, &fire);
            let _ = self.store.lock_recover().save_alert_state(e.calendar_id, &e.event.remote_id, &state);
            if fire.trigger != scheduler::Trigger::Final {
                let mut c = self.config.borrow_mut();
                crate::alerts::support::count_alert(&mut c);
                c.save();
            }
            self.arrive(e, fire.trigger == scheduler::Trigger::Final, now, &mut news);
        }
        self.settle(&news, now);
        if self.needs_placement.get() && !self.retry.running() {
            self.place_again();
        }
        // The PC was locked during an alert: cut the sound (the countdown lasts up to a minute) and
        // drop its repeats, so it does not start again, louder, at the unlock.
        if self.sounding() && self.muted_by_lock() {
            self.silence();
        }
        // The sound repeats while the alert stays on screen untouched (any button stops it).
        if sound_repeat_due(self.repeats_left.get(), self.current.borrow().is_some(), self.sound_ends.get().map(|t| std::time::Instant::now().saturating_duration_since(t))) {
            self.repeats_left.set(self.repeats_left.get() - 1);
            let ignored = self.alert_started.get().map_or(0, |t| t.elapsed().as_secs());
            let percent = self.config.borrow().loudness(self.final_alert.get()).repeat_percent(ignored);
            self.play_plain(percent, false);
        }
        // Keep the countdown honest after sleep, and drop an alert once its event is over.
        let ended = self.current.borrow().as_ref().is_some_and(|e| e.event.end <= now);
        if ended {
            self.advance();
        } else if let Some(e) = self.current.borrow().as_ref() {
            self.each(|p| p.set_secs((e.event.start - now) as i32));
        }
    }

    /// A sound plays now.
    fn playing(&self) -> bool {
        self.sound_ends.get().is_some_and(|t| t > std::time::Instant::now())
    }

    /// Something plays now, or will again on its own.
    fn sounding(&self) -> bool {
        self.repeats_left.get() > 0 || self.playing()
    }

    /// Stop the sound and its repeats.
    fn silence(&self) {
        sound::stop();
        self.repeats_left.set(0);
        self.sound_ends.set(None);
    }

    /// Play the alert sound once and note when it ends. Silent while the PC is locked.
    fn play_plain(&self, percent: u32, fade_in: bool) {
        if self.muted_by_lock() {
            return;
        }
        let length = sound::play(self.config.borrow().sound, percent, fade_in);
        self.sound_ends.set(Some(std::time::Instant::now() + length));
    }

    /// The PC is locked and the user did not ask to hear alerts then.
    fn muted_by_lock(&self) -> bool {
        !self.config.borrow().sound_when_locked && platform::session_locked()
    }

    /// The sound that opens an alert. The final alert with the voice on plays the whole countdown
    /// instead (see `countdown`), which needs no repeats. `left` is the seconds to the start. Says
    /// how long it lasts, and how many repeats follow. Nothing plays while the PC is locked, unless
    /// the user wants it.
    fn play_first(&self, is_final: bool, left: i64) -> (Duration, u8) {
        if self.muted_by_lock() {
            sound::stop();
            return (Duration::ZERO, 0);
        }
        let c = self.config.borrow();
        let loud = c.loudness(is_final);
        if is_final && c.final_voice {
            (countdown::play(c.sound, loud, left, c.final_voice_kind, c.final_voice_sound), 0)
        } else {
            (sound::play(c.sound, loud.percent, loud.fade_in), SOUND_REPEATS)
        }
    }

    /// A sample alert for the Settings page, shown with the current position and size. It is not
    /// stored: no state is saved and its link is not opened.
    pub fn show_test(&self) {
        self.show_sample(false);
    }

    /// The same, as the final alert: it opens with the seconds left set in Settings, and says
    /// them when the announcement is on. Nothing to show while the final alert is off.
    pub fn show_test_final(&self) {
        self.show_sample(true);
    }

    fn show_sample(&self, final_alert: bool) {
        let now = jiff::Timestamp::now().as_second();
        let left = if final_alert { i64::from(self.config.borrow().final_alert_secs) } else { 120 };
        if left == 0 {
            return;
        }
        let event = EventRec {
            remote_id: "test-alert".into(),
            title: crate::t!("Test alert"),
            start: now + left,
            end: now + left + 3600,
            links: vec![MeetingLink { kind: "Meet".into(), url: String::new(), code: None }],
            ..EventRec::default()
        };
        let e = StoredEvent { event, calendar_id: TEST_CALENDAR, calendar_name: crate::t!("Sample calendar"), calendar_color: "#5b6bb5".into(), account_email: "OUTATIME".into(), provider: String::new(), calendar_leads: None };
        // A test shown before replaces the old one, so a changed setting shows up.
        if self.current.borrow().as_ref().is_some_and(|c| c.calendar_id == TEST_CALENDAR) {
            self.advance();
        }
        // Behaves like a real reminder, fade in, repeats and louder repeats included, so the
        // volume settings can be tried by leaving the sample alone for a while.
        self.queue.borrow_mut().retain(|w| w.event.calendar_id != TEST_CALENDAR);
        let mut news = News::default();
        self.arrive(e, final_alert, now, &mut news);
        self.settle(&news, now);
    }

    /// Take in an alert that just became due. Nothing is shown or played until `settle`, so alerts
    /// due together make one sound.
    fn arrive(&self, e: StoredEvent, is_final: bool, now: i64, news: &mut News) {
        if self.current.borrow().as_ref().is_some_and(|c| key(c) == key(&e)) {
            self.final_alert.set(is_final);
            self.show(e, now);
            news.refreshed = true;
        } else {
            enqueue(&mut self.queue.borrow_mut(), e, is_final);
            news.queued = true;
        }
    }

    /// Decide what is on screen after new alerts came in, and play one sound for all of them.
    fn settle(&self, news: &News, now: i64) {
        // An event that ended while its alert waited no longer counts.
        self.queue.borrow_mut().retain(|w| w.event.event.end > now);
        let on_screen = self.current.borrow().is_some();
        let overtaken = on_screen && self.final_alert_overtakes(now);
        match next_step(on_screen, overtaken, news, self.sounding()) {
            Step::ShowNext => self.show_next(now),
            Step::Swap => {
                // The alert on screen goes back to wait; it returns, with its sound, after the final one.
                let old = self.current.borrow_mut().take();
                let was_final = self.final_alert.get();
                self.show_next(now);
                if let Some(event) = old {
                    self.queue.borrow_mut().push_back(Waiting { event, is_final: was_final });
                }
            }
            Step::Replay => {
                let start = self.current.borrow().as_ref().map_or(now, |e| e.event.start);
                self.start_sound(self.final_alert.get(), start - now);
            }
            Step::Chime => {
                let loud = self.config.borrow().loudness(false);
                self.play_plain(loud.percent, loud.fade_in);
            }
            Step::Nothing => {}
        }
        self.show_waiting();
    }

    /// A final alert waits and the one on screen is less urgent. While the pointer is on the popup
    /// the change is put off for a moment, so a click does not land on another event.
    fn final_alert_overtakes(&self, now: i64) -> bool {
        let start = self.current.borrow().as_ref().map_or(now, |e| e.event.start);
        let urgent = self.queue.borrow().iter().filter(|w| w.is_urgent(now) && !self.is_dismissed(&w.event)).map(|w| w.event.event.start).min();
        let overtakes = may_overtake(urgent.is_some(), self.final_alert.get(), start, self.playing(), now);
        let hold = overtakes && hold_swap(self.pointed(), self.swap_held.get(), urgent.map_or(0, |s| s - now));
        self.swap_held.set(if hold { self.swap_held.get() + 1 } else { 0 });
        overtakes && !hold
    }

    /// The pointer is on one of the popups.
    fn pointed(&self) -> bool {
        let over = |p: &AlertPopup| p.window().is_visible() && platform::cursor_over(p.window());
        over(&self.popup) || self.extras.borrow().iter().any(over)
    }

    /// Show the most urgent waiting alert that still matters, with its own sound.
    fn show_next(&self, now: i64) {
        // Take it in its own statement so the queue is not borrowed while `show` runs.
        let next = next_in_queue(&mut self.queue.borrow_mut(), now, |e| self.is_dismissed(e));
        if let Some(Waiting { event, is_final }) = next {
            self.start_sound(is_final, event.event.start - now);
            self.show(event, now);
        }
    }

    /// Play the opening sound of the alert that takes the screen, `left` seconds before its start.
    fn start_sound(&self, is_final: bool, left: i64) {
        let (length, repeats) = self.play_first(is_final, left);
        self.final_alert.set(is_final);
        self.alert_started.set(Some(std::time::Instant::now()));
        self.sound_ends.set(Some(std::time::Instant::now() + length));
        self.repeats_left.set(repeats);
    }

    /// Tell every popup how many alerts wait behind the one on screen.
    fn show_waiting(&self) {
        let n = self.queue.borrow().len() as i32;
        self.each(|p| p.set_waiting(n));
    }

    fn fill(&self, p: &AlertPopup, e: &StoredEvent, now: i64) {
        let c = self.config.borrow();
        p.set_event_title(e.event.title.clone().into());
        p.set_time_range(format!("{} – {}  ·  {}", fmt_time(e.event.start), fmt_time(e.event.end), fmt_span(e.event.end - e.event.start)).into());
        p.set_calendar_tone(crate::ui::live::color_from_hex(&e.calendar_color));
        p.set_calendar(e.calendar_name.clone().into());
        p.set_account(e.account_email.clone().into());
        p.set_provider(e.provider.clone().into());
        p.set_has_link(!e.event.links.is_empty());
        p.set_link_kind(e.event.links.first().map(|l| l.kind.clone()).unwrap_or_default().into());
        p.set_link_label(e.event.links.first().map(|l| crate::platform::links::button_label(&l.kind)).unwrap_or_default().into());
        p.set_final_seconds(c.final_alert_secs as i32);
        p.set_snooze_minutes(c.snooze_minutes as i32);
        p.set_secs((e.event.start - now) as i32);
        p.set_duration_secs((e.event.end - e.event.start) as i32);
        p.set_postpone_open(false);
        p.set_confirm_dismiss(false);
        p.set_privacy(self.privacy.get());
        p.set_revealed(false);
        p.set_postpone_mins(ModelRc::new(VecModel::from(postpone_choices(&c))));
        p.set_running(true);
        let (keys, hint) = match shortcut::captions([&c.alert_join_key, &c.alert_snooze_key, &c.alert_close_key]) {
            shortcut::Captions::Shared { keys, modifiers } => (keys, crate::t!("Hold {} and press the key shown on a button", modifiers)),
            shortcut::Captions::Listed([join, snooze, close]) => (Default::default(), format!("{}: {}   ·   {}: {}   ·   {}: {}", crate::t!("Join"), join, crate::t!("Snooze"), snooze, crate::t!("Close"), close)),
        };
        p.set_key_hint(hint.into());
        p.set_key_join(keys[0].clone().into());
        p.set_key_snooze(keys[1].clone().into());
        p.set_key_close(keys[2].clone().into());
    }

    fn show(&self, e: StoredEvent, now: i64) {
        let (mode, chosen, position, size) = {
            let c = self.config.borrow();
            (c.alert_screen, c.alert_monitor.clone(), c.alert_position, c.alert_size)
        };
        let retrying = self.needs_placement.replace(false);
        let was_visible = self.popup.window().is_visible() && !retrying;
        self.fill(&self.popup, &e, now);
        // A popup that is already on screen keeps its size; a new one rolls it (Random changes each time).
        let zoom = if was_visible { self.popup.global::<Zoom>().get_factor() } else { size.zoom(rand::random::<f32>()) };
        self.popup.global::<Zoom>().set_factor(zoom);
        let monitors = platform::show_alert(&self.popup);
        if monitors.is_empty() {
            // The window is created once the event loop runs; place it right after.
            self.needs_placement.set(true);
            if !retrying {
                let weak = self.me.clone();
                self.retry.start(TimerMode::SingleShot, Duration::from_millis(200), move || {
                    if let Some(a) = weak.upgrade() {
                        a.place_again();
                    }
                });
            }
        }
        // On other screens than before every popup is placed again: Windows moves the windows of an
        // unplugged screen onto the ones left, on top of each other.
        let moved = screens_changed(&self.placed_on.borrow(), &monitors);
        if moved {
            *self.placed_on.borrow_mut() = monitors.clone();
        }
        let targets = platform::targets(mode, &chosen, &monitors);
        tracing::info!("alert on {} of {} screen(s), mode {mode:?}", targets.len(), monitors.len());

        // One popup per target monitor: the main one, plus extras for "all screens".
        let extra_count = targets.len().saturating_sub(1);
        while self.extras.borrow().len() < extra_count {
            let p = AlertPopup::new().expect("create alert popup");
            self.wire(&p);
            self.extras.borrow_mut().push(p);
        }
        let theme = self.popup.global::<Theme>().get_mode();
        let reduced = self.popup.global::<Motion>().get_reduced();
        for (k, p) in self.extras.borrow().iter().enumerate() {
            if k >= extra_count {
                p.window().hide().ok();
                continue;
            }
            let was = p.window().is_visible() && !retrying;
            p.global::<Theme>().set_mode(theme);
            p.global::<Motion>().set_reduced(reduced);
            self.fill(p, &e, now);
            if !was {
                p.global::<Zoom>().set_factor(zoom);
            }
            platform::show_alert(p);
            if !was || moved {
                platform::place_on(p.window(), &monitors[targets[k + 1]], position, zoom);
            }
        }
        if !was_visible || moved {
            if let Some(&t) = targets.first() {
                platform::place_on(self.popup.window(), &monitors[t], position, zoom);
            }
        }
        *self.current.borrow_mut() = Some(e);
        self.show_waiting();
    }

    /// A screen was plugged in or out while an alert is up: show it on the screens there are now.
    /// Waits until two checks in a row agree, because the list changes in steps.
    fn follow_screens(&self) {
        if self.current.borrow().is_none() || self.needs_placement.get() {
            return;
        }
        let now = platform::monitors(self.popup.window());
        let follow = should_follow(&self.placed_on.borrow(), &self.seen_screens.borrow(), &now);
        if follow {
            tracing::info!("screens changed during an alert: {} now", now.len());
            self.place_again();
        }
        *self.seen_screens.borrow_mut() = now;
    }

    fn place_again(&self) {
        let current = self.current.borrow().clone();
        if let Some(e) = current {
            self.show(e, jiff::Timestamp::now().as_second());
        }
    }

    /// Whether a combination can be taken: no other app holds it. While an alert is on screen our
    /// own hotkeys are registered, so nothing is tested then.
    pub fn hotkey_is_free(&self, flags: u32, vk: u32) -> bool {
        self.current.borrow().is_some() || self.hotkeys.is_free(flags, vk)
    }

    /// What the popover's shortcut does when it is pressed.
    pub fn on_popover_shortcut(&self, f: impl Fn() + 'static) {
        *self.toggle_popover.borrow_mut() = Some(Rc::new(f));
    }

    /// What the Settings shortcut does when it is pressed.
    pub fn on_settings_shortcut(&self, f: impl Fn() + 'static) {
        *self.open_settings.borrow_mut() = Some(Rc::new(f));
    }

    /// Keep the global shortcuts registered as configured now (the alert's only while an alert is
    /// on screen, the popover's and Settings' always), and carry out the ones pressed.
    fn poll_keys(&self) {
        let c = self.config.borrow();
        let mut wanted = if self.current.borrow().is_some() {
            shortcut::bindings([&c.alert_join_key, &c.alert_snooze_key, &c.alert_close_key])
        } else {
            Vec::new()
        };
        wanted.extend(shortcut::popover_binding(&c.popover_key));
        wanted.extend(shortcut::settings_binding(&c.settings_key));
        wanted.extend(shortcut::join_next_binding(&c.join_next_key));
        drop(c);
        if *self.armed_keys.borrow() != wanted {
            self.hotkeys.set(wanted.clone());
            *self.armed_keys.borrow_mut() = wanted;
        }
        for action in self.hotkeys.pressed() {
            if action == Action::Popover {
                let toggle = self.toggle_popover.borrow().clone();
                if let Some(toggle) = toggle {
                    toggle();
                }
                continue;
            }
            if action == Action::Settings {
                let open = self.open_settings.borrow().clone();
                if let Some(open) = open {
                    open();
                }
                continue;
            }
            if action == Action::JoinNext {
                self.join_next();
                continue;
            }
            let Some(e) = self.current() else { continue };
            match action {
                Action::Join if !e.event.links.is_empty() => self.join(),
                Action::Snooze => {
                    let now = jiff::Timestamp::now().as_second();
                    let c = self.config.borrow();
                    let can = scheduler::snooze_secs(e.event.start, now, c.snooze_minutes, c.final_alert_secs).is_some();
                    drop(c);
                    if can {
                        self.snooze();
                    }
                }
                Action::Close => self.advance(),
                Action::Join | Action::Popover | Action::Settings | Action::JoinNext => {}
            }
        }
    }

    /// Hide the popup, then show the next waiting alert that still matters.
    fn advance(&self) {
        *self.current.borrow_mut() = None;
        self.final_alert.set(false);
        self.silence();
        self.each(|p| {
            p.window().hide().ok();
        });
        let now = jiff::Timestamp::now().as_second();
        self.show_next(now);
    }

    fn saved_state(&self, e: &StoredEvent) -> Option<AlertState> {
        self.store.lock_recover().alert_state(e.calendar_id, &e.event.remote_id).ok().flatten()
    }

    fn is_dismissed(&self, e: &StoredEvent) -> bool {
        self.saved_state(e).is_some_and(|s| s.dismissed)
    }

    fn with_state(&self, e: &StoredEvent, f: impl FnOnce(&mut AlertState)) {
        if e.calendar_id == TEST_CALENDAR {
            return; // the Settings test alert leaves no trace
        }
        let store = self.store.lock_recover();
        let mut s = store.alert_state(e.calendar_id, &e.event.remote_id).ok().flatten().filter(|s| s.start == e.event.start).unwrap_or_else(|| AlertState::fresh(e.event.start));
        f(&mut s);
        if let Err(err) = store.save_alert_state(e.calendar_id, &e.event.remote_id, &s) {
            tracing::error!("cannot save alert state: {err}");
        }
    }

    fn current(&self) -> Option<StoredEvent> {
        self.current.borrow().clone()
    }

    fn join(&self) {
        if let Some(e) = self.current() {
            self.join_event(&e);
        }
        self.advance();
    }

    /// Join from the shortcut, with or without an alert on screen (see `join_next::pick`).
    fn join_next(&self) {
        let now = jiff::Timestamp::now();
        let day_end = now
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .tomorrow()
            .and_then(|t| t.start_of_day())
            .map_or(now.as_second() + 86_400, |t| t.timestamp().as_second());
        let now = now.as_second();
        // One past `now` at least, so a meeting just after midnight is found too.
        let events = self.store.lock_recover().events_between(now, day_end.max(now + 3600)).unwrap_or_else(|e| {
            tracing::error!("cannot read events: {e}");
            Vec::new()
        });
        let p = params(&self.config.borrow());
        let Some(e) = join_next::pick(&events, now, day_end, &p) else {
            let mut note = self.join_note.borrow_mut();
            if note.is_none() {
                *note = join_next::Note::new();
            }
            if let Some(n) = note.as_ref() {
                n.show(self.config.borrow().appearance.to_mode());
            }
            return;
        };
        if self.current().is_some_and(|c| key(&c) == key(e)) {
            self.join();
        } else if join_next::counts_as_joined(e.event.start, now) {
            self.join_event(e);
        } else if let Some(l) = e.event.links.first() {
            // Too early to be joining: open the link and keep the alerts.
            crate::platform::links::open(&l.url);
        }
    }

    /// Open the meeting and stop alerting for the event.
    fn join_event(&self, e: &StoredEvent) {
        if let Some(l) = e.event.links.first().filter(|_| e.calendar_id != TEST_CALENDAR) {
            crate::platform::links::open(&l.url);
        }
        self.with_state(e, |s| s.dismissed = true);
        self.note(e, handled::Outcome::Joined);
    }

    fn dismiss(&self) {
        if let Some(e) = self.current() {
            self.with_state(&e, |s| s.dismissed = true);
            self.note(&e, handled::Outcome::Handled);
        }
        self.advance();
    }

    /// The Close button: the alert goes away, and the tray treats the event as seen.
    fn close(&self) {
        if let Some(e) = self.current() {
            self.note(&e, handled::Outcome::Handled);
        }
        self.advance();
    }

    /// Tell the tray what was done about the event (the sample alert is not a real event).
    fn note(&self, e: &StoredEvent, outcome: handled::Outcome) {
        if e.calendar_id != TEST_CALENDAR {
            handled::record(e, outcome);
        }
    }

    fn snooze(&self) {
        if let Some(e) = self.current() {
            let now = jiff::Timestamp::now().as_second();
            let c = self.config.borrow();
            if let Some(secs) = scheduler::snooze_secs(e.event.start, now, c.snooze_minutes, c.final_alert_secs) {
                self.with_state(&e, |s| s.snoozed_until = Some(now + secs));
            }
        }
        self.advance();
    }

    /// Clock times for the postpone menu, counted from now.
    fn show_postpone_times(&self) {
        let now = jiff::Timestamp::now().as_second();
        let choices = postpone_choices(&self.config.borrow());
        let times: Vec<SharedString> = choices.iter().map(|&m| fmt_time(now + i64::from(m) * 60).into()).collect();
        self.each(|p| p.set_postpone_times(ModelRc::new(VecModel::from(times.clone()))));
    }

    fn postpone(&self, mins: i32) {
        if let Some(e) = self.current() {
            let now = jiff::Timestamp::now().as_second();
            let at = now + i64::from(mins.max(1)) * 60;
            let p = params_for(&params(&self.config.borrow()), &e);
            self.with_state(&e, |s| scheduler::postpone(s, &e.event, now, at, &p));
        }
        self.advance();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::test_monitor as screen;

    fn stored(calendar_leads: Option<Vec<u32>>) -> StoredEvent {
        StoredEvent {
            event: EventRec { remote_id: "e1".into(), title: "Meeting".into(), start: 1000, end: 2800, status: "confirmed".into(), ..Default::default() },
            calendar_id: 7,
            calendar_name: "Work".into(),
            calendar_color: "#336699".into(),
            account_email: "a@example.com".into(),
            provider: "google".into(),
            calendar_leads,
        }
    }

    #[test]
    fn an_event_is_identified_by_calendar_and_remote_id() {
        assert_eq!(key(&stored(None)), (7, "e1".to_string()));
    }

    #[test]
    fn params_follow_the_config() {
        let c = Config {
            lead_minutes: vec![15, 5],
            final_alert_secs: 60,
            only_with_link: true,
            skip_all_day: false,
            skip_declined: false,
            ..Config::default()
        };
        let p = params(&c);
        assert_eq!(p.leads_minutes, vec![15, 5]);
        assert_eq!(p.final_secs, 60);
        assert!(p.only_with_link && !p.skip_all_day && !p.skip_declined);
    }

    #[test]
    fn a_calendar_with_its_own_leads_overrides_the_global_ones() {
        let base = params(&Config::default());
        let p = params_for(&base, &stored(Some(vec![30, 1])));
        assert_eq!(p.leads_minutes, vec![30, 1]);
        assert_eq!(p.final_secs, base.final_secs, "the other settings stay global");
    }

    #[test]
    fn a_calendar_without_leads_uses_the_global_ones() {
        let base = params(&Config::default());
        assert_eq!(params_for(&base, &stored(None)).leads_minutes, base.leads_minutes);
    }

    fn choices(mins: &[u32]) -> Vec<i32> {
        postpone_choices(&Config { postpone_mins: mins.to_vec(), ..Config::default() })
    }

    fn with_id(id: &str, end: i64) -> StoredEvent {
        let mut e = stored(None);
        e.event.remote_id = id.into();
        e.event.end = end;
        e
    }

    #[test]
    fn the_horizon_covers_the_longest_lead_but_at_least_30_minutes() {
        let mut p = params(&Config::default());
        p.leads_minutes = vec![10];
        assert_eq!(horizon_secs(&p), 30 * 60 + 60);
        p.leads_minutes = vec![5, 120];
        assert_eq!(horizon_secs(&p), 120 * 60 + 60);
        p.leads_minutes = vec![];
        assert_eq!(horizon_secs(&p), 30 * 60 + 60);
    }

    fn waiting(id: &str, start: i64, is_final: bool) -> Waiting {
        let mut event = with_id(id, 5000);
        event.event.start = start;
        Waiting { event, is_final }
    }

    fn next_id(queue: &mut VecDeque<Waiting>, now: i64) -> Option<String> {
        next_in_queue(queue, now, |_| false).map(|w| w.event.event.remote_id)
    }

    #[test]
    fn an_alert_waits_in_the_queue_once_and_stays_final() {
        let mut queue = VecDeque::new();
        enqueue(&mut queue, waiting("a", 1100, false).event, false);
        enqueue(&mut queue, waiting("a", 1100, false).event, true);
        enqueue(&mut queue, waiting("a", 1100, false).event, false);
        assert_eq!(queue.len(), 1);
        assert!(queue[0].is_final);
    }

    #[test]
    fn a_waiting_alert_follows_its_event_when_it_is_moved() {
        let mut queue: VecDeque<Waiting> = [waiting("a", 1100, true)].into();
        enqueue(&mut queue, waiting("a", 2900, false).event, false);
        assert_eq!((queue[0].event.event.start, queue[0].is_final), (2900, false), "the old final alert no longer counts");
        enqueue(&mut queue, waiting("a", 2900, false).event, true);
        assert!(queue[0].is_urgent(2870));
    }

    #[test]
    fn the_same_remote_id_in_another_calendar_is_a_different_alert() {
        let mut other = waiting("a", 1100, false).event;
        other.calendar_id = 8;
        let mut queue: VecDeque<Waiting> = [waiting("a", 1100, false)].into();
        enqueue(&mut queue, other, false);
        assert_eq!(queue.len(), 2);
    }

    #[test]
    fn the_queue_skips_finished_and_dismissed_alerts() {
        let mut over = waiting("over", 500, false);
        over.event.event.end = 900;
        let mut queue: VecDeque<Waiting> = [over, waiting("dismissed", 1100, false), waiting("ok", 1200, false), waiting("later", 1200, false)].into();
        let next = next_in_queue(&mut queue, 1000, |e| e.event.remote_id == "dismissed");
        assert_eq!(next.map(|w| w.event.event.remote_id), Some("ok".to_string()));
        assert_eq!(queue.len(), 1, "the rest keeps waiting");
    }

    #[test]
    fn the_queue_gives_final_alerts_first_then_the_earliest_start() {
        let mut queue: VecDeque<Waiting> = [waiting("late", 3000, false), waiting("started", 900, false), waiting("final", 1030, true), waiting("soon", 2000, false)].into();
        let order: Vec<_> = std::iter::from_fn(|| next_id(&mut queue, 1000)).collect();
        assert_eq!(order, ["final", "started", "soon", "late"]);
    }

    #[test]
    fn a_final_alert_is_urgent_only_until_its_event_starts() {
        assert!(waiting("a", 1030, true).is_urgent(1000));
        assert!(!waiting("a", 990, true).is_urgent(1000));
        assert!(!waiting("a", 1030, false).is_urgent(1000));
    }

    #[test]
    fn an_empty_queue_gives_nothing() {
        assert_eq!(next_id(&mut VecDeque::new(), 1000), None);
    }

    #[test]
    fn popups_are_placed_again_when_the_screens_change() {
        let docked = [screen("dock", 0, true), screen("laptop", 1920, false)];
        let laptop = [screen("laptop", 0, true)];
        assert!(!screens_changed(&docked, &docked.clone()), "same screens");
        assert!(screens_changed(&docked, &laptop), "unplugged");
        assert!(screens_changed(&laptop, &docked), "plugged in");
        assert!(screens_changed(&docked, &[screen("laptop", 0, true), screen("dock", 1920, false)]), "another primary");
        let mut scaled = docked.clone();
        scaled[1].scale_pct = 150;
        assert!(screens_changed(&docked, &scaled), "another scale");
        assert!(!screens_changed(&docked, &[]), "no list while Windows is switching");
    }

    #[test]
    fn popups_follow_the_screens_once_the_list_is_stable() {
        let docked = [screen("dock", 0, true), screen("laptop", 1920, false)];
        let laptop = [screen("laptop", 0, true)];
        assert!(!should_follow(&docked, &docked, &laptop), "first sight of the new list");
        assert!(should_follow(&docked, &laptop, &laptop), "seen twice");
        assert!(!should_follow(&docked, &docked, &docked), "nothing changed");
        assert!(!should_follow(&docked, &[], &[]), "no list while Windows is switching");
    }

    #[test]
    fn a_final_alert_takes_the_place_of_a_less_urgent_one() {
        assert!(may_overtake(true, false, 1600, true, 1000), "a plain alert gives way, even while it sounds");
        assert!(!may_overtake(false, false, 1600, false, 1000), "nothing urgent waits");
        assert!(!may_overtake(true, true, 1030, false, 1000), "a final alert before its start stays");
        assert!(!may_overtake(true, true, 1000, false, 1000), "and at its start");
        assert!(!may_overtake(true, true, 990, true, 1000), "started, but its sound still plays");
        assert!(may_overtake(true, true, 990, false, 1000), "started and silent");
    }

    #[test]
    fn the_pointer_holds_the_change_only_for_a_while() {
        assert!(!hold_swap(false, 0, 30));
        assert!((0..MAX_SWAP_HOLDS).all(|held| hold_swap(true, held, 30)));
        assert!(!hold_swap(true, MAX_SWAP_HOLDS, 30));
    }

    #[test]
    fn the_pointer_never_holds_a_final_alert_until_its_event_starts() {
        // The shortest final alert is 15 s, and a tick may find it up to 5 s late.
        for first in 10..=60 {
            let (mut left, mut held) = (first, 0);
            while hold_swap(true, held, left) {
                held += 1;
                left -= TICK.as_secs() as i64;
            }
            assert!(left > 5, "{first} s left at first, {left} s when it shows");
        }
    }

    #[test]
    fn alerts_that_come_in_together_lead_to_one_step() {
        let none = News::default();
        let queued = News { queued: true, ..News::default() };
        let both = News { refreshed: true, queued: true };
        assert_eq!(next_step(false, false, &queued, false), Step::ShowNext);
        assert_eq!(next_step(true, true, &both, true), Step::Swap, "the final alert comes first");
        assert_eq!(next_step(true, false, &both, true), Step::Replay, "the alert on screen, not a second sound");
        assert_eq!(next_step(true, false, &queued, false), Step::Chime);
        assert_eq!(next_step(true, false, &queued, true), Step::Nothing, "never cuts a sound");
        assert_eq!(next_step(true, false, &none, false), Step::Nothing);
    }

    #[test]
    fn the_sound_repeats_only_for_an_untouched_alert_on_screen() {
        let due = Some(SOUND_REPEAT_PAUSE);
        assert!(sound_repeat_due(3, true, due));
        assert!(!sound_repeat_due(0, true, due), "no repeats left");
        assert!(!sound_repeat_due(3, false, due), "nothing on screen");
        assert!(!sound_repeat_due(3, true, Some(Duration::from_millis(500))), "too soon");
        assert!(!sound_repeat_due(3, true, None), "never played");
    }

    #[test]
    fn postpone_choices_are_longest_first() {
        assert_eq!(choices(&[2, 10, 5]), vec![10, 5, 2]);
    }

    #[test]
    fn postpone_choices_drop_zeros_and_duplicates() {
        assert_eq!(choices(&[0, 5, 5, 2]), vec![5, 2]);
    }

    #[test]
    fn postpone_choices_are_never_empty() {
        assert_eq!(choices(&[]), vec![10, 5, 2]);
        assert_eq!(choices(&[0]), vec![10, 5, 2]);
    }
}
