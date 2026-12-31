// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

use chrono::{DateTime, Utc};
use krb_core::error::{KrbError, KrbResult};
use krb_core::model::{
    DownloadItem, DownloadState, MediaItem, Playlist, ProtocolKind, QueuePriority,
};
use krb_core::security::is_history_safe_url;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const SCHEMA_VERSION: i32 = 3;

#[derive(Clone)]
pub struct Database {
    path: PathBuf,
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: impl AsRef<Path>) -> KrbResult<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&path).map_err(|e| KrbError::Database(e.to_string()))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA secure_delete = ON;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 10000;",
        )
        .map_err(|e| KrbError::Database(e.to_string()))?;

        let db = Self {
            path,
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn migrate(&self) -> KrbResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| KrbError::Database(e.to_string()))?;
        let current: i32 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(|e| KrbError::Database(e.to_string()))?;

        if current < 3 {
            conn.execute_batch(
                "BEGIN IMMEDIATE;

                 CREATE TABLE IF NOT EXISTS downloads (
                     id TEXT PRIMARY KEY,
                     url TEXT NOT NULL,
                     filename TEXT NOT NULL,
                     destination_dir TEXT NOT NULL DEFAULT '',
                     category TEXT NOT NULL DEFAULT 'Other',
                     protocol TEXT NOT NULL DEFAULT 'auto',
                     state TEXT NOT NULL,
                     priority INTEGER NOT NULL DEFAULT 1,
                     total_bytes INTEGER,
                     downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                     etag TEXT,
                     last_modified TEXT,
                     expected_sha256 TEXT,
                     error TEXT,
                     created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                     completed_at TEXT
                 );
                 CREATE INDEX IF NOT EXISTS idx_downloads_created ON downloads(created_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_downloads_state ON downloads(state);

                 CREATE TABLE IF NOT EXISTS media_library (
                     id TEXT PRIMARY KEY,
                     path TEXT NOT NULL UNIQUE,
                     title TEXT NOT NULL,
                     media_type TEXT NOT NULL,
                     duration_seconds REAL,
                     width INTEGER,
                     height INTEGER,
                     video_codec TEXT,
                     audio_codec TEXT,
                     size_bytes INTEGER NOT NULL DEFAULT 0,
                     thumbnail_path TEXT,
                     last_position_seconds REAL NOT NULL DEFAULT 0,
                     favorite INTEGER NOT NULL DEFAULT 0,
                     added_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                     last_played_at TEXT
                 );
                 CREATE INDEX IF NOT EXISTS idx_media_added ON media_library(added_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_media_fav ON media_library(favorite);

                 CREATE TABLE IF NOT EXISTS playlists (
                     id TEXT PRIMARY KEY,
                     name TEXT NOT NULL,
                     item_ids_json TEXT NOT NULL DEFAULT '[]',
                     created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
                 );

                 CREATE TABLE IF NOT EXISTS legacy_import_audit (
                     source_fingerprint TEXT PRIMARY KEY,
                     imported_rows INTEGER NOT NULL,
                     imported_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
                 );

                 PRAGMA user_version = 3;
                 COMMIT;",
            )
            .map_err(|e| KrbError::Database(e.to_string()))?;
        }
        let _ = SCHEMA_VERSION;
        Ok(())
    }

    /// Create a consistent SQLite online backup at `backup_path`.
    pub fn backup_to(&self, backup_path: impl AsRef<Path>) -> KrbResult<()> {
        let dest = backup_path.as_ref();
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = self
            .conn
            .lock()
            .map_err(|e| KrbError::Database(e.to_string()))?;
        let mut dst = Connection::open(dest).map_err(|e| KrbError::Database(e.to_string()))?;
        let backup = rusqlite::backup::Backup::new(&conn, &mut dst)
            .map_err(|e| KrbError::Database(e.to_string()))?;
        backup
            .run_to_completion(100, std::time::Duration::from_millis(50), None)
            .map_err(|e| KrbError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn upsert_download(&self, item: &DownloadItem) -> KrbResult<()> {
        if !is_history_safe_url(&item.url) {
            return Err(KrbError::SecurityViolation(
                "Credential-bearing or query-signed URLs are never persisted to SQLite history"
                    .into(),
            ));
        }
        let conn = self
            .conn
            .lock()
            .map_err(|e| KrbError::Database(e.to_string()))?;
        conn.execute(
            "INSERT INTO downloads (
                id, url, filename, destination_dir, category, protocol, state, priority,
                total_bytes, downloaded_bytes, etag, last_modified, expected_sha256,
                error, created_at, completed_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT(id) DO UPDATE SET
                url = excluded.url,
                filename = excluded.filename,
                destination_dir = excluded.destination_dir,
                category = excluded.category,
                protocol = excluded.protocol,
                state = excluded.state,
                priority = excluded.priority,
                total_bytes = excluded.total_bytes,
                downloaded_bytes = excluded.downloaded_bytes,
                etag = excluded.etag,
                last_modified = excluded.last_modified,
                expected_sha256 = excluded.expected_sha256,
                error = excluded.error,
                completed_at = COALESCE(excluded.completed_at, downloads.completed_at)",
            params![
                item.id,
                item.url,
                item.filename,
                item.destination_dir,
                item.category,
                format!("{:?}", item.protocol).to_lowercase(),
                item.state.as_db_str(),
                item.priority as i32,
                item.total_bytes.map(|v| v as i64),
                item.downloaded_bytes as i64,
                item.etag,
                item.last_modified,
                item.expected_sha256,
                item.error,
                item.created_at.to_rfc3339(),
                item.completed_at.map(|d| d.to_rfc3339()),
            ],
        )
        .map_err(|e| KrbError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn list_downloads(&self, limit: usize) -> KrbResult<Vec<DownloadItem>> {
        let clamped = limit.clamp(1, 10_000) as i64;
        let conn = self
            .conn
            .lock()
            .map_err(|e| KrbError::Database(e.to_string()))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, url, filename, destination_dir, category, protocol, state, priority,
                        total_bytes, downloaded_bytes, etag, last_modified, expected_sha256,
                        error, created_at, completed_at
                 FROM downloads ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|e| KrbError::Database(e.to_string()))?;

        let rows = stmt
            .query_map(params![clamped], |row| {
                let state_s: String = row.get(6)?;
                let prio_i: i32 = row.get(7)?;
                let total: Option<i64> = row.get(8)?;
                let done: i64 = row.get(9)?;
                let created_s: String = row.get(14)?;
                let completed_s: Option<String> = row.get(15)?;
                Ok(DownloadItem {
                    id: row.get(0)?,
                    url: row.get(1)?,
                    filename: row.get(2)?,
                    destination_dir: row.get(3)?,
                    category: row.get(4)?,
                    protocol: match row.get::<_, String>(5)?.as_str() {
                        "http" => ProtocolKind::Http,
                        "https" => ProtocolKind::Https,
                        "ftp" => ProtocolKind::Ftp,
                        "ftps" => ProtocolKind::Ftps,
                        "hls" => ProtocolKind::Hls,
                        _ => ProtocolKind::Auto,
                    },
                    state: DownloadState::from_db_str(&state_s),
                    priority: match prio_i {
                        0 => QueuePriority::Low,
                        2 => QueuePriority::High,
                        _ => QueuePriority::Normal,
                    },
                    total_bytes: total.map(|v| v.max(0) as u64),
                    downloaded_bytes: done.max(0) as u64,
                    speed_bps: 0.0,
                    eta_seconds: None,
                    segments: Vec::new(),
                    etag: row.get(10)?,
                    last_modified: row.get(11)?,
                    expected_sha256: row.get(12)?,
                    error: row.get(13)?,
                    retry_count: 0,
                    supports_range: false,
                    created_at: DateTime::parse_from_rfc3339(&created_s)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                    completed_at: completed_s.and_then(|s| {
                        DateTime::parse_from_rfc3339(&s)
                            .map(|d| d.with_timezone(&Utc))
                            .ok()
                    }),
                })
            })
            .map_err(|e| KrbError::Database(e.to_string()))?;

        let mut items = Vec::new();
        for r in rows {
            items.push(r.map_err(|e| KrbError::Database(e.to_string()))?);
        }
        Ok(items)
    }

    pub fn upsert_media(&self, item: &MediaItem) -> KrbResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| KrbError::Database(e.to_string()))?;
        conn.execute(
            "INSERT INTO media_library (
                id, path, title, media_type, duration_seconds, width, height,
                video_codec, audio_codec, size_bytes, thumbnail_path,
                last_position_seconds, favorite, added_at, last_played_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(path) DO UPDATE SET
                title = excluded.title,
                duration_seconds = excluded.duration_seconds,
                width = excluded.width,
                height = excluded.height,
                video_codec = excluded.video_codec,
                audio_codec = excluded.audio_codec,
                size_bytes = excluded.size_bytes,
                thumbnail_path = COALESCE(excluded.thumbnail_path, media_library.thumbnail_path)",
            params![
                item.id,
                item.path,
                item.title,
                item.media_type,
                item.duration_seconds,
                item.width.map(|v| v as i64),
                item.height.map(|v| v as i64),
                item.video_codec,
                item.audio_codec,
                item.size_bytes as i64,
                item.thumbnail_path,
                item.last_position_seconds,
                if item.favorite { 1 } else { 0 },
                item.added_at.to_rfc3339(),
                item.last_played_at.map(|d| d.to_rfc3339()),
            ],
        )
        .map_err(|e| KrbError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn update_playback_position(&self, media_id: &str, position_seconds: f64) -> KrbResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| KrbError::Database(e.to_string()))?;
        conn.execute(
            "UPDATE media_library SET last_position_seconds = ?1, last_played_at = ?2 WHERE id = ?3",
            params![position_seconds.max(0.0), Utc::now().to_rfc3339(), media_id],
        )
        .map_err(|e| KrbError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn list_media(&self) -> KrbResult<Vec<MediaItem>> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| KrbError::Database(e.to_string()))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, path, title, media_type, duration_seconds, width, height,
                        video_codec, audio_codec, size_bytes, thumbnail_path,
                        last_position_seconds, favorite, added_at, last_played_at
                 FROM media_library ORDER BY added_at DESC",
            )
            .map_err(|e| KrbError::Database(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                let added_s: String = row.get(13)?;
                let played_s: Option<String> = row.get(14)?;
                Ok(MediaItem {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    title: row.get(2)?,
                    media_type: row.get(3)?,
                    duration_seconds: row.get(4)?,
                    width: row.get::<_, Option<i64>>(5)?.map(|v| v as u32),
                    height: row.get::<_, Option<i64>>(6)?.map(|v| v as u32),
                    video_codec: row.get(7)?,
                    audio_codec: row.get(8)?,
                    size_bytes: row.get::<_, i64>(9)?.max(0) as u64,
                    thumbnail_path: row.get(10)?,
                    last_position_seconds: row.get(11)?,
                    favorite: row.get::<_, i32>(12)? != 0,
                    added_at: DateTime::parse_from_rfc3339(&added_s)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                    last_played_at: played_s.and_then(|s| {
                        DateTime::parse_from_rfc3339(&s)
                            .map(|d| d.with_timezone(&Utc))
                            .ok()
                    }),
                })
            })
            .map_err(|e| KrbError::Database(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| KrbError::Database(e.to_string()))?);
        }
        Ok(out)
    }

    pub fn save_playlist(&self, playlist: &Playlist) -> KrbResult<()> {
        let json = serde_json::to_string(&playlist.item_ids)?;
        let conn = self
            .conn
            .lock()
            .map_err(|e| KrbError::Database(e.to_string()))?;
        conn.execute(
            "INSERT INTO playlists (id, name, item_ids_json, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, item_ids_json = excluded.item_ids_json",
            params![playlist.id, playlist.name, json, playlist.created_at.to_rfc3339()],
        )
        .map_err(|e| KrbError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn delete_download(&self, id: &str) -> KrbResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|e| KrbError::Database(e.to_string()))?;
        conn.execute("DELETE FROM downloads WHERE id = ?1", params![id])
            .map_err(|e| KrbError::Database(e.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use krb_core::model::MediaItem;

    fn temp_db(name: &str) -> (Database, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("krb-storage-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("history.db");
        (Database::open(&path).unwrap(), dir)
    }

    #[test]
    fn paused_and_downloading_state_survives_reopen() {
        let (db, dir) = temp_db("reopen");
        let mut paused = DownloadItem::new(
            "https://example.org/movie.mp4".into(),
            "movie.mp4".into(),
            "/tmp".into(),
            "Video".into(),
        );
        paused.state = DownloadState::Paused;
        paused.priority = QueuePriority::High;
        paused.downloaded_bytes = 1234;
        paused.etag = Some("\"abc\"".into());
        db.upsert_download(&paused).unwrap();
        let mut ftp = DownloadItem::new(
            "ftps://files.example.org/a.zip".into(),
            "a.zip".into(),
            "/tmp".into(),
            "Archives".into(),
        );
        ftp.state = DownloadState::Downloading;
        ftp.protocol = ProtocolKind::Ftps;
        db.upsert_download(&ftp).unwrap();
        drop(db);

        let db = Database::open(dir.join("history.db")).unwrap();
        let items = db.list_downloads(10).unwrap();
        let got_paused = items.iter().find(|i| i.id == paused.id).unwrap();
        assert_eq!(got_paused.state, DownloadState::Paused);
        assert_eq!(got_paused.priority, QueuePriority::High);
        assert_eq!(got_paused.downloaded_bytes, 1234);
        assert_eq!(got_paused.etag.as_deref(), Some("\"abc\""));
        let got_ftp = items.iter().find(|i| i.id == ftp.id).unwrap();
        assert_eq!(got_ftp.state, DownloadState::Downloading);
        assert_eq!(got_ftp.protocol, ProtocolKind::Ftps);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upsert_updates_priority_and_state_on_conflict() {
        let (db, dir) = temp_db("upsert");
        let mut item = DownloadItem::new(
            "https://example.org/a.bin".into(),
            "a.bin".into(),
            "/tmp".into(),
            "Other".into(),
        );
        db.upsert_download(&item).unwrap();
        item.state = DownloadState::Paused;
        item.priority = QueuePriority::Low;
        db.upsert_download(&item).unwrap();
        let items = db.list_downloads(10).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].state, DownloadState::Paused);
        assert_eq!(items[0].priority, QueuePriority::Low);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn media_upsert_dedupes_by_path() {
        let (db, dir) = temp_db("media");
        let media = MediaItem {
            id: "m1".into(),
            path: "/tmp/movie.mp4".into(),
            title: "movie".into(),
            media_type: "Video".into(),
            duration_seconds: None,
            width: None,
            height: None,
            video_codec: None,
            audio_codec: None,
            size_bytes: 42,
            thumbnail_path: None,
            last_position_seconds: 0.0,
            favorite: false,
            added_at: Utc::now(),
            last_played_at: None,
        };
        db.upsert_media(&media).unwrap();
        db.upsert_media(&media).unwrap();
        assert_eq!(db.list_media().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
