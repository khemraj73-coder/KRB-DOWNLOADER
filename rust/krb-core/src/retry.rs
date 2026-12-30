// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Exponential backoff with full jitter.
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub struct Backoff {
    pub base: Duration,
    pub max: Duration,
    pub retries: u32,
}

impl Default for Backoff {
    fn default() -> Self {
        Self {
            base: Duration::from_millis(500),
            max: Duration::from_secs(30),
            retries: 5,
        }
    }
}

impl Backoff {
    /// Delay before retry number `attempt` (1-based). Deterministic upper bound, jittered below it.
    pub fn delay(&self, attempt: u32) -> Duration {
        let exp = self
            .base
            .saturating_mul(1u32 << attempt.saturating_sub(1).min(16));
        let cap = exp.min(self.max);
        // Cheap jitter without a RNG dependency: sub-second clock noise.
        let noise = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let frac = 0.5 + (noise % 1000) as f64 / 2000.0; // 0.5..1.0
        cap.mul_f64(frac)
    }

    /// A Retry-After header (seconds) overrides the computed delay, within `max`.
    pub fn delay_with_hint(&self, attempt: u32, retry_after: Option<u64>) -> Duration {
        match retry_after {
            Some(secs) => Duration::from_secs(secs).min(self.max),
            None => self.delay(attempt),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grows_and_caps() {
        let b = Backoff {
            base: Duration::from_millis(100),
            max: Duration::from_secs(1),
            retries: 5,
        };
        assert!(
            b.delay(1) <= Duration::from_millis(100) && b.delay(1) >= Duration::from_millis(50)
        );
        assert!(
            b.delay(3) <= Duration::from_millis(400) && b.delay(3) >= Duration::from_millis(200)
        );
        assert!(b.delay(30) <= Duration::from_secs(1));
        assert_eq!(b.delay_with_hint(1, Some(120)), Duration::from_secs(1));
    }
}
