// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use krb_core::config::AppSettings;
use krb_core::error::KrbResult;
use std::io::Write;
use std::path::Path;

pub fn load_settings(path: impl AsRef<Path>) -> AppSettings {
    let target = path.as_ref();
    let Ok(raw) = std::fs::read_to_string(target) else {
        return AppSettings::default();
    };
    let mut settings: AppSettings = serde_json::from_str(&raw).unwrap_or_default();
    settings.clamp();
    settings
}

/// Atomic settings save (temp file + fsync + atomic rename).
pub fn save_settings(path: impl AsRef<Path>, settings: &AppSettings) -> KrbResult<()> {
    let target = path.as_ref();
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut clamped = settings.clone();
    clamped.clamp();
    let json = serde_json::to_string_pretty(&clamped)?;
    let tmp = target.with_extension("json.tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, target)?;
    Ok(())
}
