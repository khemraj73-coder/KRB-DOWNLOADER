// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! KRB DOWNLOADER core engine.
//!
//! Everything here works fully offline except the actual network transfers and
//! the optional update check. No telemetry, no accounts, no tracking.

pub mod categories;
pub mod checksum;
pub mod cookies;
pub mod engine;
pub mod error;
pub mod history;
pub mod hls;
pub mod legacy;
pub mod limiter;
pub mod loopback;
pub mod manager;
pub mod retry;
pub mod schedule;
pub mod settings;
pub mod update;
pub mod util;

pub use error::{Error, Result};

/// Application identity shared by the desktop/mobile shells.
pub mod meta {
    pub const APP_NAME: &str = "KRB DOWNLOADER";
    pub const VERSION: &str = env!("CARGO_PKG_VERSION");
    pub const AUTHOR: &str = "Khemraj Bhattarai";
    pub const BRAND: &str = "Khemraj Bhattarai · KRB — Developer • Builder • Innovator";
    pub const EMAIL: &str = "Khemraj73@gmail.com";
    pub const REPO: &str = "https://github.com/khemraj73-coder/KRB-DOWNLOADER";
    pub const USER_AGENT: &str = concat!("KRB-DOWNLOADER/", env!("CARGO_PKG_VERSION"));
}
