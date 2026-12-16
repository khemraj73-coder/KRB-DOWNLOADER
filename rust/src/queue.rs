use anyhow::{Context, Result, bail};

use crate::{download::DownloadState, settings::AppSettings};

/// Maximum supported number of simultaneous downloads.
pub const MAX_CONCURRENT_DOWNLOADS: usize = 16;

/// One item tracked by the in-memory scheduler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    pub id: String,
    pub state: DownloadState,
}

/// Outcome reported by one completed worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueOutcome {
    pub id: String,
    pub succeeded: bool,
    pub error: Option<String>,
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

    /// Construct the scheduler using the persisted application preference.
    pub fn from_settings(settings: &AppSettings) -> Result<Self> {
        settings.validate()?;
        Self::new(usize::from(settings.max_concurrent_downloads))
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

    /// Remove a job only while it is waiting; active and terminal jobs retain
    /// their lifecycle record and cannot be silently discarded.
    pub fn remove_queued(&mut self, id: &str) -> Result<QueueItem> {
        let index = self
            .items
            .iter()
            .position(|item| item.id == id)
            .ok_or_else(|| anyhow::anyhow!("Unknown queue item ID: {id}"))?;
        if self.items[index].state != DownloadState::Queued {
            bail!("Only queued items can be removed");
        }
        Ok(self.items.remove(index))
    }

    /// Move a waiting item to another waiting position (zero-based).
    /// Active and terminal jobs are never reordered.
    pub fn move_queued(&mut self, id: &str, new_position: usize) -> Result<()> {
        let old_position = self
            .items
            .iter()
            .position(|item| item.id == id)
            .ok_or_else(|| anyhow::anyhow!("Unknown queue item ID: {id}"))?;
        if self.items[old_position].state != DownloadState::Queued {
            bail!("Only queued items can be reordered");
        }
        let queued_count = self
            .items
            .iter()
            .filter(|item| item.state == DownloadState::Queued)
            .count();
        if new_position >= queued_count {
            bail!("Queue position is out of range");
        }
        let item = self.items.remove(old_position);
        let queued_indices: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, queued)| (queued.state == DownloadState::Queued).then_some(index))
            .collect();
        let insert_at = queued_indices
            .get(new_position)
            .copied()
            .unwrap_or(self.items.len());
        self.items.insert(insert_at, item);
        Ok(())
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

    /// Execute queued jobs with bounded concurrency.
    ///
    /// The supplied worker performs the actual job (for downloads, call the
    /// downloader engine here). The scheduler owns FIFO admission and terminal
    /// state updates. A fresh queue should be used for each invocation.
    pub async fn run_workers<F, Fut>(&mut self, worker: F) -> Vec<QueueOutcome>
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = Result<()>>,
    {
        let (_cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
        self.run_workers_with_cancellation(worker, cancel_rx).await
    }

    /// Execute jobs with bounded concurrency and cooperative cancellation.
    /// Once cancellation is signalled, no queued work is started; active workers
    /// are given the same signal and must checkpoint/clean up before returning.
    pub async fn run_workers_with_cancellation<F, Fut>(
        &mut self,
        worker: F,
        cancellation: tokio::sync::watch::Receiver<bool>,
    ) -> Vec<QueueOutcome>
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = Result<()>>,
    {
        use futures_util::stream::{FuturesUnordered, StreamExt};

        let mut running = FuturesUnordered::new();
        let mut outcomes = Vec::new();

        loop {
            while running.len() < self.max_concurrent
                && !*cancellation.borrow()
                && !*paused.borrow()
            {
                let Ok(Some(id)) = self.start_next() else {
                    break;
                };
                if self.mark_downloading(&id).is_err() {
                    let _ = self.fail(&id);
                    outcomes.push(QueueOutcome {
                        id,
                        succeeded: false,
                        error: Some("Invalid queue worker transition".to_owned()),
                    });
                    continue;
                }
                let task_id = id.clone();
                let task = worker(id);
                running.push(async move { (task_id, task.await) });
            }

            if *cancellation.borrow() {
                for item in &mut self.items {
                    if item.state == DownloadState::Queued {
                        item.state = DownloadState::Cancelled;
                        outcomes.push(QueueOutcome {
                            id: item.id.clone(),
                            succeeded: false,
                            error: Some("cancelled by user".to_owned()),
                        });
                    }
                }
            }

            if running.is_empty()
                && self.items.iter().any(|item| item.state == DownloadState::Queued)
                && *paused.borrow()
                && !*cancellation.borrow()
            {
                tokio::select! {
                    result = paused.changed() => {
                        result.context("Pause control channel closed")?;
                    }
                    result = cancellation.changed() => {
                        result.context("Cancellation channel closed")?;
                    }
                }
                continue;
            }

            if running.is_empty()
                && self.items.iter().any(|item| item.state == DownloadState::Queued)
                && *paused.borrow()
                && !*cancellation.borrow()
            {
                tokio::select! {
                    result = paused.changed() => {
                        result.context("Pause control channel closed")?;
                    }
                    result = cancellation.changed() => {
                        result.context("Cancellation channel closed")?;
                    }
                }
                continue;
            }

            let Some((id, result)) = running.next().await else {
                break;
            };
            match result {
                Ok(()) => {
                    let completion = self.complete(&id);
                    outcomes.push(QueueOutcome {
                        id,
                        succeeded: completion.is_ok(),
                        error: completion.err().map(|error| error.to_string()),
                    });
                }
                Err(error) if *cancellation.borrow() => {
                    let transition = self.cancel(&id);
                    outcomes.push(QueueOutcome {
                        id,
                        succeeded: false,
                        error: Some(match transition {
                            Ok(()) => "cancelled by user".to_owned(),
                            Err(state_error) => {
                                format!("{}; state update failed: {state_error}", error)
                            }
                        }),
                    });
                }
                Err(error) => {
                    let message = error.to_string();
                    let transition = self.fail(&id);
                    outcomes.push(QueueOutcome {
                        id,
                        succeeded: false,
                        error: Some(match transition {
                            Ok(()) => message,
                            Err(state_error) => {
                                format!("{message}; state update failed: {state_error}")
                            }
                        }),
                    });
                }
            }
        }

        outcomes
    }

    /// Execute workers while durably checkpointing queue lifecycle changes.
    ///
    /// Checkpoint failures are remembered but do not abort active transfers;
    /// all running workers are allowed to finish their own safe cancellation
    /// or resume handling before the error is returned.
    pub async fn run_workers_with_cancellation_and_checkpoint<F, Fut, C>(
        &mut self,
        worker: F,
        cancellation: tokio::sync::watch::Receiver<bool>,
        checkpoint: C,
    ) -> Result<Vec<QueueOutcome>>
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = Result<()>>,
        C: FnMut(&Self) -> Result<()>,
    {
        let (_pause_tx, pause_rx) = tokio::sync::watch::channel(false);
        self.run_workers_with_pause_and_checkpoint(worker, cancellation, pause_rx, checkpoint)
            .await
    }

    /// Pause queue admission while allowing already-running transfers to finish.
    /// The scheduler waits for a resume signal before starting the next queued item.
    pub async fn run_workers_with_pause_and_checkpoint<F, Fut, C>(
        &mut self,
        worker: F,
        cancellation: tokio::sync::watch::Receiver<bool>,
        mut paused: tokio::sync::watch::Receiver<bool>,
        mut checkpoint: C,
    ) -> Result<Vec<QueueOutcome>>
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = Result<()>>,
        C: FnMut(&Self) -> Result<()>,
    {
        use futures_util::stream::{FuturesUnordered, StreamExt};

        let mut checkpoint_error = checkpoint(self).err();
        let mut running = FuturesUnordered::new();
        let mut outcomes = Vec::new();

        loop {
            while running.len() < self.max_concurrent
                && !*cancellation.borrow()
                && !*paused.borrow()
            {
                let Ok(Some(id)) = self.start_next() else {
                    break;
                };
                if self.mark_downloading(&id).is_err() {
                    let _ = self.fail(&id);
                    outcomes.push(QueueOutcome {
                        id,
                        succeeded: false,
                        error: Some("Invalid queue worker transition".to_owned()),
                    });
                    if let Err(error) = checkpoint(self) {
                        checkpoint_error.get_or_insert(error);
                    }
                    continue;
                }
                if let Err(error) = checkpoint(self) {
                    checkpoint_error.get_or_insert(error);
                }
                let task_id = id.clone();
                let task = worker(id);
                running.push(async move { (task_id, task.await) });
            }

            if *cancellation.borrow() {
                let mut changed = false;
                for item in &mut self.items {
                    if item.state == DownloadState::Queued {
                        item.state = DownloadState::Cancelled;
                        changed = true;
                        outcomes.push(QueueOutcome {
                            id: item.id.clone(),
                            succeeded: false,
                            error: Some("cancelled by user".to_owned()),
                        });
                    }
                }
                if changed {
                    if let Err(error) = checkpoint(self) {
                        checkpoint_error.get_or_insert(error);
                    }
                }
            }

            let Some((id, result)) = running.next().await else {
                break;
            };
            match result {
                Ok(()) => {
                    let completion = self.complete(&id);
                    outcomes.push(QueueOutcome {
                        id,
                        succeeded: completion.is_ok(),
                        error: completion.err().map(|error| error.to_string()),
                    });
                }
                Err(error) if *cancellation.borrow() => {
                    let transition = self.cancel(&id);
                    outcomes.push(QueueOutcome {
                        id,
                        succeeded: false,
                        error: Some(match transition {
                            Ok(()) => "cancelled by user".to_owned(),
                            Err(state_error) => {
                                format!("{error}; state update failed: {state_error}")
                            }
                        }),
                    });
                }
                Err(error) => {
                    let message = error.to_string();
                    let transition = self.fail(&id);
                    outcomes.push(QueueOutcome {
                        id,
                        succeeded: false,
                        error: Some(match transition {
                            Ok(()) => message,
                            Err(state_error) => {
                                format!("{message}; state update failed: {state_error}")
                            }
                        }),
                    });
                }
            }
            if let Err(error) = checkpoint(self) {
                checkpoint_error.get_or_insert(error);
            }
        }

        if let Some(error) = checkpoint_error {
            return Err(error).context("Could not persist download queue state");
        }
        Ok(outcomes)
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

    #[tokio::test]
    async fn runs_workers_with_the_configured_concurrency_bound() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;

        let mut queue = DownloadQueue::new(2).unwrap();
        for id in ["a", "b", "c", "d", "e"] {
            queue.enqueue(id).unwrap();
        }

        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let worker = {
            let active = Arc::clone(&active);
            let peak = Arc::clone(&peak);
            move |_id: String| {
                let active = Arc::clone(&active);
                let peak = Arc::clone(&peak);
                async move {
                    let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    active.fetch_sub(1, Ordering::SeqCst);
                    Ok(())
                }
            }
        };

        let outcomes = queue.run_workers(worker).await;
        assert_eq!(outcomes.len(), 5);
        assert!(outcomes.iter().all(|outcome| outcome.succeeded));
        assert_eq!(peak.load(Ordering::SeqCst), 2);
        assert_eq!(queue.active_count(), 0);
        assert!(
            queue
                .items()
                .iter()
                .all(|item| item.state == DownloadState::Completed)
        );
    }

    #[tokio::test]
    async fn cancellation_stops_admission_and_marks_active_and_pending_jobs_cancelled() {
        use std::time::Duration;

        let mut queue = DownloadQueue::new(2).unwrap();
        for id in ["a", "b", "c", "d", "e"] {
            queue.enqueue(id).unwrap();
        }

        let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
        let trigger = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            let _ = cancel_tx.send(true);
        });
        let worker_cancel = cancel_rx.clone();
        let outcomes = queue
            .run_workers_with_cancellation(
                move |_id| {
                    let mut cancellation = worker_cancel.clone();
                    async move {
                        tokio::select! {
                            _ = tokio::time::sleep(Duration::from_secs(1)) => Ok(()),
                            changed = cancellation.changed() => {
                                changed?;
                                bail!("cancelled by user");
                            }
                        }
                    }
                },
                cancel_rx,
            )
            .await;
        trigger.await.unwrap();

        assert_eq!(outcomes.len(), 5);
        assert!(outcomes.iter().all(|outcome| !outcome.succeeded));
        assert!(
            outcomes
                .iter()
                .all(|outcome| { outcome.error.as_deref() == Some("cancelled by user") })
        );
        assert!(
            queue
                .items()
                .iter()
                .all(|item| { item.state == DownloadState::Cancelled })
        );
        assert_eq!(queue.active_count(), 0);
    }

    #[tokio::test]
    async fn records_worker_errors_and_continues_the_queue() {
        let mut queue = DownloadQueue::new(1).unwrap();
        queue.enqueue("bad").unwrap();
        queue.enqueue("good").unwrap();

        let outcomes = queue
            .run_workers(|id| async move {
                if id == "bad" {
                    bail!("simulated worker failure");
                }
                Ok(())
            })
            .await;

        assert_eq!(outcomes.len(), 2);
        assert!(!outcomes[0].succeeded);
        assert!(outcomes[0].error.as_deref().unwrap().contains("simulated"));
        assert!(outcomes[1].succeeded);
        assert_eq!(queue.get("bad").unwrap().state, DownloadState::Failed);
        assert_eq!(queue.get("good").unwrap().state, DownloadState::Completed);
    }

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
    fn scheduler_uses_validated_persisted_concurrency_preference() {
        let settings = AppSettings {
            max_concurrent_downloads: 5,
            ..AppSettings::default()
        };
        let queue = DownloadQueue::from_settings(&settings).unwrap();
        assert_eq!(queue.max_concurrent(), 5);

        let invalid = AppSettings {
            max_concurrent_downloads: 0,
            ..AppSettings::default()
        };
        assert!(DownloadQueue::from_settings(&invalid).is_err());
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
    fn removes_and_reorders_only_waiting_items() {
        let mut queue = DownloadQueue::new(1).unwrap();
        queue.enqueue("a").unwrap();
        queue.enqueue("b").unwrap();
        queue.enqueue("c").unwrap();
        queue.start_next().unwrap(); // a is active and remains pinned first

        queue.move_queued("c", 0).unwrap();
        assert_eq!(queue.items()[0].id, "a");
        assert_eq!(queue.items()[1].id, "c");
        assert_eq!(queue.items()[2].id, "b");

        let removed = queue.remove_queued("c").unwrap();
        assert_eq!(removed.id, "c");
        assert!(queue.get("c").is_none());
        assert!(queue.remove_queued("a").is_err());
        assert!(queue.move_queued("a", 0).is_err());
        assert!(queue.move_queued("b", 1).is_err());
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

    #[tokio::test]
    async fn checkpoint_runner_persists_active_and_terminal_transitions() {
        let mut queue = DownloadQueue::new(2).unwrap();
        for id in ["a", "b", "c"] {
            queue.enqueue(id).unwrap();
        }
        let (_cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
        let mut active_counts = Vec::new();

        let outcomes = queue
            .run_workers_with_cancellation_and_checkpoint(
                |_id| async { Ok(()) },
                cancel_rx,
                |snapshot| {
                    active_counts.push(snapshot.active_count());
                    Ok(())
                },
            )
            .await
            .unwrap();

        assert_eq!(outcomes.len(), 3);
        assert!(outcomes.iter().all(|outcome| outcome.succeeded));
        assert!(active_counts.len() >= 4);
        assert!(active_counts.iter().any(|count| *count > 0));
        assert_eq!(active_counts.last(), Some(&0));
        assert!(
            queue
                .items()
                .iter()
                .all(|item| item.state == DownloadState::Completed)
        );
    }

    #[tokio::test]
    async fn pause_signal_stops_new_queue_admissions_until_resumed() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };

        let mut queue = DownloadQueue::new(1).unwrap();
        queue.enqueue("first").unwrap();
        queue.enqueue("second").unwrap();
        let (_cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
        let (pause_tx, pause_rx) = tokio::sync::watch::channel(true);
        let started = Arc::new(AtomicUsize::new(0));
        let worker_started = started.clone();

        let runner = tokio::spawn(async move {
            queue
                .run_workers_with_pause_and_checkpoint(
                    move |_id| {
                        worker_started.fetch_add(1, Ordering::SeqCst);
                        async { Ok(()) }
                    },
                    cancel_rx,
                    pause_rx,
                    |_snapshot| Ok(()),
                )
                .await
        });

        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert_eq!(started.load(Ordering::SeqCst), 0);
        pause_tx.send(false).unwrap();

        let outcomes = runner.await.unwrap().unwrap();
        assert_eq!(outcomes.len(), 2);
        assert!(outcomes.iter().all(|outcome| outcome.succeeded));
        assert_eq!(started.load(Ordering::SeqCst), 2);
    }

}
