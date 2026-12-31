// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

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

    /// Wait until `bytes` tokens are available. Debt model: tokens may go
    /// negative so a chunk larger than capacity can never deadlock.
    pub async fn consume(&self, bytes: u64) {
        let wait = {
            let mut s = self.inner.lock().await;
            if s.rate_bps == 0 {
                return;
            }
            let now = Instant::now();
            let elapsed = now.duration_since(s.last_refill).as_secs_f64();
            s.last_refill = now;
            s.tokens = (s.tokens + elapsed * s.rate_bps as f64).min(s.capacity);
            s.tokens -= bytes as f64;
            if s.tokens >= 0.0 {
                return;
            }
            Duration::from_secs_f64(-s.tokens / s.rate_bps as f64)
        };
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn chunk_larger_than_capacity_does_not_deadlock() {
        let bucket = TokenBucket::new(1_000_000);
        tokio::time::timeout(Duration::from_secs(2), bucket.consume(2_000_000))
            .await
            .expect("consume must complete");
    }
}
