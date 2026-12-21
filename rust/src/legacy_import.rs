//! One-way, idempotent migration of legacy Python user data into Rust SQLite.
//! Close the Python application before running this. Source files are never deleted.

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags, backup::Backup, params};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyImportReport {
    pub backup_directory: PathBuf,
    pub settings_imported: bool,
    pub history_imported: usize,
    pub sensitive_rows_skipped: usize,
    pub already_imported: bool,
}

fn safe_value(value: &Value) -> Option<Value> {
    match value {
        Value::Object(object) => {
            let forbidden = [
                "password",
                "token",
                "authorization",
                "cookie",
                "secret",
                "credential",
            ];
            let mut safe = Map::new();
            for (key, nested) in object {
                let lowered = key.to_ascii_lowercase();
                if forbidden.iter().any(|part| lowered.contains(part)) {
                    continue;
                }
                if let Some(cleaned) = safe_value(nested) {
                    safe.insert(key.clone(), cleaned);
                }
            }
            Some(Value::Object(safe))
        }
        Value::Array(items) => Some(Value::Array(items.iter().filter_map(safe_value).collect())),
        other => Some(other.clone()),
    }
}

fn safe_settings(value: Value) -> Result<Map<String, Value>> {
    let object = value
        .as_object()
        .context("Python settings must be a JSON object")?;
    match safe_value(&Value::Object(object.clone()))
        .context("Could not sanitize Python settings")?
    {
        Value::Object(safe) => Ok(safe),
        _ => unreachable!("object sanitization always returns an object"),
    }
}

fn sanitized_source_url(raw: &str) -> Option<(String, String)> {
    let parsed = Url::parse(raw).ok()?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }
    let origin = format!(
        "{}://{}{}",
        parsed.scheme(),
        parsed.host_str()?,
        parsed
            .port()
            .map(|port| format!(":{port}"))
            .unwrap_or_default()
    );
    let path = if parsed.path().is_empty() {
        "/"
    } else {
        parsed.path()
    };
    Some((origin, path.to_owned()))
}

fn fingerprint(settings_snapshot: &Path, history_snapshot: &Path) -> Result<String> {
    // Hash the actual pre-import snapshots, not the live SQLite main file:
    // in WAL mode, committed rows may still reside in the -wal sidecar.
    let mut hasher = Sha256::new();
    for path in [settings_snapshot, history_snapshot] {
        if path.exists() {
            hasher.update(
                fs::read(path).with_context(|| format!("Could not read {}", path.display()))?,
            );
        }
        hasher.update([0]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn create_backup(source_dir: &Path, settings_path: &Path, history_path: &Path) -> Result<PathBuf> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let backup_dir = source_dir.join(format!("rust-migration-backup-{stamp}"));
    fs::create_dir(&backup_dir)
        .with_context(|| format!("Could not create backup directory {}", backup_dir.display()))?;

    if settings_path.exists() {
        fs::copy(settings_path, backup_dir.join("settings.json"))
            .context("Could not back up Python settings")?;
    }
    if history_path.exists() {
        // SQLite's online backup API captures a consistent snapshot, including WAL data,
        // without checkpointing or otherwise modifying the user's source database.
        let source = Connection::open_with_flags(history_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .context("Could not open Python history database for backup")?;
        let mut destination = Connection::open(backup_dir.join("history.sqlite3"))
            .context("Could not create history backup database")?;
        let backup = Backup::new(&source, &mut destination)
            .context("Could not initialize SQLite history backup")?;
        backup
            .run_to_completion(5, Duration::from_millis(250), None)
            .context("Could not complete SQLite history backup")?;
    }
    Ok(backup_dir)
}

fn load_python_settings(path: &Path) -> Result<Option<Map<String, Value>>> {
    if !path.exists() {
        return Ok(None);
    }
    let value: Value = serde_json::from_slice(&fs::read(path)?)
        .context("Python settings file is not valid UTF-8 JSON")?;
    Ok(Some(safe_settings(value)?))
}

fn mapped_preferences(settings: &Map<String, Value>) -> Value {
    let language = settings
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("ne");
    let theme = settings
        .get("theme")
        .and_then(Value::as_str)
        .unwrap_or("dark");
    let concurrency = settings
        .get("max_concurrent")
        .and_then(Value::as_i64)
        .unwrap_or(3)
        .clamp(1, 16) as u8;
    let bandwidth = settings
        .get("speed_limit_bps")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 1_000_000_000) as u64;
    json!({
        "theme": if theme == "light" { "light" } else { "dark" },
        "language": match language { "ne" => "nepali", "hi" => "hindi", _ => "english" },
        "max_concurrent_downloads": concurrency,
        "retry_attempts": 3,
        "max_bandwidth_bytes_per_second": if bandwidth == 0 { None } else { Some(bandwidth) }
    })
}

fn table_columns(connection: &Connection, table: &str) -> Result<HashSet<String>> {
    let mut statement = connection.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = statement.query_map([], |row| row.get::<_, String>(1))?;
    Ok(rows.collect::<rusqlite::Result<HashSet<_>>>()?)
}

fn unix_now() -> Result<i64> {
    Ok(i64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
    )?)
}

/// Resolve existing files and not-yet-created database paths consistently,
/// including relative paths and symlinked parent directories.
fn normalized_path(path: &Path) -> Result<PathBuf> {
    if path.exists() {
        return Ok(fs::canonicalize(path)?);
    }

    // Resolve the nearest existing ancestor so a valid target may be nested
    // below directories that Storage::open will create later.
    let mut ancestor = path;
    let mut missing = Vec::new();
    while !ancestor.exists() {
        let component = ancestor
            .file_name()
            .context("Database path must include a filename")?;
        missing.push(component.to_os_string());
        ancestor = ancestor
            .parent()
            .context("Could not resolve database path parent")?;
    }

    let mut resolved = fs::canonicalize(ancestor)?;
    for component in missing.iter().rev() {
        resolved.push(component);
    }
    Ok(resolved)
}

/// Import settings.json and history.sqlite3 from the Python data directory.
/// A backup is created first; target writes are committed in one transaction.
/// URLs with credentials, query strings or fragments are skipped. Free-form
/// error text is not imported because it may contain secrets.
pub fn import_python_data(
    source_directory: impl AsRef<Path>,
    target_database: impl AsRef<Path>,
) -> Result<LegacyImportReport> {
    let source_directory = source_directory.as_ref();
    let target_database = target_database.as_ref();
    if !source_directory.is_dir() {
        bail!(
            "Python data directory does not exist: {}",
            source_directory.display()
        );
    }
    let settings_path = source_directory.join("settings.json");
    let history_path = source_directory.join("history.sqlite3");
    let normalized_target = normalized_path(target_database)?;
    for source_path in [&settings_path, &history_path] {
        if source_path.exists() && normalized_path(source_path)? == normalized_target {
            bail!(
                "Rust target database must not overwrite a Python source file: {}",
                source_path.display()
            );
        }
    }
    if !settings_path.exists() && !history_path.exists() {
        bail!("No Python settings or history database found in the source directory");
    }

    let backup_directory = create_backup(source_directory, &settings_path, &history_path)?;
    // Fingerprint the exact backup snapshots. This includes committed WAL data
    // and keeps idempotency aligned with the data that will actually be imported.
    let digest = fingerprint(
        &backup_directory.join("settings.json"),
        &backup_directory.join("history.sqlite3"),
    )?;
    let settings_snapshot = backup_directory.join("settings.json");
    let history_snapshot = backup_directory.join("history.sqlite3");
    let settings = load_python_settings(&settings_snapshot)?;

    let history = if history_path.exists() {
        let source =
            Connection::open_with_flags(&history_snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .context("Could not open backed-up Python history snapshot")?;
        let columns = table_columns(&source, "downloads")?;
        let required = [
            "id",
            "url",
            "filename",
            "state",
            "total_bytes",
            "downloaded_bytes",
            "created_at",
        ];
        if required.iter().any(|column| !columns.contains(*column)) {
            bail!("Python downloads table has an unsupported schema; source was not changed");
        }
        // Older Python databases may predate optional category/completed_at columns.
        // Select safe SQL literals for missing columns rather than failing the whole migration.
        let category_column = if columns.contains("category") {
            "category"
        } else {
            "'Other'"
        };
        let completed_column = if columns.contains("completed_at") {
            "completed_at"
        } else {
            "NULL"
        };
        let query = format!(
            "SELECT id,url,filename,{category_column},state,total_bytes,downloaded_bytes,created_at,{completed_column}
             FROM downloads ORDER BY created_at,id"
        );
        let mut statement = source.prepare(&query)?;
        let mut rows = statement.query([])?;
        let mut imported = Vec::new();
        let mut skipped = 0usize;
        while let Some(row) = rows.next()? {
            let url: String = row.get(1)?;
            let Some((origin, path)) = sanitized_source_url(&url) else {
                skipped += 1;
                continue;
            };
            let id: String = row.get(0)?;
            let filename: String = row.get(2)?;
            let category: String = if columns.contains("category") {
                row.get(3)?
            } else {
                "Other".to_owned()
            };
            let state: String = row.get(4)?;
            let total: Option<i64> = row.get(5)?;
            let downloaded: i64 = row.get(6)?;
            let created_at: String = row.get(7)?;
            let completed_at: Option<String> = row.get(8)?;
            imported.push((
                id,
                origin,
                path,
                filename,
                category,
                state,
                total,
                downloaded,
                created_at,
                completed_at,
            ));
        }
        Some((imported, skipped))
    } else {
        None
    };

    drop(crate::storage::Storage::open(target_database)?);
    let target = Connection::open(target_database)
        .with_context(|| format!("Could not open Rust database {}", target_database.display()))?;
    target.execute_batch(
        "CREATE TABLE IF NOT EXISTS legacy_download_history (
            legacy_id TEXT PRIMARY KEY NOT NULL,
            source_origin TEXT NOT NULL,
            source_path TEXT NOT NULL,
            filename TEXT NOT NULL,
            category TEXT NOT NULL,
            legacy_state TEXT NOT NULL,
            total_bytes INTEGER,
            downloaded_bytes INTEGER NOT NULL,
            created_at TEXT NOT NULL,
            completed_at TEXT
        );
        CREATE TABLE IF NOT EXISTS legacy_import_batches (
            fingerprint TEXT PRIMARY KEY NOT NULL,
            imported_at INTEGER NOT NULL,
            imported_rows INTEGER NOT NULL,
            skipped_rows INTEGER NOT NULL
        );",
    )?;

    let transaction = target.unchecked_transaction()?;
    let existing: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM legacy_import_batches WHERE fingerprint=?1)",
        [&digest],
        |row| row.get(0),
    )?;
    if existing {
        return Ok(LegacyImportReport {
            backup_directory,
            settings_imported: false,
            history_imported: 0,
            sensitive_rows_skipped: 0,
            already_imported: true,
        });
    }

    let mut settings_imported = false;
    if let Some(settings) = &settings {
        let legacy_json = Value::Object(settings.clone());
        let preferences = mapped_preferences(settings);
        let now = unix_now()?;
        transaction.execute(
            "INSERT INTO app_settings(key,value_json,updated_at) VALUES('legacy.python_settings',?1,?2)
             ON CONFLICT(key) DO NOTHING",
            params![serde_json::to_string(&legacy_json)?, now],
        )?;
        transaction.execute(
            "INSERT INTO app_settings(key,value_json,updated_at) VALUES('app.preferences',?1,?2)
             ON CONFLICT(key) DO NOTHING",
            params![serde_json::to_string(&preferences)?, now],
        )?;
        settings_imported = true;
    }

    let (mut history_imported, sensitive_rows_skipped) =
        (0usize, history.as_ref().map_or(0, |v| v.1));
    if let Some((rows, _)) = history {
        for (id, origin, path, filename, category, state, total, downloaded, created, completed) in
            rows
        {
            transaction.execute(
                "INSERT OR IGNORE INTO legacy_download_history
                 (legacy_id,source_origin,source_path,filename,category,legacy_state,total_bytes,downloaded_bytes,created_at,completed_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![id, origin, path, filename, category, state, total, downloaded.max(0), created, completed],
            )?;
            let inserted = transaction.changes() as usize;
            history_imported += inserted;
            if inserted > 0 {
                // Make imported entries visible in the same history table used by the GUI.
                let normalized_status = match state.as_str() {
                    "queued" => "queued",
                    "downloading" | "paused" => "cancelled",
                    "completed" => "completed",
                    "failed" | "error" => "failed",
                    "cancelled" | "canceled" => "cancelled",
                    _ => "failed",
                };
                let total_bytes = total.filter(|value| *value >= 0);
                let downloaded_bytes = downloaded.max(0);
                let downloaded_bytes = total_bytes
                    .map(|value| downloaded_bytes.min(value))
                    .unwrap_or(downloaded_bytes);
                let created_unix = unix_now()?;
                let finished_unix =
                    if matches!(normalized_status, "completed" | "failed" | "cancelled") {
                        Some(created_unix)
                    } else {
                        None
                    };
                transaction.execute(
                    "INSERT INTO download_history
                     (source_origin,source_path,destination,total_bytes,downloaded_bytes,status,created_at,finished_at)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                    params![
                        origin,
                        path,
                        filename,
                        total_bytes,
                        downloaded_bytes,
                        normalized_status,
                        created_unix,
                        finished_unix
                    ],
                )?;
            }
        }
    }

    transaction.execute(
        "INSERT INTO legacy_import_batches(fingerprint,imported_at,imported_rows,skipped_rows)
         VALUES(?1,?2,?3,?4)",
        params![
            digest,
            unix_now()?,
            history_imported as i64,
            sensitive_rows_skipped as i64
        ],
    )?;
    transaction.commit()?;

    Ok(LegacyImportReport {
        backup_directory,
        settings_imported,
        history_imported,
        sensitive_rows_skipped,
        already_imported: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEMP_DIR_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sequence = NEXT_TEMP_DIR_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "krb-legacy-import-{}-{nonce}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn imports_safe_settings_and_history_and_is_idempotent() {
        let source = temp_dir();
        let target_dir = temp_dir();
        let settings_path = source.join("settings.json");
        let history_path = source.join("history.sqlite3");
        let target_path = target_dir.join("rust.sqlite3");

        fs::write(
            &settings_path,
            r#"{"language":"ne","theme":"dark","max_concurrent":5,"speed_limit_bps":0,"download_directory":"D:/Downloads","api_token":"must-not-import","integrations":{"refresh_token":"nested-secret","label":"safe"}}"#,
        ).unwrap();

        let legacy = Connection::open(&history_path).unwrap();
        legacy
            .execute_batch(
                "CREATE TABLE downloads (
                id TEXT PRIMARY KEY, url TEXT NOT NULL, filename TEXT NOT NULL,
                category TEXT NOT NULL DEFAULT 'Other', state TEXT NOT NULL,
                total_bytes INTEGER, downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL, completed_at TEXT, error TEXT
            );",
            )
            .unwrap();
        legacy.execute(
            "INSERT INTO downloads(id,url,filename,category,state,total_bytes,downloaded_bytes,created_at,completed_at,error)
             VALUES('old-1','https://example.test/archive.zip','archive.zip','Archive','completed',100,100,'2026-01-01T10:00:00','2026-01-01T10:01:00','')",
            []
        ).unwrap();
        legacy.execute(
            "INSERT INTO downloads(id,url,filename,category,state,total_bytes,downloaded_bytes,created_at)
             VALUES('signed-2','https://example.test/file.zip?token=secret','file.zip','Other','failed',NULL,0,'2026-01-02T10:00:00')",
            []
        ).unwrap();
        drop(legacy);
        let original_settings_bytes = fs::read(&settings_path).unwrap();
        let original_history_bytes = fs::read(&history_path).unwrap();

        let report = import_python_data(&source, &target_path).unwrap();
        assert!(report.settings_imported);
        assert_eq!(report.history_imported, 1);
        assert_eq!(report.sensitive_rows_skipped, 1);
        assert!(report.backup_directory.join("settings.json").exists());
        assert!(report.backup_directory.join("history.sqlite3").exists());
        assert!(
            settings_path.exists(),
            "the original Python settings file must remain untouched"
        );
        assert!(
            history_path.exists(),
            "the original Python history database must remain untouched"
        );
        assert_eq!(fs::read(&settings_path).unwrap(), original_settings_bytes);
        assert_eq!(
            fs::read(&history_path).unwrap(),
            original_history_bytes,
            "the backup process must not checkpoint or modify the original Python database"
        );
        let backup_db = Connection::open(report.backup_directory.join("history.sqlite3")).unwrap();
        let backed_up_rows: i64 = backup_db
            .query_row("SELECT COUNT(*) FROM downloads", [], |row| row.get(0))
            .unwrap();
        assert_eq!(
            backed_up_rows, 2,
            "backup must be a readable, complete SQLite snapshot"
        );
        drop(backup_db);

        let target = Connection::open(&target_path).unwrap();
        let (origin, path, category, state): (String, String, String, String) = target.query_row(
            "SELECT source_origin,source_path,category,legacy_state FROM legacy_download_history WHERE legacy_id='old-1'",
            [], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?))
        ).unwrap();
        assert_eq!(origin, "https://example.test");
        assert_eq!(path, "/archive.zip");
        assert_eq!(category, "Archive");
        assert_eq!(state, "completed");

        let raw_settings: String = target
            .query_row(
                "SELECT value_json FROM app_settings WHERE key='legacy.python_settings'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!raw_settings.contains("api_token"));
        assert!(!raw_settings.contains("nested-secret"));
        assert!(raw_settings.contains("safe"));
        let preferences: Value = serde_json::from_str(
            &target
                .query_row::<String, _, _>(
                    "SELECT value_json FROM app_settings WHERE key='app.preferences'",
                    [],
                    |row| row.get(0),
                )
                .unwrap(),
        )
        .unwrap();
        assert_eq!(preferences["language"], "nepali");
        assert_eq!(preferences["max_concurrent_downloads"], 5);

        // Verify the exact loader used by the desktop app sees imported preferences.
        let storage = crate::storage::Storage::open(&target_path).unwrap();
        let loaded = crate::settings::AppSettings::load(&storage).unwrap();
        assert_eq!(loaded.language, crate::settings::UiLanguage::Nepali);
        assert_eq!(loaded.theme, crate::settings::UiTheme::Dark);
        assert_eq!(loaded.max_concurrent_downloads, 5);
        assert_eq!(loaded.retry_attempts, 3);
        assert_eq!(loaded.max_bandwidth_bytes_per_second, None);
        drop(storage);
        drop(target);

        let repeated = import_python_data(&source, &target_path).unwrap();
        assert!(repeated.already_imported);
        let target = Connection::open(&target_path).unwrap();
        let count: i64 = target
            .query_row("SELECT COUNT(*) FROM legacy_download_history", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 1);
        let visible_count: i64 = target
            .query_row("SELECT COUNT(*) FROM download_history", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(visible_count, 1);
        let visible_status: String = target
            .query_row("SELECT status FROM download_history LIMIT 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(visible_status, "completed");

        let _ = fs::remove_dir_all(source);
        let _ = fs::remove_dir_all(target_dir);
    }

    #[test]
    fn imports_older_history_schema_without_optional_columns() {
        let source = temp_dir();
        let target_dir = temp_dir();
        let history_path = source.join("history.sqlite3");
        let target_path = target_dir.join("rust.sqlite3");

        let legacy = Connection::open(&history_path).unwrap();
        legacy
            .execute_batch(
                "CREATE TABLE downloads (
                id TEXT PRIMARY KEY, url TEXT NOT NULL, filename TEXT NOT NULL,
                state TEXT NOT NULL, total_bytes INTEGER,
                downloaded_bytes INTEGER NOT NULL, created_at TEXT NOT NULL
            );",
            )
            .unwrap();
        legacy.execute(
            "INSERT INTO downloads(id,url,filename,state,total_bytes,downloaded_bytes,created_at)
             VALUES('legacy-old','https://example.test/old.zip','old.zip','completed',50,50,'2025-01-01')",
            []
        ).unwrap();
        drop(legacy);

        let report = import_python_data(&source, &target_path).unwrap();
        assert_eq!(report.history_imported, 1);
        let target = Connection::open(&target_path).unwrap();
        let (category, completed): (String, Option<String>) = target.query_row(
            "SELECT category,completed_at FROM legacy_download_history WHERE legacy_id='legacy-old'",
            [], |row| Ok((row.get(0)?, row.get(1)?))
        ).unwrap();
        assert_eq!(category, "Other");
        assert_eq!(completed, None);

        let _ = fs::remove_dir_all(source);
        let _ = fs::remove_dir_all(target_dir);
    }

    #[test]
    fn online_backup_imports_committed_wal_rows_without_checkpointing_source() {
        let source = temp_dir();
        let target_dir = temp_dir();
        let history_path = source.join("history.sqlite3");
        let target_path = target_dir.join("rust.sqlite3");

        let legacy = Connection::open(&history_path).unwrap();
        legacy.pragma_update(None, "journal_mode", "WAL").unwrap();
        legacy.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        legacy
            .execute_batch(
                "CREATE TABLE downloads (
                id TEXT PRIMARY KEY, url TEXT NOT NULL, filename TEXT NOT NULL,
                state TEXT NOT NULL, total_bytes INTEGER,
                downloaded_bytes INTEGER NOT NULL, created_at TEXT NOT NULL
            );",
            )
            .unwrap();
        legacy.execute(
            "INSERT INTO downloads(id,url,filename,state,total_bytes,downloaded_bytes,created_at)
             VALUES('wal-row','https://example.test/wal.zip','wal.zip','completed',20,20,'2026-12-17')",
            []
        ).unwrap();

        let wal_path = PathBuf::from(format!("{}-wal", history_path.display()));
        assert!(
            wal_path.exists(),
            "test fixture must keep committed data in the WAL"
        );
        let source_bytes = fs::read(&history_path).unwrap();

        let report = import_python_data(&source, &target_path).unwrap();
        assert_eq!(report.history_imported, 1);
        assert_eq!(
            fs::read(&history_path).unwrap(),
            source_bytes,
            "online backup must not checkpoint or rewrite the source database"
        );

        let backup = Connection::open(report.backup_directory.join("history.sqlite3")).unwrap();
        let backup_count: i64 = backup
            .query_row(
                "SELECT COUNT(*) FROM downloads WHERE id='wal-row'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(backup_count, 1, "backup must include committed WAL content");
        drop(backup);

        let target = Connection::open(&target_path).unwrap();
        let imported_count: i64 = target
            .query_row(
                "SELECT COUNT(*) FROM legacy_download_history WHERE legacy_id='wal-row'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(imported_count, 1);
        drop(target);

        let repeated = import_python_data(&source, &target_path).unwrap();
        assert!(
            repeated.already_imported,
            "re-importing the same WAL-backed source snapshot must not duplicate records"
        );
        drop(legacy);

        let _ = fs::remove_dir_all(source);
        let _ = fs::remove_dir_all(target_dir);
    }

    #[test]
    fn normalizes_targets_with_multiple_not_yet_created_parent_directories() {
        let root = temp_dir();
        let target = root.join("new").join("nested").join("rust.sqlite3");
        let normalized = normalized_path(&target).unwrap();
        assert_eq!(
            normalized,
            fs::canonicalize(&root)
                .unwrap()
                .join("new")
                .join("nested")
                .join("rust.sqlite3")
        );
        assert!(
            !root.join("new").exists(),
            "normalization must not create directories"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn refuses_to_overwrite_the_python_source_database() {
        let source = temp_dir();
        let history_path = source.join("history.sqlite3");
        let legacy = Connection::open(&history_path).unwrap();
        legacy
            .execute_batch(
                "CREATE TABLE downloads (
                id TEXT PRIMARY KEY, url TEXT NOT NULL, filename TEXT NOT NULL,
                state TEXT NOT NULL, total_bytes INTEGER,
                downloaded_bytes INTEGER NOT NULL, created_at TEXT NOT NULL
            );",
            )
            .unwrap();
        drop(legacy);

        let original_bytes = fs::read(&history_path).unwrap();
        let error = import_python_data(&source, &history_path).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("must not overwrite a Python source file")
        );
        assert_eq!(fs::read(&history_path).unwrap(), original_bytes);

        let _ = fs::remove_dir_all(source);
    }

    #[test]
    fn rejects_credential_bearing_and_signed_urls() {
        assert!(sanitized_source_url("https://user:pass@example.test/a").is_none());
        assert!(sanitized_source_url("https://example.test/a?signature=private").is_none());
        assert!(sanitized_source_url("https://example.test/a#fragment").is_none());
        assert_eq!(
            sanitized_source_url("https://example.test:8443/a").unwrap(),
            ("https://example.test:8443".to_owned(), "/a".to_owned())
        );
    }
}
