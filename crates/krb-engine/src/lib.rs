// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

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
pub mod update_check;

pub use queue::{infer_protocol, DownloadEngine, EnqueueOptions, ProgressEvent};
pub use recovery::RetryPolicy;
