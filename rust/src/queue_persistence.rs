//! Durable queue snapshots for restoring pending work after an app restart.
//!
//! Only pending jobs are stored. On restore, interrupted active jobs return to
//! the queued state; the downloader's validated partial-file checkpoint is
//! responsible for safely resuming bytes when the worker starts again.

use anyhow::Result;

use crate::{download::DownloadState, queue::DownloadQueue, storage::Storage};

const QUEUE_SETTING_KEY: &str = "download.pending_queue.v1";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
struct QueueSnapshot {
    max_concurrent: usize,
    pending_ids: Vec<String>,
}

/// Persist queued and active job IDs in FIFO order.
///
/// Credentials and source URLs are deliberately not copied into this snapshot;
/// the download history and resume metadata have their own privacy safeguards.
pub fn save_pending_queue(queue: &DownloadQueue, storage: &Storage) -> Result<()> {
    let snapshot = QueueSnapshot {
        max_concurrent: queue.max_concurrent(),
        pending_ids: queue
            .items()
            .iter()
            .filter(|item| {
                matches!(
                    item.state,
                    DownloadState::Queued
                        | DownloadState::Connecting
                        | DownloadState::Downloading
                        | DownloadState::Finalizing
                )
            })
            .map(|item| item.id.clone())
            .collect(),
    };
    storage.set_setting(QUEUE_SETTING_KEY, &snapshot)
}

/// Restore a saved queue. Active jobs are intentionally re-queued so no
/// in-flight task is falsely reported as active after a process restart.
pub fn restore_pending_queue(storage: &Storage) -> Result<Option<DownloadQueue>> {
    let Some(snapshot) = storage.get_setting::<QueueSnapshot>(QUEUE_SETTING_KEY)? else {
        return Ok(None);
    };

    let mut queue = DownloadQueue::new(snapshot.max_concurrent)?;
    for id in snapshot.pending_ids {
        queue.enqueue(id)?;
    }
    Ok(Some(queue))
}

/// Delete the saved pending-queue snapshot after the user clears the queue.
pub fn clear_pending_queue(storage: &Storage) -> Result<()> {
    storage.delete_setting(QUEUE_SETTING_KEY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn database_path() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "krb-queue-snapshot-{}-{nonce}.sqlite3",
            std::process::id()
        ))
    }

    #[test]
    fn restores_pending_jobs_in_fifo_order_and_recovers_active_jobs_as_queued() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        let mut queue = DownloadQueue::new(2).unwrap();
        queue.enqueue("first").unwrap();
        queue.enqueue("second").unwrap();
        queue.enqueue("third").unwrap();
        let first = queue.start_next().unwrap().unwrap();
        queue.mark_downloading(&first).unwrap();
        let second = queue.start_next().unwrap().unwrap();
        queue.cancel(&second).unwrap();

        save_pending_queue(&queue, &storage).unwrap();
        let restored = restore_pending_queue(&storage).unwrap().unwrap();
        assert_eq!(restored.max_concurrent(), 2);
        assert_eq!(restored.items().len(), 2);
        assert_eq!(restored.items()[0].id, "first");
        assert_eq!(restored.items()[0].state, DownloadState::Queued);
        assert_eq!(restored.items()[1].id, "third");
        assert_eq!(restored.items()[1].state, DownloadState::Queued);

        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn clearing_snapshot_removes_saved_queue() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        let mut queue = DownloadQueue::new(1).unwrap();
        queue.enqueue("pending").unwrap();
        save_pending_queue(&queue, &storage).unwrap();
        assert!(restore_pending_queue(&storage).unwrap().is_some());

        clear_pending_queue(&storage).unwrap();
        assert!(restore_pending_queue(&storage).unwrap().is_none());
        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn returns_none_when_no_queue_snapshot_exists() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        assert!(restore_pending_queue(&storage).unwrap().is_none());
        drop(storage);
        let _ = std::fs::remove_file(&path);
    }
}
