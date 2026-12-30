// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Start/stop window for the queue (local time, "YYYY-MM-DD HH:MM" like v0.x).
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};

#[derive(Debug, Clone, Default)]
pub struct Schedule {
    pub start_at: Option<DateTime<Local>>,
    pub stop_at: Option<DateTime<Local>>,
}

pub fn parse_local(value: &str) -> Result<Option<DateTime<Local>>, String> {
    let v = value.trim();
    if v.is_empty() {
        return Ok(None);
    }
    let naive = NaiveDateTime::parse_from_str(v, "%Y-%m-%d %H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(v, "%Y-%m-%dT%H:%M"))
        .or_else(|_| NaiveDateTime::parse_from_str(v, "%Y-%m-%dT%H:%M:%S"))
        .map_err(|_| format!("invalid local time {v:?}; use YYYY-MM-DD HH:MM"))?;
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(Some)
        .ok_or_else(|| format!("{v} does not exist locally"))
}

impl Schedule {
    pub fn from_strings(start: &str, stop: &str) -> Result<Self, String> {
        let s = Self {
            start_at: parse_local(start)?,
            stop_at: parse_local(stop)?,
        };
        if let (Some(a), Some(b)) = (s.start_at, s.stop_at) {
            if b <= a {
                return Err("stop time must be after start time".into());
            }
        }
        Ok(s)
    }

    /// New downloads may start now. Running ones are never killed by the window.
    pub fn may_start_at(&self, now: DateTime<Local>) -> bool {
        self.start_at.is_none_or(|a| now >= a) && self.stop_at.is_none_or(|b| now < b)
    }

    pub fn may_start(&self) -> bool {
        self.may_start_at(Local::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn window() {
        let s = Schedule::from_strings("2030-01-01 10:00", "2030-01-01 12:00").unwrap();
        let at = |h| Local.with_ymd_and_hms(2030, 1, 1, h, 0, 0).unwrap();
        assert!(!s.may_start_at(at(9)));
        assert!(s.may_start_at(at(10)));
        assert!(!s.may_start_at(at(12)));
        assert!(Schedule::from_strings("2030-01-01 12:00", "2030-01-01 10:00").is_err());
        assert!(Schedule::from_strings("bad", "").is_err());
        assert!(Schedule::from_strings("", "").unwrap().may_start());
    }
}
