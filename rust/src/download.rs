use anyhow::{bail, Result};

/// Lifecycle of a single download task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Queued,
    Connecting,
    Downloading,
    Finalizing,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadState {
    /// Validate and apply a lifecycle transition.
    pub fn transition(self, next: Self) -> Result<Self> {
        use DownloadState::{
            Cancelled, Completed, Connecting, Downloading, Failed, Finalizing, Queued,
        };

        let allowed = matches!(
            (self, next),
            (Queued, Connecting)
                | (Queued, Cancelled)
                | (Queued, Failed)
                | (Connecting, Downloading)
                | (Connecting, Cancelled)
                | (Connecting, Failed)
                | (Downloading, Finalizing)
                | (Downloading, Cancelled)
                | (Downloading, Failed)
                | (Finalizing, Completed)
                | (Finalizing, Failed)
        );

        if !allowed {
            bail!("Invalid download state transition: {self:?} -> {next:?}");
        }
        Ok(next)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::Connecting => "Connecting",
            Self::Downloading => "Downloading",
            Self::Finalizing => "Finalizing",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }
}

/// Byte-accurate progress snapshot for a single transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadProgress {
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
}

impl DownloadProgress {
    pub const fn new(total_bytes: Option<u64>) -> Self {
        Self {
            received_bytes: 0,
            total_bytes,
        }
    }

    pub fn record(&mut self, bytes: u64) -> Result<()> {
        self.received_bytes = self
            .received_bytes
            .checked_add(bytes)
            .ok_or_else(|| anyhow::anyhow!("Download byte counter overflow"))?;
        Ok(())
    }

    pub fn percent(&self) -> Option<f64> {
        let total = self.total_bytes.filter(|total| *total > 0)?;
        Some((self.received_bytes as f64 * 100.0 / total as f64).min(100.0))
    }

    pub fn remaining_bytes(&self) -> Option<u64> {
        self.total_bytes
            .map(|total| total.saturating_sub(self.received_bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_download_lifecycle() {
        let state = DownloadState::Queued
            .transition(DownloadState::Connecting)
            .unwrap()
            .transition(DownloadState::Downloading)
            .unwrap()
            .transition(DownloadState::Finalizing)
            .unwrap()
            .transition(DownloadState::Completed)
            .unwrap();

        assert_eq!(state, DownloadState::Completed);
        assert_eq!(state.label(), "Completed");
    }

    #[test]
    fn allows_cancellation_before_completion() {
        assert_eq!(
            DownloadState::Downloading
                .transition(DownloadState::Cancelled)
                .unwrap(),
            DownloadState::Cancelled
        );
    }

    #[test]
    fn rejects_invalid_state_transitions() {
        assert!(
            DownloadState::Queued
                .transition(DownloadState::Completed)
                .is_err()
        );
        assert!(
            DownloadState::Completed
                .transition(DownloadState::Downloading)
                .is_err()
        );
    }

    #[test]
    fn tracks_known_and_unknown_total_progress() {
        let mut progress = DownloadProgress::new(Some(200));
        progress.record(50).unwrap();
        assert_eq!(progress.received_bytes, 50);
        assert_eq!(progress.percent(), Some(25.0));
        assert_eq!(progress.remaining_bytes(), Some(150));

        let mut unknown = DownloadProgress::new(None);
        unknown.record(12).unwrap();
        assert_eq!(unknown.percent(), None);
        assert_eq!(unknown.remaining_bytes(), None);
    }

    #[test]
    fn clamps_progress_percentage_and_remaining_bytes() {
        let mut progress = DownloadProgress::new(Some(10));
        progress.record(12).unwrap();
        assert_eq!(progress.percent(), Some(100.0));
        assert_eq!(progress.remaining_bytes(), Some(0));
    }

    #[test]
    fn zero_length_total_has_no_percentage() {
        let progress = DownloadProgress::new(Some(0));
        assert_eq!(progress.percent(), None);
    }
}
