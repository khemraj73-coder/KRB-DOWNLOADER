// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use rand::Rng;
use std::time::Duration;

/// Bounded exponential backoff with jitter for automatic network recovery.
#[derive(Debug, Clone)]
pub struct RetryPolicy {
    pub max_retries: u32,
    pub base_delay: Duration,
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: 6,
            base_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(60),
        }
    }
}

impl RetryPolicy {
    pub fn backoff_delay(&self, attempt: u32, retry_after_secs: Option<u64>) -> Duration {
        if let Some(secs) = retry_after_secs {
            return Duration::from_secs(secs.min(self.max_delay.as_secs()));
        }
        let exp = 2u64.saturating_pow(attempt.min(10));
        let raw_ms = self.base_delay.as_millis() as u64 * exp;
        let capped_ms = raw_ms.min(self.max_delay.as_millis() as u64);
        let jitter = rand::thread_rng().gen_range(0..=(capped_ms / 4).max(1));
        Duration::from_millis(capped_ms.saturating_add(jitter))
    }

    pub fn is_retryable_status(status: u16) -> bool {
        matches!(status, 408 | 425 | 429 | 500 | 502 | 503 | 504)
    }
}

/// Parse HTTP `Retry-After` delta-seconds header.
pub fn parse_retry_after(header_value: Option<&str>) -> Option<u64> {
    header_value?.trim().parse::<u64>().ok()
}
