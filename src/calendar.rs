//! Month grid of the popover's day picker. Pure date arithmetic, no UI.

use jiff::civil::Date;
use jiff::Span;

/// Cells in the grid: six weeks, so the picker keeps its height from month to month.
pub const CELLS: usize = 42;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cell {
    /// Day of the month; 0 for the blanks around the month.
    pub day: i32,
    /// Days from today when the popover can show this day, -1 when it cannot (past, too far, blank).
    pub offset: i32,
    pub today: bool,
    pub selected: bool,
    /// The day has events.
    pub busy: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Month {
    /// "Dec 2026"
    pub label: String,
    pub cells: Vec<Cell>,
    /// ISO week number of each of the six rows.
    pub weeks: Vec<i32>,
    pub can_prev: bool,
    pub can_next: bool,
}

/// First day of the month `shift` months after the one holding `today`.
fn month_start(today: Date, shift: i32) -> Date {
    let first = today.first_of_month();
    first.checked_add(Span::new().months(shift as i64)).unwrap_or(first)
}

fn days_between(a: Date, b: Date) -> i32 {
    (b - a).get_days()
}

/// How many months the month of day `offset` is from the current one.
pub fn month_shift_of(today: Date, offset: usize) -> i32 {
    let d = today.checked_add(Span::new().days(offset as i64)).unwrap_or(today);
    (d.year() as i32 - today.year() as i32) * 12 + d.month() as i32 - today.month() as i32
}

/// The grid of the month `shift` months from today's. `days` is how many days from today the
/// popover can show; `selected` the day it shows; `busy[i]` whether day `i` has events.
pub fn month_grid(today: Date, shift: i32, selected: usize, days: usize, busy: &[bool]) -> Month {
    let first = month_start(today, shift);
    let last = first.last_of_month();
    let lead = first.weekday().to_monday_zero_offset() as usize;
    let mut cells = vec![Cell { offset: -1, ..Cell::default() }; CELLS];
    for day in 1..=last.day() {
        let Ok(date) = Date::new(first.year(), first.month(), day) else { continue };
        let diff = days_between(today, date);
        let offset = if diff >= 0 && (diff as usize) < days { diff } else { -1 };
        if let Some(cell) = cells.get_mut(lead + day as usize - 1) {
            *cell = Cell {
                day: day as i32,
                offset,
                today: diff == 0,
                selected: diff >= 0 && diff as usize == selected,
                busy: offset >= 0 && busy.get(offset as usize).copied().unwrap_or(false),
            };
        }
    }
    let next_first = first.checked_add(Span::new().months(1)).unwrap_or(first);
    // The Monday that starts each row (the row may begin in the previous month).
    let grid_start = first.checked_sub(Span::new().days(lead as i64)).unwrap_or(first);
    let weeks = (0..CELLS / 7)
        .map(|r| grid_start.checked_add(Span::new().days(7 * r as i64)).map_or(0, |d| i32::from(d.iso_week_date().week())))
        .collect();
    Month {
        label: crate::i18n::month_year(first),
        cells,
        weeks,
        can_prev: shift > 0,
        can_next: days_between(today, next_first) < days as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn count(m: &Month, f: impl Fn(&Cell) -> bool) -> usize {
        m.cells.iter().filter(|c| f(c)).count()
    }

    #[test]
    fn december_2026_starts_on_a_tuesday() {
        let m = month_grid(date(2026, 12, 13), 0, 0, 60, &[]);
        assert_eq!(m.cells.len(), CELLS);
        // Monday-first week: Mon is blank, the 1st is in the second column.
        assert_eq!(m.cells[0].day, 0);
        assert_eq!(m.cells[1].day, 1);
        assert_eq!(count(&m, |c| c.day > 0), 31);
    }

    #[test]
    fn past_days_are_not_selectable_and_today_is_marked() {
        let m = month_grid(date(2026, 12, 13), 0, 0, 60, &[]);
        let cell = |d: i32| *m.cells.iter().find(|c| c.day == d).unwrap();
        assert_eq!(cell(12).offset, -1);
        assert_eq!(cell(13).offset, 0);
        assert!(cell(13).today && cell(13).selected);
        assert_eq!(cell(14).offset, 1);
        assert_eq!(cell(31).offset, 18);
    }

    #[test]
    fn the_selected_day_and_busy_days_follow_the_inputs() {
        let mut busy = vec![false; 60];
        busy[2] = true;
        let m = month_grid(date(2026, 12, 13), 0, 2, 60, &busy);
        let sel: Vec<i32> = m.cells.iter().filter(|c| c.selected).map(|c| c.day).collect();
        assert_eq!(sel, [15]);
        let b: Vec<i32> = m.cells.iter().filter(|c| c.busy).map(|c| c.day).collect();
        assert_eq!(b, [15]);
    }

    #[test]
    fn days_beyond_the_range_are_disabled_and_navigation_stops() {
        // 30 days from Dec 13 reach Jan 11.
        let dec = month_grid(date(2026, 12, 13), 0, 0, 30, &[]);
        assert!(dec.can_next && !dec.can_prev);
        let jan = month_grid(date(2026, 12, 13), 1, 0, 30, &[]);
        let cell = |d: i32| *jan.cells.iter().find(|c| c.day == d).unwrap();
        assert_eq!(cell(11).offset, 29);
        assert_eq!(cell(12).offset, -1);
        assert!(jan.can_prev && !jan.can_next);
    }

    #[test]
    fn february_and_year_change() {
        let feb = month_grid(date(2027, 1, 20), 1, 0, 60, &[]);
        assert_eq!(count(&feb, |c| c.day > 0), 28);
        let dec = month_grid(date(2026, 12, 13), 1, 0, 60, &[]);
        assert!(dec.label.contains("2027"));
    }

    #[test]
    fn rows_carry_their_iso_week_number() {
        // Dec 2026: the 1st is a Tuesday in ISO week 49; the grid has six rows.
        let m = month_grid(date(2026, 12, 13), 0, 0, 60, &[]);
        assert_eq!(m.weeks, [49, 50, 51, 52, 53, 1]);
    }

    #[test]
    fn shift_of_a_day_offset() {
        assert_eq!(month_shift_of(date(2026, 12, 13), 0), 0);
        assert_eq!(month_shift_of(date(2026, 12, 13), 18), 0);
        assert_eq!(month_shift_of(date(2026, 12, 13), 19), 1);
        assert_eq!(month_shift_of(date(2026, 12, 13), 59), 2);
    }
}
