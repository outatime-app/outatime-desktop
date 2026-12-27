//! Builds the three windows and wires the callbacks that do not depend on app state.

use std::sync::Arc;

use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::platform;
use crate::ui::{AlertPopup, CalCell, EventItem, SettingsWindow, TrayPopover};

/// Where a row in the popover leads.
#[derive(Debug, Clone, Default)]
pub struct Urls {
    /// Event page in the calendar (opened by a click on the row).
    pub details: String,
    /// Meeting link for the Join button.
    pub join: String,
}

/// Everything the popover shows for one day.
pub struct DayView {
    pub label: String,
    pub sub: String,
    /// The "Next" card with its countdown text; only for today.
    pub next: Option<(EventItem, String, Urls)>,
    pub list: Vec<(EventItem, Urls)>,
}

/// Supplies popover content: fake data in preview mode, the local cache in the real app.
/// Dots drawn under a day number in the picker.
pub const MAX_MARKS: usize = 3;

pub trait DaySource: Send + Sync {
    fn days(&self) -> usize;
    fn view(&self, day: usize) -> DayView;
    /// For each day from today (`days()` of them), the colors of the calendars that have events
    /// (at most [`MAX_MARKS`]); the day picker draws one dot per color, and a day with none is
    /// empty. Empty when unknown.
    fn marks(&self) -> Vec<Vec<slint::Color>> {
        Vec::new()
    }
    /// Text for the footer about the freshness of the data, and whether it is a problem.
    fn sync_status(&self) -> (String, bool) {
        (String::new(), false)
    }
}

pub type Source = Arc<dyn DaySource>;

pub fn build_popup() -> AlertPopup {
    let popup = AlertPopup::new().unwrap();
    popup.set_calendar_tone(crate::ui::demo::pal(0));
    popup.on_join(|| tracing::info!("popup: join"));
    popup.on_snooze(|| tracing::info!("popup: snooze"));
    popup.on_postpone(|m| tracing::info!("popup: postpone {m} min"));
    popup.on_dismiss(|| tracing::info!("popup: dismiss"));
    let weak = popup.as_weak();
    popup.on_close_alert(move || {
        if let Some(p) = weak.upgrade() {
            p.hide().ok();
        }
    });
    popup
}

fn current_day(p: &TrayPopover, source: &dyn DaySource) -> usize {
    (p.get_day_index().max(0) as usize).min(source.days().saturating_sub(1))
}

/// Show the selected day. Safe to call whenever the data or the clock changes.
pub fn render_popover(p: &TrayPopover, source: &dyn DaySource) {
    let v = source.view(current_day(p, source));
    p.set_day_label(v.label.into());
    p.set_day_sub(v.sub.into());
    p.set_has_next(v.next.is_some());
    if let Some((ev, next_in, _)) = v.next {
        p.set_next(ev);
        p.set_next_in(next_in.into());
    }
    p.set_events(ModelRc::new(VecModel::from(v.list.into_iter().map(|(e, _)| e).collect::<Vec<_>>())));
    set_later(p, source);
    let (text, problem) = source.sync_status();
    p.set_sync_text(text.into());
    p.set_sync_problem(problem);
    if p.get_picker_open() {
        render_calendar(p, source);
    }
}

/// On an empty day, offer a shortcut to the closest later day that has events.
fn set_later(p: &TrayPopover, source: &dyn DaySource) {
    let day = current_day(p, source);
    let later = if p.get_events().row_count() == 0 { source.marks().iter().enumerate().skip(day + 1).find(|(_, m)| !m.is_empty()).map(|(i, _)| i) } else { None };
    match later {
        Some(i) => {
            let v = source.view(i);
            p.set_later_label(v.sub.into());
            p.set_later_offset(i as i32);
        }
        None => p.set_later_offset(-1),
    }
}

/// Fill the month grid of the day picker for the month it is showing.
fn render_calendar(p: &TrayPopover, source: &dyn DaySource) {
    let today = jiff::ZonedDateTime::now().date();
    let marks = source.marks();
    let busy: Vec<bool> = marks.iter().map(|m| !m.is_empty()).collect();
    let month = crate::calendar::month_grid(today, p.get_month_shift(), current_day(p, source), source.days(), &busy);
    let cells: Vec<CalCell> = month
        .cells
        .iter()
        .map(|c| {
            let tones = if c.offset >= 0 { marks.get(c.offset as usize).cloned().unwrap_or_default() } else { Vec::new() };
            CalCell { day: c.day, offset: c.offset, today: c.today, selected: c.selected, busy: c.busy, tones: ModelRc::new(VecModel::from(tones)) }
        })
        .collect();
    p.set_weeks(ModelRc::new(VecModel::from(month.weeks.clone())));
    p.set_cells(ModelRc::new(VecModel::from(cells)));
    p.set_month_label(month.label.into());
    p.set_can_prev_month(month.can_prev);
    p.set_can_next_month(month.can_next);
    let weekdays: Vec<slint::SharedString> = crate::i18n::weekday_initials().into_iter().map(Into::into).collect();
    p.set_weekdays(ModelRc::new(VecModel::from(weekdays)));
}

/// Show another day and close the picker.
fn show_day(p: &TrayPopover, source: &dyn DaySource, day: usize) {
    p.set_day_index(day.min(source.days().saturating_sub(1)) as i32);
    p.set_picker_open(false);
    p.set_expanded(-1);
    p.set_next_expanded(false);
    render_popover(p, source);
}

pub fn build_popover(settings: &SettingsWindow, start_day: usize, source: Source) -> TrayPopover {
    let popover = TrayPopover::new().unwrap();
    popover.set_day_index(start_day.min(source.days().saturating_sub(1)) as i32);
    render_popover(&popover, source.as_ref());

    let step = |delta: i32| {
        let (weak, source) = (popover.as_weak(), source.clone());
        move || {
            if let Some(p) = weak.upgrade() {
                let d = (current_day(&p, source.as_ref()) as i32 + delta).clamp(0, source.days() as i32 - 1);
                show_day(&p, source.as_ref(), d as usize);
            }
        }
    };
    popover.on_next_day(step(1));
    popover.on_prev_day(step(-1));
    {
        let (weak, source) = (popover.as_weak(), source.clone());
        popover.on_go_today(move || {
            if let Some(p) = weak.upgrade() {
                p.set_month_shift(0);
                show_day(&p, source.as_ref(), 0);
            }
        });
    }
    {
        let (weak, source) = (popover.as_weak(), source.clone());
        popover.on_pick_day(move |offset| {
            if let Some(p) = weak.upgrade() {
                if offset >= 0 {
                    show_day(&p, source.as_ref(), offset as usize);
                }
            }
        });
    }
    {
        // Opening the picker starts on the month of the day being shown.
        let (weak, source) = (popover.as_weak(), source.clone());
        popover.on_toggle_picker(move || {
            if let Some(p) = weak.upgrade() {
                if !p.get_picker_open() {
                    p.set_month_shift(crate::calendar::month_shift_of(jiff::ZonedDateTime::now().date(), current_day(&p, source.as_ref())));
                }
                p.set_picker_open(!p.get_picker_open());
                render_popover(&p, source.as_ref());
            }
        });
    }
    {
        let weak = popover.as_weak();
        popover.on_close_popover(move || {
            if let Some(p) = weak.upgrade() {
                p.hide().ok();
            }
        });
    }
    for (delta, register) in [(-1, TrayPopover::on_month_prev as fn(&TrayPopover, _)), (1, TrayPopover::on_month_next as fn(&TrayPopover, _))] {
        let (weak, source) = (popover.as_weak(), source.clone());
        register(&popover, move || {
            if let Some(p) = weak.upgrade() {
                p.set_month_shift((p.get_month_shift() + delta).max(0));
                render_popover(&p, source.as_ref());
            }
        });
    }

    {
        let (weak, source) = (popover.as_weak(), source.clone());
        popover.on_join(move || {
            if let Some(p) = weak.upgrade() {
                if let Some((_, _, urls)) = source.view(current_day(&p, source.as_ref())).next {
                    crate::platform::links::open(&urls.join);
                }
            }
        });
    }
    {
        let (weak, source) = (popover.as_weak(), source.clone());
        popover.on_open_next(move || {
            if let Some(p) = weak.upgrade() {
                if let Some((_, _, urls)) = source.view(current_day(&p, source.as_ref())).next {
                    crate::platform::links::open(&urls.details);
                }
            }
        });
    }
    {
        let (weak, source) = (popover.as_weak(), source.clone());
        popover.on_open_event(move |i| {
            if let Some(p) = weak.upgrade() {
                if let Some((_, urls)) = source.view(current_day(&p, source.as_ref())).list.get(i as usize) {
                    crate::platform::links::open(&urls.details);
                }
            }
        });
    }

    {
        let (weak, source) = (popover.as_weak(), source.clone());
        popover.on_join_event(move |i| {
            if let Some(p) = weak.upgrade() {
                if let Some((_, urls)) = source.view(current_day(&p, source.as_ref())).list.get(i as usize) {
                    crate::platform::links::open(&urls.join);
                }
            }
        });
    }

    {
        let weak = popover.as_weak();
        popover.on_start_resize(move |dir| {
            if let Some(p) = weak.upgrade() {
                platform::start_resize(p.window(), dir);
            }
        });
        let weak = popover.as_weak();
        popover.on_reset_size(move || {
            if let Some(p) = weak.upgrade() {
                let (w, h) = crate::config::POPOVER_DEFAULT;
                let window = p.window();
                window.set_size(slint::LogicalSize::new(w as f32, h as f32));
                // The size changes around the top-left corner: bring it back next to the tray icon.
                let scale = f64::from(window.scale_factor());
                platform::place_popover(window, crate::ui::tray::last_rect(), Some((f64::from(w) * scale, f64::from(h) * scale)));
            }
        });
    }

    let settings_weak = settings.as_weak();
    popover.on_open_settings(move || {
        if let Some(s) = settings_weak.upgrade() {
            platform::show_and_focus(s.window());
        }
    });
    let settings_weak = settings.as_weak();
    popover.on_open_update(move || {
        if let Some(s) = settings_weak.upgrade() {
            s.set_page(6); // Info
            platform::show_and_focus(s.window());
        }
    });
    popover
}

/// An empty settings window; the caller fills it with demo or real data.
pub fn build_settings() -> SettingsWindow {
    let s = SettingsWindow::new().unwrap();
    platform::setup_frame_theme(&s);
    crate::ui::samples::tray_icons(&s);
    s.set_tagline(crate::ui::brand::pick("").into());
    let weak = s.as_weak();
    s.on_tagline_tick(move || {
        if let Some(s) = weak.upgrade() {
            let next = crate::ui::brand::pick(s.get_tagline().as_str());
            s.set_tagline(next.into());
        }
    });
    s
}
