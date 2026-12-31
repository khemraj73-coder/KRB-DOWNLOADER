// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum KrbError {
    #[error("Invalid URL: {0}")]
    InvalidUrl(String),

    #[error("Security policy rejected request: {0}")]
    SecurityViolation(String),

    #[error("Unsupported protocol or feature: {0}")]
    Unsupported(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("HTTP status {status}: {message}")]
    HttpStatus { status: u16, message: String },

    #[error("Remote file changed during resume (validator mismatch): {0}")]
    ValidatorMismatch(String),

    #[error("Integrity verification failed: expected {expected}, got {actual}")]
    IntegrityMismatch { expected: String, actual: String },

    #[error("Insufficient disk space: required {required} bytes, available {available} bytes")]
    InsufficientDiskSpace { required: u64, available: u64 },

    #[error("Download cancelled")]
    Cancelled,

    #[error("Download paused")]
    Paused,

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Database error: {0}")]
    Database(String),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("FFmpeg error: {0}")]
    Media(String),

    #[error("Not found: {0}")]
    NotFound(String),
}

pub type KrbResult<T> = Result<T, KrbError>;
