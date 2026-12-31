// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

//! Sliding-window and exponential moving average (EMA) speed meter plus
//! rolling 60-second history buffer for the live speed graph (parity with Python
//! `engine/speed.py` and `engine/metrics.py`).

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SpeedSnapshot {
    pub current_bps: f64,
    pub average_bps: f64,
    pub ema_bps: f64,
    pub eta_seconds: Option<f64>,
}

pub struct SpeedMeter {
    window: Duration,
    alpha: f64,
    samples: VecDeque<(Instant, u64)>,
    total_bytes: u64,
    started: Instant,
    last_time: Instant,
    ema: f64,
}

impl SpeedMeter {
    pub fn new(window_secs: f64, ema_alpha: f64) -> Self {
        let now = Instant::now();
        Self {
            window: Duration::from_secs_f64(window_secs.max(0.1)),
            alpha: ema_alpha.clamp(0.01, 1.0),
            samples: VecDeque::new(),
            total_bytes: 0,
            started: now,
            last_time: now,
            ema: 0.0,
        }
    }

    pub fn add(&mut self, byte_count: u64) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_time).as_secs_f64();
        self.last_time = now;
        let instant_bps = if elapsed > 0.0 {
            byte_count as f64 / elapsed
        } else {
            0.0
        };
        self.ema = if self.ema == 0.0 {
            instant_bps
        } else {
            self.alpha * instant_bps + (1.0 - self.alpha) * self.ema
        };
        self.samples.push_back((now, byte_count));
        self.total_bytes = self.total_bytes.saturating_add(byte_count);
        self.trim(now);
    }

    fn trim(&mut self, now: Instant) {
        while let Some((t, _)) = self.samples.front() {
            if now.duration_since(*t) > self.window {
                self.samples.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn snapshot(&mut self, remaining_bytes: Option<u64>) -> SpeedSnapshot {
        let now = Instant::now();
        self.trim(now);
        let current_bps = if self.samples.len() >= 2 {
            let first = self.samples.front().unwrap().0;
            let last = self.samples.back().unwrap().0;
            let dur = last.duration_since(first).as_secs_f64();
            if dur > 0.0 {
                let bytes: u64 = self.samples.iter().skip(1).map(|(_, b)| *b).sum();
                bytes as f64 / dur
            } else {
                0.0
            }
        } else {
            0.0
        };
        let elapsed = now.duration_since(self.started).as_secs_f64().max(1e-9);
        let average_bps = self.total_bytes as f64 / elapsed;
        let eta_seconds = remaining_bytes.and_then(|rem| {
            if current_bps > 0.0 {
                Some(rem as f64 / current_bps)
            } else {
                None
            }
        });
        SpeedSnapshot {
            current_bps,
            average_bps,
            ema_bps: self.ema,
            eta_seconds,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SpeedPoint {
    pub elapsed_secs: f64,
    pub bytes_per_second: f64,
}

pub struct SpeedHistory {
    window: Duration,
    started: Instant,
    points: VecDeque<(Instant, f64)>,
}

impl SpeedHistory {
    pub fn new(window_secs: f64) -> Self {
        let now = Instant::now();
        Self {
            window: Duration::from_secs_f64(window_secs.max(1.0)),
            started: now,
            points: VecDeque::new(),
        }
    }

    pub fn add(&mut self, bytes_per_second: f64) {
        let now = Instant::now();
        self.points.push_back((now, bytes_per_second.max(0.0)));
        self.trim(now);
    }

    fn trim(&mut self, now: Instant) {
        while let Some((t, _)) = self.points.front() {
            if now.duration_since(*t) > self.window {
                self.points.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn snapshot(&mut self) -> Vec<SpeedPoint> {
        let now = Instant::now();
        self.trim(now);
        self.points
            .iter()
            .map(|(t, bps)| SpeedPoint {
                elapsed_secs: t.duration_since(self.started).as_secs_f64(),
                bytes_per_second: *bps,
            })
            .collect()
    }

    pub fn peak(&mut self) -> f64 {
        let now = Instant::now();
        self.trim(now);
        self.points
            .iter()
            .map(|(_, bps)| *bps)
            .fold(0.0_f64, f64::max)
    }
}
