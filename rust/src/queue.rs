use anyhow::{Result, bail};

use crate::download::DownloadState;

/// Maximum supported number of simultaneous downloads.
pub const MAX_CONCURRENT_DOWNLOADS: usize = 16;

/// One item tracked by the in-memory scheduler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    pub id: String,
    pub state: DownloadState,
}

/// FIFO scheduler for download work.
///
/// This module deliberately schedules jobs but does not perform network I/O.
/// A worker should call `start_next`, then report its lifecycle through
/// `mark_downloading`, `complete`, `fail`, or `cancel`.
#[derive(Debug, Clone)]
pub struct DownloadQueue {
    items: Vec<QueueItem>,
    max_concurrent: usize,
}

impl DownloadQueue {
    /// Create a queue with a validated concurrency limit (1..=16).
    pub fn new(max_concurrent: usize) -> Result<Self> {
        if !(1..=MAX_CONCURRENT_DOWNLOADS).contains(&max_concurrent) {
            bail!("Concurrent download limit must be between 1 and {MAX_CONCURRENT_DOWNLOADS}");
        }
        Ok(Self {
            items: Vec::new(),
            max_concurrent,
        })
    }

    pub fn max_concurrent(&self) -> usize {
        self.max_concurrent
    }

    /// Change the limit. Existing workers are never interrupted; lowering
    /// the limit simply prevents new work from starting until below the limit.
    pub fn set_max_concurrent(&mut self, limit: usize) -> Result<()> {
        if !(1..=MAX_CONCURRENT_DOWNLOADS).contains(&limit) {
            bail!("Concurrent download limit must be between 1 and {MAX_CONCURRENT_DOWNLOADS}");
        }
        self.max_concurrent = limit;
        Ok(())
    }

    pub fn items(&self) -> &[QueueItem] {
        &self.items
    }

    pub fn get(&self, id: &str) -> Option<&QueueItem> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn active_count(&self) -> usize {
        self.items
            .iter()
            .filter(|item| {
                matches!(
                    item.state,
                    DownloadState::Connecting
                        | DownloadState::Downloading
                        | DownloadState::Finalizing
                )
            })
            .count()
    }

    /// Add a job to the FIFO tail. IDs remain reserved for the queue lifetime,
    /// including after a job reaches a terminal state.
    pub fn enqueue(&mut self, id: impl Into<String>) -> Result<()> {
        let id = id.into();
        if id.trim().is_empty() {
            bail!("Queue item ID cannot be empty");
        }
        if self.items.iter().any(|item| item.id == id) {
            bail!("Duplicate queue item ID: {id}");
        }
        self.items.push(QueueItem {
            id,
            state: DownloadState::Queued,
        });
        Ok(())
    }

    /// Start the oldest queued item if a worker slot is available.
    pub fn start_next(&mut self) -> Result<Option<String>> {
        if self.active_count() >= self.max_concurrent {
            return Ok(None);
        }
        let Some(item) = self
            .items
            .iter_mut()
            .find(|item| item.state == DownloadState::Queued)
        else {
            return Ok(None);
        };
        item.state = item.state.transition(DownloadState::Connecting)?;
        Ok(Some(item.id.clone()))
    }

    pub fn mark_downloading(&mut self, id: &str) -> Result<()> {
        let item = self.item_mut(id)?;
        item.state = item.state.transition(DownloadState::Downloading)?;
        Ok(())
    }

    pub fn complete(&mut self, id: &str) -> Result<()> {
        let item = self.item_mut(id)?;
        let finalizing = item.state.transition(DownloadState::Finalizing)?;
        item.state = finalizing.transition(DownloadState::Completed)?;
        Ok(())
    }

    pub fn fail(&mut self, id: &str) -> Result<()> {
        let item = self.item_mut(id)?;
        item.state = item.state.transition(DownloadState::Failed)?;
        Ok(())
    }

    pub fn cancel(&mut self, id: &str) -> Result<()> {
        let item = self.item_mut(id)?;
        item.state = item.state.transition(DownloadState::Cancelled)?;
        Ok(())
    }

    fn item_mut(&mut self, id: &str) -> Result<&mut QueueItem> {
        self.items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| anyhow::anyhow!("Unknown queue item ID: {id}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_fifo_and_concurrency_limit() {
        let mut queue = DownloadQueue::new(2).unwrap();
        queue.enqueue("a").unwrap();
        queue.enqueue("b").unwrap();
        queue.enqueue("c").unwrap();

        assert_eq!(queue.start_next().unwrap().as_deref(), Some("a"));
        assert_eq!(queue.start_next().unwrap().as_deref(), Some("b"));
        assert_eq!(queue.start_next().unwrap(), None);
        assert_eq!(queue.active_count(), 2);

        queue.mark_downloading("a").unwrap();
        queue.complete("a").unwrap();
        assert_eq!(queue.start_next().unwrap().as_deref(), Some("c"));
        assert_eq!(queue.active_count(), 2);
    }

    #[test]
    fn lowering_limit_does_not_preempt_running_jobs() {
        let mut queue = DownloadQueue::new(3).unwrap();
        for id in ["a", "b", "c", "d"] {
            queue.enqueue(id).unwrap();
        }
        for _ in 0..3 {
            queue.start_next().unwrap();
        }

        queue.mark_downloading("a").unwrap();
        queue.set_max_concurrent(1).unwrap();
        assert_eq!(queue.active_count(), 3);
        assert_eq!(queue.start_next().unwrap(), None);
        queue.cancel("b").unwrap();
        queue.cancel("c").unwrap();
        assert_eq!(queue.start_next().unwrap(), None);
        queue.complete("a").unwrap();
        assert_eq!(queue.start_next().unwrap().as_deref(), Some("d"));
    }

    #[test]
    fn rejects_invalid_limits_empty_ids_and_duplicates() {
        assert!(DownloadQueue::new(0).is_err());
        assert!(DownloadQueue::new(17).is_err());

        let mut queue = DownloadQueue::new(1).unwrap();
        assert!(queue.enqueue("  ").is_err());
        queue.enqueue("same").unwrap();
        assert!(queue.enqueue("same").is_err());
        assert!(queue.set_max_concurrent(0).is_err());
    }

    #[test]
    fn cancellation_and_failure_release_worker_slots() {
        let mut queue = DownloadQueue::new(1).unwrap();
        queue.enqueue("cancel-me").unwrap();
        queue.enqueue("fail-me").unwrap();

        queue.start_next().unwrap();
        queue.cancel("cancel-me").unwrap();
        assert_eq!(queue.active_count(), 0);

        assert_eq!(queue.start_next().unwrap().as_deref(), Some("fail-me"));
        queue.fail("fail-me").unwrap();
        assert_eq!(queue.active_count(), 0);
        assert_eq!(queue.get("fail-me").unwrap().state, DownloadState::Failed);
    }

    #[test]
    fn rejects_invalid_worker_transitions_and_unknown_ids() {
        let mut queue = DownloadQueue::new(1).unwrap();
        queue.enqueue("job").unwrap();
        assert!(queue.mark_downloading("missing").is_err());
        assert!(queue.complete("job").is_err());
        assert!(queue.cancel("job").is_ok());
        assert!(queue.mark_downloading("job").is_err());
    }
}
