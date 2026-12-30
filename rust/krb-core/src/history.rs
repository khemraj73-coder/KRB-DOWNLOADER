// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! SQLite download history. Same `downloads` table as Python v0.x
//! (`history.sqlite3`), extended with optional `path` and `sha256` columns so
//! both versions can read the same file. Credential-bearing URLs are never stored.
use crate::util::{url_has_secrets, validate_url};
use crate::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct HistoryRow {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub category: String,
    pub state: String,
    pub total_bytes: Option<i64>,
    pub downloaded_bytes: i64,
    pub created_at: Option<String>,
    pub completed_at: Option<String>,
    pub error: Option<String>,
    pub path: Option<String>,
    pub sha256: Option<String>,
}

pub struct History {
    db: Mutex<Connection>,
}

impl History {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let db = Connection::open(path)?;
        Self::init(db)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Self> {
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        db.execute_batch(
            "PRAGMA secure_delete=ON;
             PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS downloads (
                id TEXT PRIMARY KEY, url TEXT NOT NULL, filename TEXT NOT NULL,
                category TEXT NOT NULL DEFAULT 'Other', state TEXT NOT NULL,
                total_bytes INTEGER, downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, completed_at TEXT, error TEXT);",
        )?;
        let existing: Vec<String> = {
            let mut st = db.prepare("PRAGMA table_info(downloads)")?;
            let rows = st.query_map([], |r| r.get::<_, String>(1))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        for (col, def) in [
            ("category", "TEXT NOT NULL DEFAULT 'Other'"),
            ("total_bytes", "INTEGER"),
            ("downloaded_bytes", "INTEGER NOT NULL DEFAULT 0"),
            ("created_at", "TEXT"),
            ("completed_at", "TEXT"),
            ("error", "TEXT"),
            ("path", "TEXT"),
            ("sha256", "TEXT"),
        ] {
            if !existing.iter().any(|c| c == col) {
                db.execute_batch(&format!("ALTER TABLE downloads ADD COLUMN {col} {def}"))?;
            }
        }
        db.execute_batch(
            "UPDATE downloads SET created_at=CURRENT_TIMESTAMP WHERE created_at IS NULL;
             CREATE INDEX IF NOT EXISTS idx_downloads_created ON downloads(created_at);
             PRAGMA user_version = 2;",
        )?;
        Ok(Self { db: Mutex::new(db) })
    }

    /// Insert or replace a row. Returns `false` (and stores nothing) for URLs carrying secrets.
    pub fn upsert(&self, row: &HistoryRow) -> Result<bool> {
        let Ok(url) = validate_url(&row.url) else {
            return Ok(false);
        };
        if url_has_secrets(&url) {
            return Ok(false);
        }
        let db = self.db.lock().unwrap();
        db.execute(
            "INSERT INTO downloads (id,url,filename,category,state,total_bytes,downloaded_bytes,error,path,sha256,completed_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,CASE WHEN ?5='completed' THEN CURRENT_TIMESTAMP END)
             ON CONFLICT(id) DO UPDATE SET filename=excluded.filename, category=excluded.category,
               state=excluded.state, total_bytes=excluded.total_bytes,
               downloaded_bytes=excluded.downloaded_bytes, error=excluded.error, path=excluded.path,
               sha256=excluded.sha256,
               completed_at=CASE WHEN excluded.state='completed' THEN COALESCE(completed_at, CURRENT_TIMESTAMP) ELSE completed_at END",
            params![
                row.id, row.url, row.filename, row.category, row.state, row.total_bytes, row.downloaded_bytes,
                row.error, row.path, row.sha256
            ],
        )?;
        Ok(true)
    }

    /// Newest first. Also purges any legacy row whose URL carries secrets (as v0.x does).
    pub fn list(&self, limit: u32, search: &str) -> Result<Vec<HistoryRow>> {
        let db = self.db.lock().unwrap();
        let ids: Vec<(String, String)> = {
            let mut st = db.prepare("SELECT id,url FROM downloads")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        for (id, url) in ids {
            let bad = validate_url(&url)
                .map(|u| url_has_secrets(&u))
                .unwrap_or(true);
            if bad {
                db.execute("DELETE FROM downloads WHERE id=?1", [id])?;
            }
        }
        let pattern = format!("%{}%", search.replace('%', "\\%").replace('_', "\\_"));
        let mut st = db.prepare(
            "SELECT id,url,filename,category,state,total_bytes,downloaded_bytes,created_at,completed_at,error,path,sha256
             FROM downloads WHERE (?1 = '%%' OR filename LIKE ?1 ESCAPE '\\' OR url LIKE ?1 ESCAPE '\\')
             ORDER BY created_at DESC, rowid DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![pattern, limit.clamp(1, 10_000)], |r| {
            Ok(HistoryRow {
                id: r.get(0)?,
                url: r.get(1)?,
                filename: r.get(2)?,
                category: r.get(3)?,
                state: r.get(4)?,
                total_bytes: r.get(5)?,
                downloaded_bytes: r.get(6)?,
                created_at: r.get(7)?,
                completed_at: r.get(8)?,
                error: r.get(9)?,
                path: r.get(10)?,
                sha256: r.get(11)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn get(&self, id: &str) -> Result<Option<String>> {
        let db = self.db.lock().unwrap();
        Ok(db
            .query_row("SELECT state FROM downloads WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.db
            .lock()
            .unwrap()
            .execute("DELETE FROM downloads WHERE id=?1", [id])?;
        Ok(())
    }

    /// Remove finished/failed/cancelled rows; keeps active ones.
    pub fn clear_finished(&self) -> Result<usize> {
        let db = self.db.lock().unwrap();
        let n = db.execute(
            "DELETE FROM downloads WHERE state IN ('completed','failed','cancelled')",
            [],
        )?;
        let _ = db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, url: &str, state: &str) -> HistoryRow {
        HistoryRow {
            id: id.into(),
            url: url.into(),
            filename: format!("{id}.zip"),
            category: "Archives".into(),
            state: state.into(),
            total_bytes: Some(10),
            downloaded_bytes: 10,
            created_at: None,
            completed_at: None,
            error: None,
            path: None,
            sha256: None,
        }
    }

    #[test]
    fn stores_and_refuses_secrets() {
        let h = History::in_memory().unwrap();
        assert!(h
            .upsert(&row("a", "https://example.com/a.zip", "completed"))
            .unwrap());
        assert!(!h
            .upsert(&row("b", "https://example.com/b.zip?token=x", "completed"))
            .unwrap());
        assert!(!h
            .upsert(&row("c", "https://u:p@example.com/c.zip", "completed"))
            .unwrap());
        let l = h.list(100, "").unwrap();
        assert_eq!(l.len(), 1);
        assert!(l[0].completed_at.is_some());
        assert_eq!(h.list(100, "zzz").unwrap().len(), 0);
        assert_eq!(h.list(100, "a.zip").unwrap().len(), 1);
        assert_eq!(h.clear_finished().unwrap(), 1);
    }

    #[test]
    fn opens_python_v0_database_and_purges_legacy_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("history.sqlite3");
        {
            let db = Connection::open(&p).unwrap();
            // Exact v0.1 shape (before migrations added columns).
            db.execute_batch(
                "CREATE TABLE downloads (id TEXT PRIMARY KEY, url TEXT NOT NULL, filename TEXT NOT NULL, state TEXT NOT NULL);
                 INSERT INTO downloads VALUES ('old','https://example.com/old.iso','old.iso','completed');
                 INSERT INTO downloads VALUES ('leak','https://example.com/x?sig=1','x','completed');",
            )
            .unwrap();
        }
        let h = History::open(&p).unwrap();
        let l = h.list(10, "").unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].filename, "old.iso");
        assert_eq!(l[0].category, "Other");
    }
}
