//! Local SQLite persistence for download history and application settings.
//!
//! Only the source origin and path are retained in history. URL credentials,
//! query parameters, and fragments are deliberately excluded because they may
//! contain passwords or short-lived signed download tokens.

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const SCHEMA_VERSION: i64 = 1;
const ALLOWED_STATUSES: &[&str] = &["queued", "downloading", "completed", "failed", "cancelled"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadHistoryEntry {
    pub id: i64,
    pub source_origin: String,
    pub source_path: String,
    pub destination: String,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub status: String,
    pub created_at: i64,
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct NewDownloadRecord<'a> {
    pub source_url: &'a str,
    pub destination: &'a Path,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub status: &'a str,
    pub finished_at: Option<i64>,
}

pub struct Storage {
    connection: Connection,
    path: PathBuf,
}

impl Storage {
    /// Open or create the database and apply all supported migrations.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).with_context(|| {
                format!("Could not create database directory: {}", parent.display())
            })?;
        }

        let mut connection = Connection::open(&path)
            .with_context(|| format!("Could not open SQLite database: {}", path.display()))?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        connection.pragma_update(None, "journal_mode", "WAL")?;

        let current_version: i64 =
            connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if current_version > SCHEMA_VERSION {
            bail!(
                "Database schema version {current_version} is newer than this application supports ({SCHEMA_VERSION})"
            );
        }

        if current_version < 1 {
            let transaction = connection.transaction()?;
            transaction.execute_batch(
                "CREATE TABLE download_history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    source_origin TEXT NOT NULL,
                    source_path TEXT NOT NULL,
                    destination TEXT NOT NULL,
                    total_bytes INTEGER CHECK (total_bytes IS NULL OR total_bytes >= 0),
                    downloaded_bytes INTEGER NOT NULL CHECK (downloaded_bytes >= 0),
                    status TEXT NOT NULL CHECK (status IN ('queued', 'downloading', 'completed', 'failed', 'cancelled')),
                    created_at INTEGER NOT NULL,
                    finished_at INTEGER
                );
                CREATE INDEX idx_download_history_created_at
                    ON download_history(created_at DESC, id DESC);
                CREATE TABLE app_settings (
                    key TEXT PRIMARY KEY NOT NULL,
                    value_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );",
            )?;
            transaction.pragma_update(None, "user_version", 1)?;
            transaction.commit()?;
        }

        Ok(Self { connection, path })
    }

    pub fn database_path(&self) -> &Path {
        &self.path
    }

    /// Save a history entry without persisting URL credentials, query or fragment.
    pub fn record_download(&self, record: NewDownloadRecord<'_>) -> Result<i64> {
        if !ALLOWED_STATUSES.contains(&record.status) {
            bail!("Unsupported download history status: {}", record.status);
        }
        if record
            .total_bytes
            .is_some_and(|total| record.downloaded_bytes > total)
        {
            bail!("Downloaded byte count cannot exceed the known total");
        }

        let parsed =
            url::Url::parse(record.source_url).context("Invalid source URL for history")?;
        if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
            bail!("Download history accepts HTTP(S) source URLs only");
        }
        let source_origin = format!(
            "{}://{}{}",
            parsed.scheme(),
            parsed.host_str().unwrap_or_default(),
            parsed
                .port()
                .map(|port| format!(":{port}"))
                .unwrap_or_default()
        );
        let source_path = if parsed.path().is_empty() {
            "/".to_owned()
        } else {
            parsed.path().to_owned()
        };
        let destination = record.destination.to_string_lossy().into_owned();
        let created_at = now_unix_seconds()?;
        let total_bytes = record.total_bytes.map(to_sqlite_integer).transpose()?;
        let downloaded_bytes = to_sqlite_integer(record.downloaded_bytes)?;

        self.connection.execute(
            "INSERT INTO download_history
                (source_origin, source_path, destination, total_bytes, downloaded_bytes, status, created_at, finished_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                source_origin,
                source_path,
                destination,
                total_bytes,
                downloaded_bytes,
                record.status,
                created_at,
                record.finished_at
            ],
        )?;
        Ok(self.connection.last_insert_rowid())
    }

    /// Record the server-reported total size once it becomes known.
    ///
    /// Returns false when the history entry does not exist. A total smaller than
    /// already persisted progress is rejected without changing the row.
    pub fn set_download_total(&self, id: i64, total_bytes: u64) -> Result<bool> {
        let total_bytes = to_sqlite_integer(total_bytes)?;
        let changed = self.connection.execute(
            "UPDATE download_history
             SET total_bytes = ?2
             WHERE id = ?1 AND downloaded_bytes <= ?2",
            params![id, total_bytes],
        )?;
        if changed > 0 {
            return Ok(true);
        }

        let existing_progress: Option<i64> = self
            .connection
            .query_row(
                "SELECT downloaded_bytes FROM download_history WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        match existing_progress {
            Some(downloaded) if downloaded > total_bytes => {
                bail!("Known total cannot be smaller than already downloaded bytes")
            }
            Some(_) => Ok(true),
            None => Ok(false),
        }
    }

    /// Update byte progress and lifecycle status for an existing history entry.
    ///
    /// A missing ID returns `false`. Invalid statuses and byte counts that exceed
    /// the recorded total are rejected without modifying the row.
    pub fn update_download_progress(
        &self,
        id: i64,
        downloaded_bytes: u64,
        status: &str,
        finished_at: Option<i64>,
    ) -> Result<bool> {
        if !ALLOWED_STATUSES.contains(&status) {
            bail!("Unsupported download history status: {status}");
        }
        let downloaded_bytes = to_sqlite_integer(downloaded_bytes)?;
        let changed = self.connection.execute(
            "UPDATE download_history
             SET downloaded_bytes = ?2, status = ?3, finished_at = ?4
             WHERE id = ?1 AND (total_bytes IS NULL OR total_bytes >= ?2)",
            params![id, downloaded_bytes, status, finished_at],
        )?;
        if changed > 0 {
            return Ok(true);
        }

        let exists: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM download_history WHERE id = ?1)",
            [id],
            |row| row.get(0),
        )?;
        if exists {
            bail!("Downloaded byte count cannot exceed the known total");
        }
        Ok(false)
    }

    /// Return newest history entries first. The limit is clamped to avoid unbounded reads.
    pub fn list_history(&self, limit: usize) -> Result<Vec<DownloadHistoryEntry>> {
        let limit = limit.clamp(1, 10_000) as i64;
        let mut statement = self.connection.prepare(
            "SELECT id, source_origin, source_path, destination, total_bytes,
                    downloaded_bytes, status, created_at, finished_at
             FROM download_history
             ORDER BY created_at DESC, id DESC
             LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], |row| {
            let total: Option<i64> = row.get(4)?;
            let downloaded: i64 = row.get(5)?;
            Ok(DownloadHistoryEntry {
                id: row.get(0)?,
                source_origin: row.get(1)?,
                source_path: row.get(2)?,
                destination: row.get(3)?,
                total_bytes: total.map(|value| value as u64),
                downloaded_bytes: downloaded as u64,
                status: row.get(6)?,
                created_at: row.get(7)?,
                finished_at: row.get(8)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("Could not read download history")
    }

    pub fn delete_history_entry(&self, id: i64) -> Result<bool> {
        let changed = self
            .connection
            .execute("DELETE FROM download_history WHERE id = ?1", [id])?;
        Ok(changed > 0)
    }

    pub fn clear_history(&self) -> Result<usize> {
        Ok(self
            .connection
            .execute("DELETE FROM download_history", [])?)
    }

    /// Remove old terminal history entries while preserving active downloads.
    ///
    /// The cutoff is an inclusive Unix timestamp applied to finished_at.
    /// Rows without a finish time fall back to created_at. Active rows are
    /// never removed, even when they are older than the cutoff.
    pub fn prune_terminal_history_before(&self, cutoff_unix_seconds: i64) -> Result<usize> {
        Ok(self.connection.execute(
            "DELETE FROM download_history
             WHERE COALESCE(finished_at, created_at) <= ?1
               AND status IN ('completed', 'failed', 'cancelled')",
            [cutoff_unix_seconds],
        )?)
    }

    /// Persist a JSON-compatible setting under a stable, namespaced key.
    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        validate_setting_key(key)?;
        let json =
            serde_json::to_string(value).context("Could not serialize application setting")?;
        self.connection.execute(
            "INSERT INTO app_settings(key, value_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = excluded.updated_at",
            params![key, json, now_unix_seconds()?],
        )?;
        Ok(())
    }

    pub fn get_setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        validate_setting_key(key)?;
        let json: Option<String> = self
            .connection
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()?;
        json.map(|value| {
            serde_json::from_str(&value).context("Stored application setting is invalid JSON")
        })
        .transpose()
    }

    pub fn delete_setting(&self, key: &str) -> Result<bool> {
        validate_setting_key(key)?;
        Ok(self
            .connection
            .execute("DELETE FROM app_settings WHERE key = ?1", [key])?
            > 0)
    }
}

fn validate_setting_key(key: &str) -> Result<()> {
    if key.is_empty()
        || key.len() > 128
        || !key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        bail!("Setting keys must be 1-128 ASCII letters, digits, dots, underscores or hyphens");
    }
    Ok(())
}

fn to_sqlite_integer(value: u64) -> Result<i64> {
    i64::try_from(value).context("Byte count exceeds SQLite's supported integer range")
}

fn now_unix_seconds() -> Result<i64> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("System clock is earlier than the Unix epoch")?
        .as_secs();
    i64::try_from(seconds).context("System time exceeds SQLite's supported integer range")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_database(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "krb-storage-{label}-{}-{nonce}.sqlite3",
            std::process::id()
        ))
    }

    #[test]
    fn creates_schema_and_persists_history_and_settings() {
        let path = test_database("roundtrip");
        let storage = Storage::open(&path).unwrap();
        let id = storage
            .record_download(NewDownloadRecord {
                source_url: "https://user:secret@example.test/archive.zip?token=private#fragment",
                destination: Path::new("downloads/archive.zip"),
                total_bytes: Some(500),
                downloaded_bytes: 500,
                status: "completed",
                finished_at: Some(1_800_000_000),
            })
            .unwrap();

        let history = storage.list_history(20).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, id);
        assert_eq!(history[0].source_origin, "https://example.test");
        assert_eq!(history[0].source_path, "/archive.zip");
        assert_eq!(history[0].downloaded_bytes, 500);
        assert!(!history[0].source_origin.contains("secret"));
        assert!(!history[0].source_path.contains("token"));

        storage.set_setting("ui.theme", &"dark").unwrap();
        storage
            .set_setting("download.max_concurrent", &4_u8)
            .unwrap();
        assert_eq!(
            storage.get_setting::<String>("ui.theme").unwrap(),
            Some("dark".to_owned())
        );
        assert_eq!(
            storage
                .get_setting::<u8>("download.max_concurrent")
                .unwrap(),
            Some(4)
        );
        assert_eq!(storage.get_setting::<bool>("missing").unwrap(), None);
        drop(storage);

        let reopened = Storage::open(&path).unwrap();
        assert_eq!(reopened.list_history(20).unwrap().len(), 1);
        assert_eq!(
            reopened.get_setting::<String>("ui.theme").unwrap(),
            Some("dark".to_owned())
        );
        drop(reopened);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn rejects_invalid_status_and_inconsistent_byte_counts() {
        let path = test_database("validation");
        let storage = Storage::open(&path).unwrap();
        let invalid_status = storage.record_download(NewDownloadRecord {
            source_url: "https://example.test/file",
            destination: Path::new("file"),
            total_bytes: Some(10),
            downloaded_bytes: 5,
            status: "mystery",
            finished_at: None,
        });
        assert!(invalid_status.is_err());

        let too_many_bytes = storage.record_download(NewDownloadRecord {
            source_url: "https://example.test/file",
            destination: Path::new("file"),
            total_bytes: Some(10),
            downloaded_bytes: 11,
            status: "downloading",
            finished_at: None,
        });
        assert!(too_many_bytes.is_err());
        drop(storage);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn records_server_total_and_rejects_total_below_progress() {
        let path = test_database("total-size");
        let storage = Storage::open(&path).unwrap();
        let id = storage
            .record_download(NewDownloadRecord {
                source_url: "https://example.test/file",
                destination: Path::new("file"),
                total_bytes: None,
                downloaded_bytes: 0,
                status: "queued",
                finished_at: None,
            })
            .unwrap();

        assert!(storage.set_download_total(id, 100).unwrap());
        assert!(
            storage
                .update_download_progress(id, 40, "downloading", None)
                .unwrap()
        );
        assert!(storage.set_download_total(id, 39).is_err());
        assert!(!storage.set_download_total(id + 999, 100).unwrap());
        let entry = storage.list_history(10).unwrap().remove(0);
        assert_eq!(entry.total_bytes, Some(100));
        assert_eq!(entry.downloaded_bytes, 40);

        drop(storage);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn updates_download_progress_and_rejects_inconsistent_updates() {
        let path = test_database("progress");
        let storage = Storage::open(&path).unwrap();
        let id = storage
            .record_download(NewDownloadRecord {
                source_url: "https://example.test/file",
                destination: Path::new("file"),
                total_bytes: Some(100),
                downloaded_bytes: 0,
                status: "queued",
                finished_at: None,
            })
            .unwrap();

        assert!(
            storage
                .update_download_progress(id, 45, "downloading", None)
                .unwrap()
        );
        assert!(
            storage
                .update_download_progress(id, 100, "completed", Some(1_800_000_000))
                .unwrap()
        );
        let entry = storage.list_history(10).unwrap().remove(0);
        assert_eq!(entry.downloaded_bytes, 100);
        assert_eq!(entry.status, "completed");
        assert_eq!(entry.finished_at, Some(1_800_000_000));

        assert!(
            storage
                .update_download_progress(id, 101, "completed", Some(1_800_000_001))
                .is_err()
        );
        assert!(
            storage
                .update_download_progress(id, 10, "unknown", None)
                .is_err()
        );
        assert!(
            !storage
                .update_download_progress(id + 999, 0, "failed", Some(1_800_000_000))
                .unwrap()
        );

        drop(storage);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rejects_unsafe_setting_keys_and_supports_deletion() {
        let path = test_database("settings");
        let storage = Storage::open(&path).unwrap();
        assert!(storage.set_setting("../theme", &"dark").is_err());
        assert!(storage.set_setting("", &"dark").is_err());
        storage.set_setting("ui.theme", &"light").unwrap();
        assert!(storage.delete_setting("ui.theme").unwrap());
        assert!(!storage.delete_setting("ui.theme").unwrap());
        drop(storage);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn retention_prunes_only_old_terminal_entries() {
        let path = test_database("retention");
        let storage = Storage::open(&path).unwrap();

        let add = |status: &str, created_at, finished_at: Option<i64>| {
            let id = storage
                .record_download(NewDownloadRecord {
                    source_url: "https://example.test/file",
                    destination: Path::new("file"),
                    total_bytes: None,
                    downloaded_bytes: 0,
                    status,
                    finished_at,
                })
                .unwrap();
            storage
                .connection
                .execute(
                    "UPDATE download_history SET created_at = ?1 WHERE id = ?2",
                    params![created_at, id],
                )
                .unwrap();
            id
        };

        let old_completed = add("completed", 100, Some(100));
        let old_failed = add("failed", 100, Some(100));
        let old_cancelled = add("cancelled", 100, Some(100));
        let old_active = add("downloading", 100, None);
        let completed_later = add("completed", 100, Some(201));

        assert_eq!(storage.prune_terminal_history_before(200).unwrap(), 3);
        let remaining = storage.list_history(20).unwrap();
        let remaining_ids: Vec<i64> = remaining.iter().map(|entry| entry.id).collect();
        assert!(!remaining_ids.contains(&old_completed));
        assert!(!remaining_ids.contains(&old_failed));
        assert!(!remaining_ids.contains(&old_cancelled));
        assert!(remaining_ids.contains(&old_active));
        assert!(remaining_ids.contains(&completed_later));

        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn rejects_newer_unknown_database_schema() {
        let path = test_database("future-version");
        let connection = Connection::open(&path).unwrap();
        connection
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        drop(connection);
        assert!(Storage::open(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
