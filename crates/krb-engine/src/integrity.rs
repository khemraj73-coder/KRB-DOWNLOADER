// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use krb_core::error::{KrbError, KrbResult};
use sha2::{Digest, Sha256};
use std::path::Path;
use tokio::io::AsyncReadExt;

/// Compute SHA-256 of a file using bounded streaming reads (never loads file into RAM).
pub async fn compute_sha256_streaming(path: impl AsRef<Path>) -> KrbResult<String> {
    let mut file = tokio::fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Verify a completed file matches the expected lowercase hex SHA-256 digest.
pub async fn verify_sha256(path: impl AsRef<Path>, expected_hex: &str) -> KrbResult<()> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(KrbError::InvalidUrl(
            "Expected SHA-256 must be a 64-character hex string".into(),
        ));
    }
    let actual = compute_sha256_streaming(path).await?;
    if actual != expected {
        return Err(KrbError::IntegrityMismatch { expected, actual });
    }
    Ok(())
}

/// Verify remote ETag/Last-Modified validators have not changed before resuming partial data.
pub fn validators_match(
    saved_etag: Option<&str>,
    saved_last_modified: Option<&str>,
    remote_etag: Option<&str>,
    remote_last_modified: Option<&str>,
) -> bool {
    if let (Some(se), Some(re)) = (saved_etag, remote_etag) {
        if !se.is_empty() && !re.is_empty() {
            return se == re;
        }
    }
    if let (Some(sm), Some(rm)) = (saved_last_modified, remote_last_modified) {
        if !sm.is_empty() && !rm.is_empty() {
            return sm == rm;
        }
    }
    true
}
