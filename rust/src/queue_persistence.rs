//! Durable queue snapshots for restoring pending work after an app restart.
//!
//! Only pending jobs are stored. On restore, interrupted active jobs return to
//! the queued state; the downloader's validated partial-file checkpoint is
//! responsible for safely resuming bytes when the worker starts again.

use anyhow::Result;

use crate::{download::DownloadState, queue::DownloadQueue, storage::Storage};

const QUEUE_SETTING_KEY: &str = "download.pending_queue.v1";
const DOWNLOAD_JOBS_SETTING_KEY: &str = "download.pending_jobs.v1";
const MAX_PERSISTED_JOBS: usize = 1_000;
const MAX_PERSISTED_URL_LENGTH: usize = 8_192;

/// A restart-safe download descriptor.
///
/// Only plain HTTP(S) URLs without credentials, query parameters, or
/// fragments are accepted. Signed/private URLs must be re-entered by the user
/// rather than written to the local SQLite settings database.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct PersistedDownloadJob {
    pub id: String,
    pub source_url: String,
    pub destination: String,
}

fn validate_persisted_job(job: &PersistedDownloadJob) -> Result<()> {
    use anyhow::bail;

    if job.id.trim().is_empty() || job.id.len() > 128 || job.id.chars().any(char::is_control) {
        bail!("Persisted download job ID must contain 1 to 128 printable characters");
    }
    if job.destination.trim().is_empty()
        || job.destination.len() > 240
        || job.destination.chars().any(char::is_control)
        || job.destination.contains(['/', '\\\\', ':'])
        || matches!(job.destination.as_str(), "." | "..")
    {
        bail!("Persisted download destination must be a safe filename of at most 240 characters");
    }
    if job.source_url.len() > MAX_PERSISTED_URL_LENGTH {
        bail!("Download URL is too long to persist safely");
    }
    let url = url::Url::parse(&job.source_url)?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        bail!("Only valid HTTP(S) URLs can be persisted");
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        bail!("URLs containing credentials, query parameters, or fragments cannot be persisted");
    }
    Ok(())
}

/// Persist restart-safe job descriptors in FIFO order.
///
/// This intentionally rejects signed URLs and URLs with query strings. The
/// caller should keep those jobs in memory and ask the user to re-add them
/// after a restart; silently stripping URL components could change the file.
pub fn save_download_jobs(jobs: &[PersistedDownloadJob], storage: &Storage) -> Result<()> {
    use anyhow::bail;
    use std::collections::HashSet;

    if jobs.len() > MAX_PERSISTED_JOBS {
        bail!("A maximum of {MAX_PERSISTED_JOBS} download jobs can be persisted");
    }
    let mut ids = HashSet::with_capacity(jobs.len());
    for job in jobs {
        validate_persisted_job(job)?;
        if !ids.insert(job.id.as_str()) {
            bail!("Duplicate persisted download job ID: {}", job.id);
        }
    }
    storage.set_setting(DOWNLOAD_JOBS_SETTING_KEY, &jobs)
}

/// Restore validated, non-secret job descriptors in their saved order.
pub fn restore_download_jobs(storage: &Storage) -> Result<Option<Vec<PersistedDownloadJob>>> {
    let Some(jobs) = storage.get_setting::<Vec<PersistedDownloadJob>>(DOWNLOAD_JOBS_SETTING_KEY)?
    else {
        return Ok(None);
    };
    if jobs.len() > MAX_PERSISTED_JOBS {
        anyhow::bail!("Saved queue exceeds the supported job limit");
    }
    let mut ids = std::collections::HashSet::with_capacity(jobs.len());
    for job in &jobs {
        validate_persisted_job(job)?;
        if !ids.insert(job.id.as_str()) {
            anyhow::bail!("Saved queue contains duplicate job IDs");
        }
    }
    Ok(Some(jobs))
}

/// Remove persisted download descriptors.
pub fn clear_download_jobs(storage: &Storage) -> Result<()> {
    storage
        .delete_setting(DOWNLOAD_JOBS_SETTING_KEY)
        .map(|_| ())
}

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
    storage.delete_setting(QUEUE_SETTING_KEY).map(|_| ())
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
    fn persists_and_restores_safe_download_descriptors_in_order() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        let jobs = vec![
            PersistedDownloadJob {
                id: "job-1".to_owned(),
                source_url: "https://example.test/files/one.zip".to_owned(),
                destination: "downloads/one.zip".to_owned(),
            },
            PersistedDownloadJob {
                id: "job-2".to_owned(),
                source_url: "http://example.test/two.bin".to_owned(),
                destination: "downloads/two.bin".to_owned(),
            },
        ];
        save_download_jobs(&jobs, &storage).unwrap();
        assert_eq!(restore_download_jobs(&storage).unwrap(), Some(jobs));
        clear_download_jobs(&storage).unwrap();
        assert!(restore_download_jobs(&storage).unwrap().is_none());
        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn refuses_to_persist_urls_that_may_contain_secrets() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        for source_url in [
            "https://user:password@example.test/file.zip",
            "https://example.test/file.zip?token=secret",
            "https://example.test/file.zip#private-fragment",
            "file:///etc/passwd",
        ] {
            let job = PersistedDownloadJob {
                id: "job".to_owned(),
                source_url: source_url.to_owned(),
                destination: "downloads/file.zip".to_owned(),
            };
            assert!(
                save_download_jobs(&[job], &storage).is_err(),
                "{source_url}"
            );
        }
        assert!(restore_download_jobs(&storage).unwrap().is_none());
        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn rejects_duplicate_ids_and_oversized_persisted_queues() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        let job = PersistedDownloadJob {
            id: "same".to_owned(),
            source_url: "https://example.test/file".to_owned(),
            destination: "file".to_owned(),
        };
        assert!(save_download_jobs(&[job.clone(), job.clone()], &storage).is_err());
        let too_many = vec![job; MAX_PERSISTED_JOBS + 1];
        assert!(save_download_jobs(&too_many, &storage).is_err());
        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn rejects_control_characters_in_persisted_ids_and_destinations() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        let valid = PersistedDownloadJob {
            id: "job".to_owned(),
            source_url: "https://example.test/file".to_owned(),
            destination: "downloads/file".to_owned(),
        };
        let mut invalid_id = valid.clone();
        invalid_id.id = "job\nmalicious".to_owned();
        assert!(save_download_jobs(&[invalid_id], &storage).is_err());

        let mut invalid_destination = valid;
        invalid_destination.destination = "downloads/file\0hidden".to_owned();
        assert!(save_download_jobs(&[invalid_destination], &storage).is_err());
        assert!(restore_download_jobs(&storage).unwrap().is_none());
        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn rejects_path_traversal_and_absolute_persisted_destinations() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        for destination in [
            "../outside.bin",
            "nested/file.bin",
            r"..\\outside.bin",
            r"C:\\Windows\\system.ini",
            "/etc/passwd",
            ".",
            "..",
        ] {
            let job = PersistedDownloadJob {
                id: "job".to_owned(),
                source_url: "https://example.test/file".to_owned(),
                destination: destination.to_owned(),
            };
            assert!(
                save_download_jobs(&[job], &storage).is_err(),
                "{destination}"
            );
        }
        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn restore_revalidates_corrupted_or_manually_modified_saved_jobs() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        let corrupted = vec![PersistedDownloadJob {
            id: "job".to_owned(),
            source_url: "https://example.test/file?token=secret".to_owned(),
            destination: "downloads/file".to_owned(),
        }];
        storage
            .set_setting(DOWNLOAD_JOBS_SETTING_KEY, &corrupted)
            .unwrap();
        assert!(restore_download_jobs(&storage).is_err());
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

const RESTORABLE_QUEUE_SETTING_KEY: &str = "download.restorable_queue.v1";

/// A single-record snapshot keeps queue order and its safe job descriptors
/// consistent across a crash. Unlike the legacy split settings above, this
/// value is replaced atomically by one SQLite setting update.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
struct RestorableQueueSnapshot {
    max_concurrent: usize,
    jobs: Vec<PersistedDownloadJob>,
}

/// Persist the waiting and active jobs as one validated, atomic snapshot.
///
/// Every pending/active queue ID must have exactly one matching descriptor.
/// Terminal queue items are intentionally excluded. Jobs with signed URLs,
/// credentials, query strings or fragments are rejected rather than altered.
pub fn save_restorable_queue(
    queue: &DownloadQueue,
    jobs: &[PersistedDownloadJob],
    storage: &Storage,
) -> Result<()> {
    use anyhow::bail;
    use std::collections::HashSet;

    let pending_ids: Vec<&str> = queue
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
        .map(|item| item.id.as_str())
        .collect();

    if jobs.len() != pending_ids.len() {
        bail!("Every pending queue item must have exactly one persisted job descriptor");
    }
    if jobs.len() > MAX_PERSISTED_JOBS {
        bail!("A maximum of {MAX_PERSISTED_JOBS} download jobs can be persisted");
    }

    let mut seen = HashSet::with_capacity(jobs.len());
    for (job, expected_id) in jobs.iter().zip(pending_ids.iter()) {
        validate_persisted_job(job)?;
        if job.id != *expected_id {
            bail!("Persisted job descriptors must match the queue's pending order and IDs");
        }
        if !seen.insert(job.id.as_str()) {
            bail!("Duplicate persisted download job ID: {}", job.id);
        }
    }

    storage.set_setting(
        RESTORABLE_QUEUE_SETTING_KEY,
        &RestorableQueueSnapshot {
            max_concurrent: queue.max_concurrent(),
            jobs: jobs.to_vec(),
        },
    )
}

/// Restore the queue and descriptors from the same atomic snapshot.
///
/// Interrupted active jobs are recreated as queued; the download engine's
/// independently validated partial-file metadata decides whether bytes can
/// safely resume. A missing snapshot returns None.
pub fn restore_restorable_queue(
    storage: &Storage,
) -> Result<Option<(DownloadQueue, Vec<PersistedDownloadJob>)>> {
    let Some(snapshot) =
        storage.get_setting::<RestorableQueueSnapshot>(RESTORABLE_QUEUE_SETTING_KEY)?
    else {
        return Ok(None);
    };

    if snapshot.jobs.len() > MAX_PERSISTED_JOBS {
        anyhow::bail!("Saved queue exceeds the supported job limit");
    }

    let mut queue = DownloadQueue::new(snapshot.max_concurrent)?;
    let mut seen = std::collections::HashSet::with_capacity(snapshot.jobs.len());
    for job in &snapshot.jobs {
        validate_persisted_job(job)?;
        if !seen.insert(job.id.as_str()) {
            anyhow::bail!("Saved queue contains duplicate job IDs");
        }
        queue.enqueue(job.id.clone())?;
    }

    Ok(Some((queue, snapshot.jobs)))
}

/// Remove the atomic queue-and-descriptor snapshot.
pub fn clear_restorable_queue(storage: &Storage) -> Result<()> {
    storage
        .delete_setting(RESTORABLE_QUEUE_SETTING_KEY)
        .map(|_| ())
}

#[cfg(test)]
mod atomic_snapshot_tests {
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
            "krb-atomic-queue-{}-{nonce}.sqlite3",
            std::process::id()
        ))
    }

    fn job(id: &str, url: &str) -> PersistedDownloadJob {
        PersistedDownloadJob {
            id: id.to_owned(),
            source_url: url.to_owned(),
            destination: format!("downloads/{id}.bin"),
        }
    }

    #[test]
    fn atomically_restores_matching_queue_and_job_descriptors_in_order() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        let mut queue = DownloadQueue::new(3).unwrap();
        queue.enqueue("first").unwrap();
        queue.enqueue("second").unwrap();
        queue.enqueue("third").unwrap();
        let active = queue.start_next().unwrap().unwrap();
        queue.mark_downloading(&active).unwrap();

        let jobs = vec![
            job("first", "https://example.test/first.bin"),
            job("second", "https://example.test/second.bin"),
            job("third", "https://example.test/third.bin"),
        ];
        save_restorable_queue(&queue, &jobs, &storage).unwrap();

        let (restored, restored_jobs) = restore_restorable_queue(&storage).unwrap().unwrap();
        assert_eq!(restored.max_concurrent(), 3);
        assert_eq!(
            restored
                .items()
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            vec!["first", "second", "third"]
        );
        assert!(
            restored
                .items()
                .iter()
                .all(|item| item.state == DownloadState::Queued)
        );
        assert_eq!(restored_jobs, jobs);

        clear_restorable_queue(&storage).unwrap();
        assert!(restore_restorable_queue(&storage).unwrap().is_none());
        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn rejects_queue_and_descriptor_mismatch_without_saving_partial_state() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        let mut queue = DownloadQueue::new(1).unwrap();
        queue.enqueue("expected").unwrap();

        let mismatched = vec![job("different", "https://example.test/file.bin")];
        assert!(save_restorable_queue(&queue, &mismatched, &storage).is_err());
        assert!(restore_restorable_queue(&storage).unwrap().is_none());

        let missing = Vec::new();
        assert!(save_restorable_queue(&queue, &missing, &storage).is_err());
        assert!(restore_restorable_queue(&storage).unwrap().is_none());
        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn refuses_sensitive_urls_in_atomic_snapshot() {
        let path = database_path();
        let storage = Storage::open(&path).unwrap();
        let mut queue = DownloadQueue::new(1).unwrap();
        queue.enqueue("private").unwrap();
        let jobs = vec![job("private", "https://example.test/file.bin?token=secret")];

        assert!(save_restorable_queue(&queue, &jobs, &storage).is_err());
        assert!(restore_restorable_queue(&storage).unwrap().is_none());
        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }
}
