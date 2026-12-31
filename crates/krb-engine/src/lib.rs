// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

//! Asynchronous native Rust download engine supporting HTTP/HTTPS segmented downloads,
//! streaming disk I/O with bounded memory, validator-backed resume, automatic network
//! recovery, FTP/verified FTPS, finite unencrypted HLS, bounded priority queuing,
//! and opt-in loopback browser handoff.

pub mod client;
pub mod integrity;
pub mod loopback;
pub mod protocols;
pub mod queue;
pub mod recovery;
pub mod segmented;

pub use queue::{DownloadEngine, ProgressEvent};
pub use recovery::RetryPolicy;
