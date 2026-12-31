// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

//! Scheduler window consumer logic (Python `Schedule` parity).
//!
//! Times are local, timezone-naive ISO strings (`YYYY-MM-DD HH:MM[:SS]` or
//! with a `T` separator), matching the persisted settings format. The gate
//! only controls *dispatch* of queued downloads: `may_start` is true when
//! `start <= now < stop` for whichever bounds are set. Already-running
//! downloads are not interrupted at the stop time (same as Python).

use crate::error::{KrbError, KrbResult};
use chrono::{Local, NaiveDateTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleGate {
    /// No bounds, or now is inside the window: dispatch may proceed.
    Open,
    /// Start bound is in the future.
    BeforeStart,
    /// Stop bound has been reached: no new dispatch.
    AfterStop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScheduleWindow {
    pub start_at: Option<NaiveDateTime>,
    pub stop_at: Option<NaiveDateTime>,
}

pub fn parse_schedule_time(raw: &str) -> KrbResult<NaiveDateTime> {
    let s = raw.trim();
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Ok(dt);
        }
    }
    Err(KrbError::InvalidUrl(format!(
        "Schedule time must use YYYY-MM-DD HH:MM local format: {raw:?}"
    )))
}

impl ScheduleWindow {
    pub fn new(start_at: Option<NaiveDateTime>, stop_at: Option<NaiveDateTime>) -> KrbResult<Self> {
        if let (Some(start), Some(stop)) = (start_at, stop_at) {
            if stop <= start {
                return Err(KrbError::InvalidUrl(
                    "Schedule stop time must be later than start time".into(),
                ));
            }
        }
        Ok(Self { start_at, stop_at })
    }

    /// Build from persisted settings strings; empty/`None` means unbounded.
    pub fn from_settings(start: Option<&str>, stop: Option<&str>) -> KrbResult<Self> {
        let parse = |v: Option<&str>| -> KrbResult<Option<NaiveDateTime>> {
            match v.map(str::trim).filter(|s| !s.is_empty()) {
                Some(s) => Ok(Some(parse_schedule_time(s)?)),
                None => Ok(None),
            }
        };
        Self::new(parse(start)?, parse(stop)?)
    }

    pub fn gate_at(&self, now: NaiveDateTime) -> ScheduleGate {
        if let Some(start) = self.start_at {
            if now < start {
                return ScheduleGate::BeforeStart;
            }
        }
        if let Some(stop) = self.stop_at {
            if now >= stop {
                return ScheduleGate::AfterStop;
            }
        }
        ScheduleGate::Open
    }

    pub fn may_start_at(&self, now: NaiveDateTime) -> bool {
        self.gate_at(now) == ScheduleGate::Open
    }

    pub fn may_start_now(&self) -> bool {
        self.may_start_at(Local::now().naive_local())
    }

    pub fn should_stop_at(&self, now: NaiveDateTime) -> bool {
        self.stop_at.is_some_and(|stop| now >= stop)
    }

    /// Seconds until the gate next opens, when currently `BeforeStart`.
    pub fn seconds_until_open(&self, now: NaiveDateTime) -> Option<i64> {
        match (self.gate_at(now), self.start_at) {
            (ScheduleGate::BeforeStart, Some(start)) => Some((start - now).num_seconds().max(0)),
            _ => None,
        }
    }

    pub fn is_unbounded(&self) -> bool {
        self.start_at.is_none() && self.stop_at.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(s: &str) -> NaiveDateTime {
        parse_schedule_time(s).unwrap()
    }

    #[test]
    fn unbounded_window_is_open() {
        let w = ScheduleWindow::default();
        assert!(w.may_start_at(dt("2026-12-31 20:00")));
        assert_eq!(w.seconds_until_open(dt("2026-12-31 20:00")), None);
    }

    #[test]
    fn window_gates_before_inside_and_after() {
        let w = ScheduleWindow::from_settings(Some("2027-01-01 02:00"), Some("2027-01-01 06:00"))
            .unwrap();
        assert_eq!(w.gate_at(dt("2027-01-01 01:59")), ScheduleGate::BeforeStart);
        assert_eq!(w.gate_at(dt("2027-01-01 02:00")), ScheduleGate::Open);
        assert_eq!(w.gate_at(dt("2027-01-01 05:59")), ScheduleGate::Open);
        assert_eq!(w.gate_at(dt("2027-01-01 06:00")), ScheduleGate::AfterStop);
        assert!(w.should_stop_at(dt("2027-01-01 06:00")));
        assert_eq!(w.seconds_until_open(dt("2027-01-01 01:00")), Some(3600));
    }

    #[test]
    fn single_bounds_and_invalid_pairs() {
        let start_only = ScheduleWindow::from_settings(Some("2027-01-01T02:00"), None).unwrap();
        assert!(!start_only.may_start_at(dt("2027-01-01 01:00")));
        assert!(start_only.may_start_at(dt("2030-01-01 01:00")));
        let stop_only = ScheduleWindow::from_settings(None, Some("2027-01-01 02:00")).unwrap();
        assert!(stop_only.may_start_at(dt("2026-01-01 01:00")));
        assert!(!stop_only.may_start_at(dt("2027-01-01 02:00")));
        assert!(
            ScheduleWindow::from_settings(Some("2027-01-02 02:00"), Some("2027-01-01 02:00"))
                .is_err()
        );
        assert!(ScheduleWindow::from_settings(Some("tomorrow"), None).is_err());
        assert!(ScheduleWindow::from_settings(Some(""), Some("  "))
            .unwrap()
            .is_unbounded());
    }
}
