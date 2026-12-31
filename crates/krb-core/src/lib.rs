// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

//! Shared domain models, errors, configuration, security checks, speed metering,
//! and rate limiting for the KRB-DOWNLOADER cross-platform ecosystem.

pub mod bandwidth;
pub mod categories;
pub mod config;
pub mod error;
pub mod model;
pub mod security;
pub mod speed;

pub const APP_NAME: &str = "KRB DOWNLOADER";
pub const BRAND: &str = "Khemraj Bhattarai · KRB";
pub const AUTHOR: &str = "Khemraj Bhattarai";
pub const EMAIL: &str = "Khemraj73@gmail.com";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const USER_AGENT: &str = concat!("KRB-DOWNLOADER/", env!("CARGO_PKG_VERSION"));
