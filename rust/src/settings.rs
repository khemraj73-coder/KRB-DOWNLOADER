//! Typed, validated application settings persisted through SQLite.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::storage::Storage;

const SETTINGS_KEY: &str = "app.preferences";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UiTheme {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    Nepali,
    #[default]
    English,
    Hindi,
}

/// User preferences shared by the future CLI and desktop front ends.
/// Optional bandwidth is expressed in bytes per second; None means unlimited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: UiTheme,
    pub language: UiLanguage,
    pub max_concurrent_downloads: u8,
    pub retry_attempts: u8,
    pub max_bandwidth_bytes_per_second: Option<u64>,
    /// Optional default directory for downloads; empty keeps the current directory behavior.
    pub download_directory: String,
    /// Whether the user has acknowledged the first-run safety and alpha notice.
    pub onboarding_completed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: UiTheme::System,
            language: UiLanguage::English,
            max_concurrent_downloads: 3,
            retry_attempts: 3,
            max_bandwidth_bytes_per_second: None,
            download_directory: String::new(),
            onboarding_completed: false,
        }
    }
}

impl AppSettings {
    /// Load saved preferences, or return defaults on a first run.
    pub fn load(storage: &Storage) -> Result<Self> {
        let settings = storage
            .get_setting::<Self>(SETTINGS_KEY)?
            .unwrap_or_default();
        settings.validate()?;
        Ok(settings)
    }

    /// Validate and persist preferences as a single JSON value.
    pub fn save(&self, storage: &Storage) -> Result<()> {
        self.validate()?;
        storage.set_setting(SETTINGS_KEY, self)
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=16).contains(&self.max_concurrent_downloads) {
            bail!("Maximum concurrent downloads must be between 1 and 16");
        }
        if !(1..=5).contains(&self.retry_attempts) {
            bail!("Retry attempts must be between 1 and 5");
        }
        if self.max_bandwidth_bytes_per_second == Some(0) {
            bail!("Bandwidth limit must be greater than zero, or disabled");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn test_database() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "krb-settings-{}-{nonce}.sqlite3",
            std::process::id()
        ))
    }

    #[test]
    fn defaults_are_valid_and_load_without_saved_values() {
        let path = test_database();
        let storage = Storage::open(&path).unwrap();
        let settings = AppSettings::load(&storage).unwrap();

        assert_eq!(settings, AppSettings::default());
        settings.validate().unwrap();

        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn settings_round_trip_through_sqlite() {
        let path = test_database();
        let storage = Storage::open(&path).unwrap();
        let settings = AppSettings {
            theme: UiTheme::Dark,
            language: UiLanguage::Nepali,
            max_concurrent_downloads: 5,
            retry_attempts: 4,
            max_bandwidth_bytes_per_second: Some(2_000_000),
            download_directory: "D:/Downloads".to_owned(),
            onboarding_completed: true,
        };

        settings.save(&storage).unwrap();
        assert_eq!(AppSettings::load(&storage).unwrap(), settings);

        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn legacy_settings_without_download_directory_use_empty_default() {
        let json = r#"{"theme":"dark","language":"nepali","max_concurrent_downloads":4,"retry_attempts":2,"max_bandwidth_bytes_per_second":null}"#;
        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.download_directory, "");
        assert!(!settings.onboarding_completed);
        assert_eq!(settings.theme, UiTheme::Dark);
        assert_eq!(settings.language, UiLanguage::Nepali);
    }

    #[test]
    fn rejects_unsafe_operational_limits() {
        let path = test_database();
        let storage = Storage::open(&path).unwrap();

        let invalid_concurrency = AppSettings {
            max_concurrent_downloads: 0,
            ..AppSettings::default()
        };
        assert!(invalid_concurrency.save(&storage).is_err());

        let invalid_retries = AppSettings {
            retry_attempts: 6,
            ..AppSettings::default()
        };
        assert!(invalid_retries.save(&storage).is_err());

        let invalid_bandwidth = AppSettings {
            max_bandwidth_bytes_per_second: Some(0),
            ..AppSettings::default()
        };
        assert!(invalid_bandwidth.save(&storage).is_err());

        drop(storage);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }
}
