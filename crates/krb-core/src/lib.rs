// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

//! Shared domain models, errors, configuration, security checks, speed metering,
//! and rate limiting for the KRB-DOWNLOADER cross-platform ecosystem.

pub mod bandwidth;
pub mod categories;
pub mod clipboard;
pub mod config;
pub mod error;
pub mod model;
pub mod scheduler;
pub mod security;
pub mod shutdown;
pub mod speed;
pub mod update;

pub const APP_NAME: &str = "KRB DOWNLOADER";
pub const BRAND: &str = "KRB";
pub const BRAND_TAGLINE: &str = "Developer \u{2022} Builder \u{2022} Innovator";
pub const FOUNDER_TITLE: &str = "Founder & Independent Software Developer";
pub const BRAND_MISSION: &str = "Building Innovative Digital Experiences";
pub const AUTHOR: &str = "Khemraj Bhattarai";
pub const EMAIL: &str = "Khemraj73@gmail.com";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const USER_AGENT: &str = concat!("KRB-DOWNLOADER/", env!("CARGO_PKG_VERSION"));
