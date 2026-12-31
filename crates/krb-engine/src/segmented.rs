// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

//! Segmented HTTP/HTTPS download engine with:
//! - Automatic Range capability probing & fallback to single-stream
//! - Bounded-memory streaming disk writes (never buffers full file in RAM)
//! - Safe atomic finalization (temp `.krbpart` -> fsync -> atomic rename)
//! - Validator-backed resume (`ETag` / `Last-Modified` / `If-Range`)
//! - Global token-bucket bandwidth throttling & cooperative cancellation

use crate::client::build_headers;
use crate::integrity::{validators_match, verify_sha256};
use crate::recovery::{parse_retry_after, RetryPolicy};
use futures_util::StreamExt;
use krb_core::bandwidth::TokenBucket;
use krb_core::error::{KrbError, KrbResult};
use krb_core::model::SegmentProgress;
use krb_core::security::{refuse_symlink, safe_join};
use reqwest::header::{ACCEPT_RANGES, CONTENT_LENGTH, ETAG, IF_RANGE, LAST_MODIFIED, RANGE};
use reqwest::Client;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use url::Url;

/// Minimum file size (2 MiB) before splitting across parallel connections.
const MIN_SEGMENTED_SIZE: u64 = 2 * 1024 * 1024;
/// Default streaming write buffer (64 KiB) to bound RAM usage.
pub const DEFAULT_CHUNK_BUFFER: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct RemoteProbe {
    pub content_length: Option<u64>,
    pub supports_range: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub final_url: Url,
}

#[derive(Debug, Clone)]
pub struct TransferOptions {
    pub segments: u8,
    pub buffer_size: usize,
    pub expected_sha256: Option<String>,
    pub saved_etag: Option<String>,
    pub saved_last_modified: Option<String>,
    pub custom_headers: Vec<(String, String)>,
    pub retry_policy: RetryPolicy,
}

impl Default for TransferOptions {
    fn default() -> Self {
        Self {
            segments: 8,
            buffer_size: DEFAULT_CHUNK_BUFFER,
            expected_sha256: None,
            saved_etag: None,
            saved_last_modified: None,
            custom_headers: Vec::new(),
            retry_policy: RetryPolicy::default(),
        }
    }
}

/// Probe remote server capabilities via HEAD (falling back to 0-0 GET Range probe).
pub async fn probe_remote(
    client: &Client,
    url: &Url,
    custom_headers: &[(String, String)],
) -> KrbResult<RemoteProbe> {
    let headers = build_headers(url, url, custom_headers)?;
    let resp = client
        .head(url.clone())
        .headers(headers.clone())
        .send()
        .await;

    if let Ok(r) = resp {
        if r.status().is_success() {
            let final_url = r.url().clone();
            let content_length = r
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok());
            let supports_range = r
                .headers()
                .get(ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.eq_ignore_ascii_case("bytes"))
                .unwrap_or(false);
            let etag = r
                .headers()
                .get(ETAG)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            let last_modified = r
                .headers()
                .get(LAST_MODIFIED)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            return Ok(RemoteProbe {
                content_length,
                supports_range,
                etag,
                last_modified,
                final_url,
            });
        }
    }

    // Fallback: GET with `Range: bytes=0-0` for servers blocking HEAD.
    let mut range_headers = headers;
    range_headers.insert(RANGE, "bytes=0-0".parse().unwrap());
    let r = client
        .get(url.clone())
        .headers(range_headers)
        .send()
        .await
        .map_err(|e| KrbError::Network(e.to_string()))?;

    let status = r.status();
    if !status.is_success() {
        return Err(KrbError::HttpStatus {
            status: status.as_u16(),
            message: status.canonical_reason().unwrap_or("Error").into(),
        });
    }
    let final_url = r.url().clone();
    let supports_range = status.as_u16() == 206;
    let content_length = if supports_range {
        r.headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse::<u64>().ok())
    } else {
        r.headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
    };
    let etag = r
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let last_modified = r
        .headers()
        .get(LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    Ok(RemoteProbe {
        content_length,
        supports_range,
        etag,
        last_modified,
        final_url,
    })
}

/// Split total length into balanced, contiguous byte ranges.
pub fn plan_segments(total_bytes: u64, requested_segments: u8) -> Vec<SegmentProgress> {
    let count = (requested_segments.clamp(1, 32) as u64).min((total_bytes / 262_144).max(1));
    let chunk = total_bytes / count;
    let mut segments = Vec::with_capacity(count as usize);
    let mut start = 0u64;
    for i in 0..count {
        let end = if i + 1 == count {
            total_bytes - 1
        } else {
            start + chunk - 1
        };
        segments.push(SegmentProgress {
            index: i as usize,
            start_byte: start,
            end_byte: end,
            downloaded_bytes: 0,
            completed: false,
        });
        start = end + 1;
    }
    segments
}

/// Execute a download with automatic parallel segmentation, fallback, resume, and SHA-256 check.
pub async fn download_http<F>(
    client: &Client,
    url: &Url,
    dest_dir: &Path,
    filename: &str,
    opts: &TransferOptions,
    limiter: TokenBucket,
    cancel: CancellationToken,
    on_progress: F,
) -> KrbResult<(PathBuf, RemoteProbe)>
where
    F: Fn(u64, Option<u64>) + Send + Sync + 'static,
{
    tokio::fs::create_dir_all(dest_dir).await?;
    let final_path = safe_join(dest_dir, filename)?;
    let part_path = final_path.with_extension(format!(
        "{}krbpart",
        final_path
            .extension()
            .map(|e| format!("{}.", e.to_string_lossy()))
            .unwrap_or_default()
    ));
    refuse_symlink(&final_path)?;
    refuse_symlink(&part_path)?;

    let probe = probe_remote(client, url, &opts.custom_headers).await?;

    // Guard against resuming a file that changed on the server.
    if part_path.exists()
        && !validators_match(
            opts.saved_etag.as_deref(),
            opts.saved_last_modified.as_deref(),
            probe.etag.as_deref(),
            probe.last_modified.as_deref(),
        )
    {
        return Err(KrbError::ValidatorMismatch(
            "ETag or Last-Modified changed; restart required to prevent corruption".into(),
        ));
    }

    let progress_cb = Arc::new(on_progress);
    let total_downloaded = Arc::new(AtomicU64::new(0));

    let use_segmented = probe.supports_range
        && opts.segments > 1
        && probe
            .content_length
            .map(|n| n >= MIN_SEGMENTED_SIZE)
            .unwrap_or(false);

    if use_segmented {
        let total = probe.content_length.unwrap();
        // Pre-allocate partial file to target size for positioned writes.
        let file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&part_path)
            .await?;
        file.set_len(total).await?;
        drop(file);

        let segments = plan_segments(total, opts.segments);
        let mut join_set: JoinSet<KrbResult<()>> = JoinSet::new();
        let validator = probe.etag.clone().or_else(|| probe.last_modified.clone());

        for seg in segments {
            let client = client.clone();
            let initial_url = url.clone();
            let target_url = probe.final_url.clone();
            let part_path = part_path.clone();
            let limiter = limiter.clone();
            let cancel = cancel.clone();
            let custom_headers = opts.custom_headers.clone();
            let validator = validator.clone();
            let retry_policy = opts.retry_policy.clone();
            let total_downloaded = total_downloaded.clone();
            let cb = progress_cb.clone();

            join_set.spawn(async move {
                download_range_segment(
                    &client,
                    &initial_url,
                    &target_url,
                    &part_path,
                    seg.start_byte,
                    seg.end_byte,
                    validator.as_deref(),
                    &custom_headers,
                    &retry_policy,
                    &limiter,
                    &cancel,
                    move |delta| {
                        let now = total_downloaded.fetch_add(delta, Ordering::Relaxed) + delta;
                        cb(now, Some(total));
                    },
                )
                .await
            });
        }

        while let Some(res) = join_set.join_next().await {
            match res {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    cancel.cancel();
                    return Err(e);
                }
                Err(join_err) => {
                    cancel.cancel();
                    return Err(KrbError::Network(format!("Worker panicked: {join_err}")));
                }
            }
        }
    } else {
        download_single_stream(
            client,
            url,
            &probe.final_url,
            &part_path,
            probe.supports_range,
            probe.content_length,
            &opts.custom_headers,
            &opts.retry_policy,
            &limiter,
            &cancel,
            progress_cb.clone(),
        )
        .await?;
    }

    if let Some(expected) = opts.expected_sha256.as_deref().filter(|s| !s.is_empty()) {
        verify_sha256(&part_path, expected).await?;
    }

    // Atomic finalize (temp part -> final destination).
    tokio::fs::rename(&part_path, &final_path).await?;
    Ok((final_path, probe))
}

#[allow(clippy::too_many_arguments)]
async fn download_range_segment<F>(
    client: &Client,
    initial_url: &Url,
    target_url: &Url,
    part_path: &Path,
    start: u64,
    end: u64,
    if_range: Option<&str>,
    custom_headers: &[(String, String)],
    retry_policy: &RetryPolicy,
    limiter: &TokenBucket,
    cancel: &CancellationToken,
    on_bytes: F,
) -> KrbResult<()>
where
    F: Fn(u64) + Send + Sync,
{
    let mut current = start;
    let mut attempt = 0u32;

    loop {
        if cancel.is_cancelled() {
            return Err(KrbError::Cancelled);
        }
        let mut headers = build_headers(initial_url, target_url, custom_headers)?;
        headers.insert(RANGE, format!("bytes={current}-{end}").parse().unwrap());
        if let Some(v) = if_range {
            if let Ok(hv) = v.parse() {
                headers.insert(IF_RANGE, hv);
            }
        }

        let resp = match client.get(target_url.clone()).headers(headers).send().await {
            Ok(r) => r,
            Err(e) => {
                if attempt >= retry_policy.max_retries {
                    return Err(KrbError::Network(e.to_string()));
                }
                let delay = retry_policy.backoff_delay(attempt, None);
                attempt += 1;
                tokio::select! {
                    _ = cancel.cancelled() => return Err(KrbError::Cancelled),
                    _ = tokio::time::sleep(delay) => continue,
                }
            }
        };

        let status = resp.status().as_u16();
        if status != 206 {
            if RetryPolicy::is_retryable_status(status) && attempt < retry_policy.max_retries {
                let ra = parse_retry_after(
                    resp.headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok()),
                );
                let delay = retry_policy.backoff_delay(attempt, ra);
                attempt += 1;
                tokio::select! {
                    _ = cancel.cancelled() => return Err(KrbError::Cancelled),
                    _ = tokio::time::sleep(delay) => continue,
                }
            }
            return Err(KrbError::HttpStatus {
                status,
                message: format!("Expected HTTP 206 for range {current}-{end}"),
            });
        }

        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .open(part_path)
            .await?;
        file.seek(std::io::SeekFrom::Start(current)).await?;

        let mut stream = resp.bytes_stream();
        while let Some(chunk_res) = tokio::select! {
            _ = cancel.cancelled() => {
                file.flush().await?;
                return Err(KrbError::Cancelled);
            }
            next = stream.next() => next,
        } {
            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    file.flush().await?;
                    if attempt >= retry_policy.max_retries {
                        return Err(KrbError::Network(e.to_string()));
                    }
                    let delay = retry_policy.backoff_delay(attempt, None);
                    attempt += 1;
                    tokio::time::sleep(delay).await;
                    break;
                }
            };
            limiter.consume(chunk.len() as u64).await;
            file.write_all(&chunk).await?;
            current += chunk.len() as u64;
            on_bytes(chunk.len() as u64);
            if current > end {
                file.flush().await?;
                return Ok(());
            }
        }

        file.flush().await?;
        if current > end {
            return Ok(());
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn download_single_stream(
    client: &Client,
    initial_url: &Url,
    target_url: &Url,
    part_path: &Path,
    supports_range: bool,
    total_bytes: Option<u64>,
    custom_headers: &[(String, String)],
    retry_policy: &RetryPolicy,
    limiter: &TokenBucket,
    cancel: &CancellationToken,
    on_progress: Arc<dyn Fn(u64, Option<u64>) + Send + Sync>,
) -> KrbResult<()> {
    let mut existing = if supports_range {
        tokio::fs::metadata(part_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0)
    } else {
        0
    };
    let mut attempt = 0u32;

    loop {
        if cancel.is_cancelled() {
            return Err(KrbError::Cancelled);
        }
        let mut headers = build_headers(initial_url, target_url, custom_headers)?;
        if existing > 0 && supports_range {
            headers.insert(RANGE, format!("bytes={existing}-").parse().unwrap());
        }
        let resp = match client.get(target_url.clone()).headers(headers).send().await {
            Ok(r) => r,
            Err(e) => {
                if attempt >= retry_policy.max_retries {
                    return Err(KrbError::Network(e.to_string()));
                }
                let delay = retry_policy.backoff_delay(attempt, None);
                attempt += 1;
                tokio::select! {
                    _ = cancel.cancelled() => return Err(KrbError::Cancelled),
                    _ = tokio::time::sleep(delay) => continue,
                }
            }
        };

        let status = resp.status();
        if !status.is_success() {
            if RetryPolicy::is_retryable_status(status.as_u16())
                && attempt < retry_policy.max_retries
            {
                let ra = parse_retry_after(
                    resp.headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok()),
                );
                let delay = retry_policy.backoff_delay(attempt, ra);
                attempt += 1;
                tokio::select! {
                    _ = cancel.cancelled() => return Err(KrbError::Cancelled),
                    _ = tokio::time::sleep(delay) => continue,
                }
            }
            return Err(KrbError::HttpStatus {
                status: status.as_u16(),
                message: status.canonical_reason().unwrap_or("Error").into(),
            });
        }

        let append = existing > 0 && status.as_u16() == 206;
        if !append {
            existing = 0;
        }

        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(part_path)
            .await?;

        let mut stream = resp.bytes_stream();
        let mut completed = true;
        while let Some(chunk_res) = tokio::select! {
            _ = cancel.cancelled() => {
                file.flush().await?;
                file.sync_all().await?;
                return Err(KrbError::Cancelled);
            }
            next = stream.next() => next,
        } {
            match chunk_res {
                Ok(chunk) => {
                    limiter.consume(chunk.len() as u64).await;
                    file.write_all(&chunk).await?;
                    existing += chunk.len() as u64;
                    on_progress(existing, total_bytes);
                }
                Err(e) => {
                    file.flush().await?;
                    if attempt >= retry_policy.max_retries {
                        return Err(KrbError::Network(e.to_string()));
                    }
                    completed = false;
                    let delay = retry_policy.backoff_delay(attempt, None);
                    attempt += 1;
                    tokio::time::sleep(delay).await;
                    break;
                }
            }
        }
        file.flush().await?;
        file.sync_all().await?;
        if completed {
            return Ok(());
        }
    }
}
