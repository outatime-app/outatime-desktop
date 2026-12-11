//! Quiet hours: days and a daily time window in which no alert is shown.

use chrono::{Datelike, NaiveDateTime, Timelike};

use crate::config::Config;

#[derive(Debug, Clone, PartialEq)]
pub struct Quiet {
    pub enabled: bool,
    /// Minutes since midnight.
    pub from: u32,
    pub to: u32,
    /// Index 0 = Monday.
    pub days: [bool; 7],
}

/// "08:30" -> 510. None if malformed.
pub fn parse_hm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

impl Quiet {
    pub fn from_config(c: &Config) -> Quiet {
        let mut days = [false; 7];
        for &d in &c.quiet_days {
            if let Some(slot) = days.get_mut(d as usize) {
                *slot = true;
            }
        }
        Quiet {
            enabled: c.quiet_enabled,
            from: parse_hm(&c.quiet_from).unwrap_or(19 * 60),
            to: parse_hm(&c.quiet_to).unwrap_or(8 * 60),
            days,
        }
    }

    pub fn is_muted(&self, t: NaiveDateTime) -> bool {
        if self.days[t.weekday().num_days_from_monday() as usize] {
            return true;
        }
        if !self.enabled || self.from == self.to {
            return false;
        }
        let m = t.hour() * 60 + t.minute();
        if self.from < self.to {
            m >= self.from && m < self.to
        } else {
            m >= self.from || m < self.to
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, mi, 0).unwrap()
    }

    fn quiet() -> Quiet {
        Quiet::from_config(&Config::default())
    }

    #[test]
    fn window_across_midnight() {
        let q = quiet();
        // 2026-12-10 is a Thursday.
        assert!(q.is_muted(at(2026, 12, 10, 19, 0)));
        assert!(q.is_muted(at(2026, 12, 10, 23, 59)));
        assert!(q.is_muted(at(2026, 12, 11, 0, 0)));
        assert!(q.is_muted(at(2026, 12, 11, 7, 59)));
        assert!(!q.is_muted(at(2026, 12, 11, 8, 0)));
        assert!(!q.is_muted(at(2026, 12, 10, 18, 59)));
    }

    #[test]
    fn window_within_a_day_and_empty_window() {
        let mut q = quiet();
        q.from = 12 * 60;
        q.to = 14 * 60;
        assert!(q.is_muted(at(2026, 12, 10, 13, 0)));
        assert!(!q.is_muted(at(2026, 12, 10, 14, 0)));
        q.to = q.from;
        assert!(!q.is_muted(at(2026, 12, 10, 13, 0)), "equal bounds mean no window");
    }

    #[test]
    fn disabled_window_but_quiet_days_still_apply() {
        let mut q = quiet();
        q.enabled = false;
        assert!(!q.is_muted(at(2026, 12, 10, 22, 0)));
        q.days[3] = true; // Thursday
        assert!(q.is_muted(at(2026, 12, 10, 10, 0)));
        assert!(!q.is_muted(at(2026, 12, 11, 10, 0)));
    }

    #[test]
    fn parsing_and_bad_config_fall_back() {
        assert_eq!(parse_hm("08:30"), Some(510));
        assert_eq!(parse_hm("24:00"), None);
        assert_eq!(parse_hm("x"), None);
        let c = Config { quiet_from: "garbage".into(), quiet_days: vec![1, 9], ..Config::default() };
        let q = Quiet::from_config(&c);
        assert_eq!(q.from, 19 * 60);
        assert!(q.days[1] && q.days.iter().filter(|d| **d).count() == 1);
    }
}
