// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Global token-bucket speed limiter shared by every connection.
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct SpeedLimiter {
    inner: Mutex<Bucket>,
}

#[derive(Debug)]
struct Bucket {
    rate: u64, // bytes per second, 0 = unlimited
    tokens: f64,
    last: Instant,
}

impl SpeedLimiter {
    pub fn new(rate: u64) -> Self {
        Self {
            inner: Mutex::new(Bucket {
                rate,
                tokens: rate as f64,
                last: Instant::now(),
            }),
        }
    }

    pub fn set_rate(&self, rate: u64) {
        let mut b = self.inner.lock().unwrap();
        b.rate = rate;
        b.tokens = b.tokens.min(rate as f64);
        b.last = Instant::now();
    }

    pub fn rate(&self) -> u64 {
        self.inner.lock().unwrap().rate
    }

    /// Reserve `amount` bytes and return how long the caller must wait.
    pub fn reserve(&self, amount: usize) -> Duration {
        let mut b = self.inner.lock().unwrap();
        if b.rate == 0 {
            return Duration::ZERO;
        }
        let now = Instant::now();
        let elapsed = now.duration_since(b.last).as_secs_f64();
        b.last = now;
        let cap = b.rate as f64; // one second of burst
        b.tokens = (b.tokens + elapsed * b.rate as f64).min(cap);
        b.tokens -= amount as f64;
        if b.tokens >= 0.0 {
            Duration::ZERO
        } else {
            Duration::from_secs_f64(-b.tokens / b.rate as f64)
        }
    }

    pub async fn acquire(&self, amount: usize) {
        let wait = self.reserve(amount);
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unlimited_never_waits() {
        let l = SpeedLimiter::new(0);
        assert_eq!(l.reserve(10_000_000), Duration::ZERO);
    }
    #[test]
    fn limited_waits_proportionally() {
        let l = SpeedLimiter::new(1000);
        assert_eq!(l.reserve(1000), Duration::ZERO); // burst
        let w = l.reserve(500);
        assert!(
            w >= Duration::from_millis(450) && w <= Duration::from_millis(510),
            "{w:?}"
        );
        l.set_rate(0);
        assert_eq!(l.reserve(1), Duration::ZERO);
    }
}
