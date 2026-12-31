// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

//! Read-only migration from legacy Python v0.5 SQLite (`history.db`, `user_version = 2`)
//! and `settings.json`. Never mutates the original Python files.

use crate::db::Database;
use krb_core::config::{AppSettings, UiLanguage, UiTheme};
use krb_core::error::{KrbError, KrbResult};
use krb_core::model::{DownloadItem, DownloadState};
use krb_core::security::is_history_safe_url;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationReport {
    pub migrated_downloads: usize,
    pub skipped_unsafe_urls: usize,
    pub migrated_settings: bool,
    pub backup_created: Option<String>,
}

/// Migrate Python v0.5 settings and history database into the Rust v2 store without modifying source.
pub fn migrate_python_data(
    python_data_dir: &Path,
    target_db: &Database,
) -> KrbResult<(AppSettings, MigrationReport)> {
    let mut settings = AppSettings::default();
    let mut migrated_settings = false;

    let legacy_settings_path = python_data_dir.join("settings.json");
    if legacy_settings_path.exists() {
        if let Ok(raw) = std::fs::read_to_string(&legacy_settings_path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(lang) = val.get("language").and_then(|v| v.as_str()) {
                    settings.language = match lang {
                        "en" => UiLanguage::En,
                        "hi" => UiLanguage::Hi,
                        _ => UiLanguage::Ne,
                    };
                }
                if let Some(theme) = val.get("theme").and_then(|v| v.as_str()) {
                    settings.theme = match theme {
                        "light" => UiTheme::Light,
                        "system" => UiTheme::System,
                        _ => UiTheme::Dark,
                    };
                }
                if let Some(mc) = val.get("max_concurrent").and_then(|v| v.as_u64()) {
                    settings.max_concurrent = mc.clamp(1, 16) as u8;
                }
                if let Some(seg) = val.get("segments").and_then(|v| v.as_u64()) {
                    settings.segments = seg.clamp(1, 32) as u8;
                }
                if let Some(bps) = val.get("speed_limit_bps").and_then(|v| v.as_u64()) {
                    settings.speed_limit_bps = bps;
                }
                if let Some(dir) = val.get("download_directory").and_then(|v| v.as_str()) {
                    if !dir.is_empty() {
                        settings.download_directory = dir.to_string();
                    }
                }
                if let Some(rm) = val.get("reduce_motion").and_then(|v| v.as_bool()) {
                    settings.reduce_motion = rm;
                }
                if let Some(cm) = val.get("clipboard_monitor").and_then(|v| v.as_bool()) {
                    settings.clipboard_monitor = cm;
                }
                if let Some(s) = val.get("schedule_start_at").and_then(|v| v.as_str()) {
                    if !s.is_empty() {
                        settings.schedule_start_at = Some(s.to_string());
                    }
                }
                if let Some(e) = val.get("schedule_stop_at").and_then(|v| v.as_str()) {
                    if !e.is_empty() {
                        settings.schedule_stop_at = Some(e.to_string());
                    }
                }
                // Intentional security upgrade: never auto-enable unsigned updates on migration.
                settings.update_checks = false;
                settings.first_run = false;
                settings.clamp();
                migrated_settings = true;
            }
        }
    }

    let mut migrated_downloads = 0usize;
    let mut skipped_unsafe_urls = 0usize;
    let mut backup_created = None;

    let legacy_db_path = python_data_dir.join("history.db");
    if legacy_db_path.exists() {
        let backup_path = target_db
            .path()
            .with_extension("pre-migration-backup.db");
        let _ = target_db.backup_to(&backup_path);
        backup_created = Some(backup_path.to_string_lossy().to_string());

        let conn = Connection::open_with_flags(
            &legacy_db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| KrbError::Database(format!("Failed to open legacy Python DB: {e}")))?;

        let mut stmt = conn
            .prepare(
                "SELECT id, url, filename, category, state, total_bytes, downloaded_bytes
                 FROM downloads",
            )
            .map_err(|e| KrbError::Database(format!("Legacy schema mismatch: {e}")))?;

        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            })
            .map_err(|e| KrbError::Database(e.to_string()))?;

        for row in rows {
            let (id, url, filename, category, state_s, total, done) =
                row.map_err(|e| KrbError::Database(e.to_string()))?;
            if !is_history_safe_url(&url) {
                skipped_unsafe_urls += 1;
                continue;
            }
            let mut item = DownloadItem::new(url, filename, settings.download_directory.clone(), category);
            item.id = id;
            item.state = DownloadState::from_db_str(&state_s);
            item.total_bytes = total.map(|v| v.max(0) as u64);
            item.downloaded_bytes = done.max(0) as u64;
            // Free-form legacy `error` text intentionally dropped to avoid leaking secrets.
            target_db.upsert_download(&item)?;
            migrated_downloads += 1;
        }
    }

    Ok((
        settings,
        MigrationReport {
            migrated_downloads,
            skipped_unsafe_urls,
            migrated_settings,
            backup_created,
        },
    ))
}
