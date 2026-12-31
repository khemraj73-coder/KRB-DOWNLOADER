// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant};

/// Asynchronous token-bucket rate limiter shared across concurrent download segments.
#[derive(Clone)]
pub struct TokenBucket {
    inner: Arc<Mutex<BucketState>>,
}

struct BucketState {
    rate_bps: u64,
    tokens: f64,
    capacity: f64,
    last_refill: Instant,
}

impl TokenBucket {
    /// Create a limiter. `rate_bps == 0` means unlimited throughput.
    pub fn new(rate_bps: u64) -> Self {
        let cap = if rate_bps == 0 {
            0.0
        } else {
            (rate_bps as f64).max(65_536.0)
        };
        Self {
            inner: Arc::new(Mutex::new(BucketState {
                rate_bps,
                tokens: cap,
                capacity: cap,
                last_refill: Instant::now(),
            })),
        }
    }

    pub async fn set_rate(&self, rate_bps: u64) {
        let mut s = self.inner.lock().await;
        s.rate_bps = rate_bps;
        s.capacity = if rate_bps == 0 {
            0.0
        } else {
            (rate_bps as f64).max(65_536.0)
        };
        s.tokens = s.tokens.min(s.capacity);
        s.last_refill = Instant::now();
    }

    /// Wait until `bytes` tokens are available. Returns immediately if unlimited.
    pub async fn consume(&self, bytes: u64) {
        loop {
            let sleep_for = {
                let mut s = self.inner.lock().await;
                if s.rate_bps == 0 {
                    return;
                }
                let now = Instant::now();
                let elapsed = now.duration_since(s.last_refill).as_secs_f64();
                s.last_refill = now;
                s.tokens = (s.tokens + elapsed * s.rate_bps as f64).min(s.capacity);

                let needed = bytes as f64;
                if s.tokens >= needed {
                    s.tokens -= needed;
                    return;
                }
                let deficit = needed - s.tokens;
                Duration::from_secs_f64(deficit / s.rate_bps as f64)
            };
            tokio::time::sleep(sleep_for.min(Duration::from_millis(250))).await;
        }
    }
}
