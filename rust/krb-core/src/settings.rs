// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Settings, file-compatible with the Python v0.x `settings.json`.
//! Unknown keys are preserved so a rollback to v0.5.x keeps working.
use crate::cookies::SiteHeaders;
use crate::util::atomic_write;
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const APP_DIR_NAME: &str = "KRB DOWNLOADER";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    // ---- keys shared with Python v0.x ----
    pub language: String,
    pub theme: String,
    pub max_concurrent: u32,
    pub segments: u32,
    pub speed_limit_bps: u64,
    pub download_directory: String,
    pub update_checks: bool,
    pub update_skip_version: String,
    pub clipboard_monitor: bool,
    pub reduce_motion: bool,
    pub first_run: bool,
    pub schedule_start_at: String,
    pub schedule_stop_at: String,
    // ---- new in the Rust edition ----
    pub retries: u32,
    pub timeout_secs: u64,
    /// `http://host:port`, `socks5://host:port`; empty = system/no proxy.
    pub proxy: String,
    pub user_agent: String,
    /// Save into `<download_directory>/<Category>/`.
    pub category_subfolders: bool,
    pub category_rules: BTreeMap<String, Vec<String>>,
    pub site_headers: SiteHeaders,
    pub notify_on_complete: bool,
    /// Any key we do not know (written by another version) survives a save.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "ne".into(),
            theme: "dark".into(),
            max_concurrent: 3,
            segments: 8,
            speed_limit_bps: 0,
            download_directory: String::new(),
            update_checks: true,
            update_skip_version: String::new(),
            clipboard_monitor: false,
            reduce_motion: false,
            first_run: true,
            schedule_start_at: String::new(),
            schedule_stop_at: String::new(),
            retries: 5,
            timeout_secs: 30,
            proxy: String::new(),
            user_agent: String::new(),
            category_subfolders: false,
            category_rules: BTreeMap::new(),
            site_headers: SiteHeaders::new(),
            notify_on_complete: true,
            extra: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Clamp values into safe ranges (mirrors v0.x validation).
    pub fn sanitise(&mut self) {
        if !matches!(self.language.as_str(), "ne" | "en" | "hi") {
            self.language = "ne".into();
        }
        if !matches!(self.theme.as_str(), "dark" | "light" | "system") {
            self.theme = "dark".into();
        }
        self.max_concurrent = self.max_concurrent.clamp(1, 16);
        self.segments = self.segments.clamp(1, 32);
        self.retries = self.retries.min(20);
        self.timeout_secs = self.timeout_secs.clamp(5, 300);
        if crate::schedule::Schedule::from_strings(&self.schedule_start_at, &self.schedule_stop_at)
            .is_err()
        {
            self.schedule_start_at.clear();
            self.schedule_stop_at.clear();
        }
        if !self.proxy.is_empty() && reqwest::Proxy::all(&self.proxy).is_err() {
            self.proxy.clear();
        }
        if crate::cookies::validate_site_headers(&self.site_headers).is_err() {
            self.site_headers.clear();
        }
    }

    /// Load from disk. A missing or corrupt file yields defaults (corrupt file is kept as `.corrupt`).
    pub fn load(path: &Path) -> Self {
        let mut s = match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<Settings>(&bytes) {
                Ok(s) => s,
                Err(_) => {
                    let mut bad = path.as_os_str().to_owned();
                    bad.push(".corrupt");
                    let _ = std::fs::rename(path, PathBuf::from(bad));
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        };
        s.sanitise();
        s
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut clean = self.clone();
        clean.sanitise();
        atomic_write(path, &serde_json::to_vec_pretty(&clean)?)
    }
}

/// Same data-folder rule as v0.x: `portable.flag` beside the executable wins,
/// otherwise `%LOCALAPPDATA%\KRB DOWNLOADER` or `~/.local/share/KRB DOWNLOADER`.
pub fn resolve_data_dir(
    exe_dir: Option<&Path>,
    local_app_data: Option<PathBuf>,
    home: Option<PathBuf>,
) -> PathBuf {
    if let Some(dir) = exe_dir {
        if dir.join("portable.flag").exists() {
            return dir.join("data");
        }
    }
    let root = local_app_data
        .or_else(|| home.map(|h| h.join(".local").join("share")))
        .unwrap_or_else(|| PathBuf::from("."));
    root.join(APP_DIR_NAME)
}

pub fn default_data_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let lad = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty());
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    resolve_data_dir(exe_dir.as_deref(), lad, home)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_settings_roundtrip_keeps_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        std::fs::write(
            &p,
            r#"{"language":"hi","theme":"light","max_concurrent":99,"segments":4,"speed_limit_bps":1000,
               "download_directory":"/tmp/x","future_key":{"a":1},"schedule_start_at":"bad"}"#,
        )
        .unwrap();
        let s = Settings::load(&p);
        assert_eq!(s.language, "hi");
        assert_eq!(s.max_concurrent, 16);
        assert_eq!(s.segments, 4);
        assert!(s.schedule_start_at.is_empty());
        s.save(&p).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(v["future_key"]["a"], 1);
        assert_eq!(v["language"], "hi");
    }

    #[test]
    fn corrupt_settings_fall_back() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        std::fs::write(&p, b"{nope").unwrap();
        let s = Settings::load(&p);
        assert_eq!(s, Settings::default());
        assert!(dir.path().join("settings.json.corrupt").exists());
    }

    #[test]
    fn data_dir_rules() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            resolve_data_dir(Some(dir.path()), Some("/lad".into()), None),
            PathBuf::from("/lad").join(APP_DIR_NAME)
        );
        assert_eq!(
            resolve_data_dir(None, None, Some("/home/u".into())),
            PathBuf::from("/home/u/.local/share/KRB DOWNLOADER")
        );
        std::fs::write(dir.path().join("portable.flag"), b"").unwrap();
        assert_eq!(
            resolve_data_dir(Some(dir.path()), None, None),
            dir.path().join("data")
        );
    }
}
