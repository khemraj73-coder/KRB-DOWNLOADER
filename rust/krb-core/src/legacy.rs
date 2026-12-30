// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Migration from the Python v0.x app.
//!
//! The Rust edition reads the *same* data folder and file formats
//! (`settings.json`, `history.sqlite3`), so no conversion is required.
//! Before the first write we take a one-time backup so the owner can roll back
//! to v0.5.x with the original files.
use crate::Result;
use std::path::{Path, PathBuf};

pub const BACKUP_DIR: &str = "backup-v0";
const MARKER: &str = ".rust-migrated";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MigrationReport {
    pub backed_up: Vec<String>,
    pub already_done: bool,
}

pub fn migrate(data_dir: &Path) -> Result<MigrationReport> {
    std::fs::create_dir_all(data_dir)?;
    if data_dir.join(MARKER).exists() {
        return Ok(MigrationReport {
            already_done: true,
            ..Default::default()
        });
    }
    let backup = data_dir.join(BACKUP_DIR);
    let mut report = MigrationReport::default();
    for name in [
        "settings.json",
        "history.sqlite3",
        "history.sqlite3-wal",
        "queue.json",
    ] {
        let src = data_dir.join(name);
        if src.is_file() {
            std::fs::create_dir_all(&backup)?;
            let dst: PathBuf = backup.join(name);
            if !dst.exists() {
                std::fs::copy(&src, &dst)?;
            }
            report.backed_up.push(name.to_string());
        }
    }
    std::fs::write(data_dir.join(MARKER), crate::meta::VERSION)?;
    Ok(report)
}

/// Import settings/history from another folder (e.g. an old portable copy)
/// without overwriting anything that already exists here.
pub fn import_from(src_dir: &Path, data_dir: &Path) -> Result<Vec<String>> {
    std::fs::create_dir_all(data_dir)?;
    let mut copied = Vec::new();
    for name in ["settings.json", "history.sqlite3"] {
        let src = src_dir.join(name);
        let dst = data_dir.join(name);
        if src.is_file() && !dst.exists() {
            std::fs::copy(&src, &dst)?;
            copied.push(name.to_string());
        }
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backs_up_once() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("settings.json"), b"{\"language\":\"en\"}").unwrap();
        let r = migrate(d.path()).unwrap();
        assert_eq!(r.backed_up, vec!["settings.json"]);
        assert!(d.path().join(BACKUP_DIR).join("settings.json").exists());
        assert!(migrate(d.path()).unwrap().already_done);
    }
    #[test]
    fn import_does_not_overwrite() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::write(a.path().join("settings.json"), b"A").unwrap();
        std::fs::write(a.path().join("history.sqlite3"), b"H").unwrap();
        std::fs::write(b.path().join("settings.json"), b"B").unwrap();
        assert_eq!(
            import_from(a.path(), b.path()).unwrap(),
            vec!["history.sqlite3"]
        );
        assert_eq!(std::fs::read(b.path().join("settings.json")).unwrap(), b"B");
    }
}
