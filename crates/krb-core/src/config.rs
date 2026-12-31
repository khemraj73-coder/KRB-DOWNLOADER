// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    #[default]
    Ne,
    En,
    Hi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UiTheme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub language: UiLanguage,
    pub theme: UiTheme,
    pub accent_color: String,
    pub max_concurrent: u8,
    pub segments: u8,
    pub speed_limit_bps: u64,
    pub download_directory: String,
    pub update_checks: bool,
    pub clipboard_monitor: bool,
    pub reduce_motion: bool,
    pub first_run: bool,
    pub schedule_start_at: Option<String>,
    pub schedule_stop_at: Option<String>,
    pub auto_categorize: bool,
    pub auto_add_to_library: bool,
    pub shutdown_when_done: bool,
    pub buffer_size_kib: usize,
    pub max_retries: u32,
    pub browser_handoff_enabled: bool,
    pub browser_handoff_port: u16,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: UiLanguage::Ne,
            theme: UiTheme::Dark,
            accent_color: "#38bdf8".into(),
            max_concurrent: 3,
            segments: 8,
            speed_limit_bps: 0,
            download_directory: default_download_dir(),
            update_checks: false, // Opt-in signed updates only
            clipboard_monitor: false,
            reduce_motion: false,
            first_run: true,
            schedule_start_at: None,
            schedule_stop_at: None,
            auto_categorize: true,
            auto_add_to_library: true,
            shutdown_when_done: false,
            buffer_size_kib: 64,
            max_retries: 6,
            browser_handoff_enabled: false,
            browser_handoff_port: 8765,
        }
    }
}

impl AppSettings {
    pub fn clamp(&mut self) {
        self.max_concurrent = self.max_concurrent.clamp(1, 16);
        self.segments = self.segments.clamp(1, 32);
        self.speed_limit_bps = self.speed_limit_bps.min(10_000_000_000);
        self.buffer_size_kib = self.buffer_size_kib.clamp(16, 4096);
        self.max_retries = self.max_retries.clamp(0, 20);
        if !is_valid_schedule_pair(
            self.schedule_start_at.as_deref(),
            self.schedule_stop_at.as_deref(),
        ) {
            self.schedule_start_at = None;
            self.schedule_stop_at = None;
        }
    }
}

pub fn default_download_dir() -> String {
    dirs::download_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .to_string_lossy()
        .to_string()
}

/// Resolve application data directory with portable-mode support (`portable.flag`).
pub fn resolve_data_dir(portable_marker: Option<&Path>) -> PathBuf {
    if let Some(marker) = portable_marker {
        if marker.exists() {
            if let Some(parent) = marker.parent() {
                return parent.join("data");
            }
        }
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("KRB DOWNLOADER")
}

/// Validate local ISO schedule timestamps without timezone suffixes.
pub fn is_valid_schedule_pair(start: Option<&str>, stop: Option<&str>) -> bool {
    let parse = |s: &str| {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M")
            .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"))
            .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M"))
            .ok()
    };
    match (start.filter(|s| !s.is_empty()), stop.filter(|s| !s.is_empty())) {
        (None, None) => true,
        (Some(s), None) => parse(s).is_some(),
        (None, Some(e)) => parse(e).is_some(),
        (Some(s), Some(e)) => match (parse(s), parse(e)) {
            (Some(st), Some(et)) => et > st,
            _ => false,
        },
    }
}
