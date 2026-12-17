use std::time::{Duration, SystemTime};

/// Bounded retry policy for idempotent HTTP download requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Total attempts, including the first request. Zero is normalized to one.
    pub max_attempts: u32,
    /// Delay before the second attempt.
    pub base_delay: Duration,
    /// Upper bound for exponential backoff.
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_delay: Duration::from_millis(500),
            max_delay: Duration::from_secs(8),
        }
    }
}

impl RetryPolicy {
    pub const fn attempts(self) -> u32 {
        if self.max_attempts == 0 {
            1
        } else {
            self.max_attempts
        }
    }

    /// Calculate deterministic exponential backoff for a failed attempt.
    /// Attempt 1 is the first retry and receives the base delay.
    pub fn delay_before_retry(self, failed_attempt: u32) -> Duration {
        if failed_attempt == 0 {
            return Duration::ZERO;
        }
        let shift = failed_attempt.saturating_sub(1).min(31);
        let multiplier = 1_u32 << shift;
        self.base_delay
            .saturating_mul(multiplier)
            .min(self.max_delay)
    }

    pub fn retries_status(self, status: reqwest::StatusCode) -> bool {
        matches!(status.as_u16(), 408 | 425 | 429 | 500 | 502 | 503 | 504)
    }

    pub fn retries_error(self, error: &reqwest::Error) -> bool {
        error.is_timeout() || error.is_connect()
    }

    /// Honor delta-seconds or HTTP-date Retry-After values, capped by max_delay.
    pub fn delay_for_response(
        self,
        headers: &reqwest::header::HeaderMap,
        failed_attempt: u32,
    ) -> Duration {
        headers
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| parse_retry_after(value, SystemTime::now()))
            .map(|delay| delay.min(self.max_delay))
            .unwrap_or_else(|| self.delay_before_retry(failed_attempt))
    }
}

fn parse_retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    let value = value.trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }

    let retry_at = httpdate::parse_http_date(value).ok()?;
    Some(retry_at.duration_since(now).unwrap_or(Duration::ZERO))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_three_bounded_attempts() {
        let policy = RetryPolicy::default();
        assert_eq!(policy.attempts(), 3);
        assert_eq!(policy.delay_before_retry(1), Duration::from_millis(500));
        assert_eq!(policy.delay_before_retry(2), Duration::from_secs(1));
        assert_eq!(policy.delay_before_retry(3), Duration::from_secs(2));
    }

    #[test]
    fn normalizes_zero_attempts_and_caps_backoff() {
        let policy = RetryPolicy {
            max_attempts: 0,
            base_delay: Duration::from_secs(3),
            max_delay: Duration::from_secs(5),
        };
        assert_eq!(policy.attempts(), 1);
        assert_eq!(policy.delay_before_retry(1), Duration::from_secs(3));
        assert_eq!(policy.delay_before_retry(2), Duration::from_secs(5));
        assert_eq!(policy.delay_before_retry(32), Duration::from_secs(5));
        assert_eq!(policy.delay_before_retry(0), Duration::ZERO);
    }

    #[test]
    fn honors_numeric_retry_after_with_a_safe_cap() {
        let policy = RetryPolicy::default();
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::RETRY_AFTER, "4".parse().unwrap());
        assert_eq!(
            policy.delay_for_response(&headers, 1),
            Duration::from_secs(4)
        );
        headers.insert(reqwest::header::RETRY_AFTER, "30".parse().unwrap());
        assert_eq!(
            policy.delay_for_response(&headers, 1),
            Duration::from_secs(8)
        );
        headers.insert(reqwest::header::RETRY_AFTER, "invalid".parse().unwrap());
        assert_eq!(
            policy.delay_for_response(&headers, 2),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn parses_http_date_retry_after_values() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let retry_at = now + Duration::from_secs(5);
        let header = httpdate::fmt_http_date(retry_at);
        assert_eq!(
            parse_retry_after(&header, now),
            Some(Duration::from_secs(5))
        );
        assert_eq!(parse_retry_after(&header, retry_at), Some(Duration::ZERO));
        assert_eq!(parse_retry_after("not a date", now), None);
    }

    #[test]
    fn classifies_transient_http_statuses() {
        let policy = RetryPolicy::default();
        for code in [408, 425, 429, 500, 502, 503, 504] {
            assert!(policy.retries_status(reqwest::StatusCode::from_u16(code).unwrap()));
        }
        for code in [200, 206, 301, 400, 401, 403, 404, 416] {
            assert!(!policy.retries_status(reqwest::StatusCode::from_u16(code).unwrap()));
        }
    }
}
