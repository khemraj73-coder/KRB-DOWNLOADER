// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

//! Network half of the update checker: one anonymous GET to the public
//! GitHub Releases API (Python `check_for_update` parity). Check-only —
//! never downloads or installs anything; unverified auto-install is refused
//! by design until releases are signed. Every failure returns `None` so
//! startup/UI never blocks on the network.

use krb_core::update::{current_platform, evaluate_release_json, UpdateInfo, LATEST_RELEASE_API};
use krb_core::APP_VERSION;
use std::time::Duration;

const MAX_RESPONSE_BYTES: usize = 512_000;
const TIMEOUT: Duration = Duration::from_secs(6);

/// Check GitHub for a newer stable release. `None` = up to date, offline,
/// rate-limited, or unparsable — callers treat all the same (stay silent).
pub async fn check_for_update(current: &str) -> Option<UpdateInfo> {
    let client = reqwest::Client::builder()
        .user_agent(format!("KRB-DOWNLOADER/{current}"))
        .timeout(TIMEOUT)
        .build()
        .ok()?;
    let resp = client
        .get(LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.len() > MAX_RESPONSE_BYTES {
        return None;
    }
    let json = String::from_utf8_lossy(&bytes);
    evaluate_release_json(&json, current, current_platform())
}

pub async fn check_for_update_current() -> Option<UpdateInfo> {
    check_for_update(APP_VERSION).await
}
