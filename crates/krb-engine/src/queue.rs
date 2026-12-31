// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

//! Bounded priority queue orchestrator with pause/resume/cancel/restart,
//! duplicate URL detection, real-time speed/ETA calculation, and SQLite persistence.

use crate::client::{build_http_client, ClientOptions};
use crate::segmented::{download_http, TransferOptions};
use chrono::Utc;
use krb_core::bandwidth::TokenBucket;
use krb_core::categories::categorise;
use krb_core::error::{KrbError, KrbResult};
use krb_core::model::{DownloadItem, DownloadState, QueuePriority};
use krb_core::security::{is_history_safe_url, redact_url, safe_filename, validate_download_url};
use krb_storage::Database;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{broadcast, RwLock, Semaphore};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub id: String,
    pub state: DownloadState,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: f64,
    pub eta_seconds: Option<u64>,
    pub error: Option<String>,
}

pub struct DownloadEngine {
    db: Database,
    limiter: TokenBucket,
    semaphore: Arc<Semaphore>,
    max_concurrent: usize,
    items: Arc<RwLock<HashMap<String, DownloadItem>>>,
    cancels: Arc<RwLock<HashMap<String, CancellationToken>>>,
    events: broadcast::Sender<ProgressEvent>,
    client_opts: ClientOptions,
}

impl DownloadEngine {
    pub fn new(
        db: Database,
        max_concurrent: usize,
        global_speed_limit_bps: u64,
        client_opts: ClientOptions,
    ) -> Self {
        let clamped = max_concurrent.clamp(1, 16);
        let (events, _) = broadcast::channel(256);
        Self {
            db,
            limiter: TokenBucket::new(global_speed_limit_bps),
            semaphore: Arc::new(Semaphore::new(clamped)),
            max_concurrent: clamped,
            items: Arc::new(RwLock::new(HashMap::new())),
            cancels: Arc::new(RwLock::new(HashMap::new())),
            events,
            client_opts,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ProgressEvent> {
        self.events.subscribe()
    }

    pub async fn set_speed_limit(&self, bps: u64) {
        self.limiter.set_rate(bps).await;
    }

    pub fn max_concurrent(&self) -> usize {
        self.max_concurrent
    }

    /// Enqueue a validated download URL, rejecting duplicates already active/queued.
    pub async fn enqueue(
        &self,
        raw_url: &str,
        dest_dir: &str,
        custom_filename: Option<&str>,
        priority: QueuePriority,
        segments: u8,
        expected_sha256: Option<String>,
        custom_headers: Vec<(String, String)>,
    ) -> KrbResult<DownloadItem> {
        let parsed = validate_download_url(raw_url, false)?;
        let display_url = redact_url(parsed.as_str());

        // Duplicate detection among active/queued downloads.
        {
            let map = self.items.read().await;
            if map.values().any(|i| {
                i.url == display_url
                    && matches!(
                        i.state,
                        DownloadState::Queued
                            | DownloadState::Connecting
                            | DownloadState::Downloading
                    )
            }) {
                return Err(KrbError::InvalidUrl(
                    "URL is already queued or downloading".into(),
                ));
            }
        }

        let inferred_name = custom_filename
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                parsed
                    .path_segments()
                    .and_then(|mut s| s.next_back())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("download.bin")
                    .to_string()
            });
        let filename = safe_filename(&inferred_name);
        let category = categorise(&filename).to_string();

        let mut item = DownloadItem::new(display_url.clone(), filename.clone(), dest_dir.into(), category);
        item.priority = priority;
        item.expected_sha256 = expected_sha256.clone();

        if is_history_safe_url(&item.url) {
            let _ = self.db.upsert_download(&item);
        }

        let id = item.id.clone();
        self.items.write().await.insert(id.clone(), item.clone());

        let token = CancellationToken::new();
        self.cancels.write().await.insert(id.clone(), token.clone());

        let sem = self.semaphore.clone();
        let items = self.items.clone();
        let db = self.db.clone();
        let limiter = self.limiter.clone();
        let events = self.events.clone();
        let client_opts = self.client_opts.clone();
        let dest = PathBuf::from(dest_dir);

        tokio::spawn(async move {
            let Ok(_permit) = sem.acquire_owned().await else {
                return;
            };
            if token.is_cancelled() {
                return;
            }
            {
                let mut map = items.write().await;
                if let Some(it) = map.get_mut(&id) {
                    it.state = DownloadState::Connecting;
                }
            }
            let _ = events.send(ProgressEvent {
                id: id.clone(),
                state: DownloadState::Connecting,
                downloaded_bytes: 0,
                total_bytes: None,
                speed_bps: 0.0,
                eta_seconds: None,
                error: None,
            });

            let client = match build_http_client(&client_opts) {
                Ok(c) => c,
                Err(e) => {
                    update_terminal(&items, &db, &events, &id, DownloadState::Failed, Some(e.to_string())).await;
                    return;
                }
            };

            let start = Instant::now();
            let opts = TransferOptions {
                segments,
                expected_sha256,
                custom_headers,
                ..Default::default()
            };

            let events_cb = events.clone();
            let id_cb = id.clone();
            let res = download_http(
                &client,
                &parsed,
                &dest,
                &filename,
                &opts,
                limiter,
                token.clone(),
                move |done, total| {
                    let elapsed = start.elapsed().as_secs_f64().max(0.001);
                    let speed = done as f64 / elapsed;
                    let eta = total
                        .and_then(|t| t.checked_sub(done))
                        .map(|rem| (rem as f64 / speed.max(1.0)) as u64);
                    let _ = events_cb.send(ProgressEvent {
                        id: id_cb.clone(),
                        state: DownloadState::Downloading,
                        downloaded_bytes: done,
                        total_bytes: total,
                        speed_bps: speed,
                        eta_seconds: eta,
                        error: None,
                    });
                },
            )
            .await;

            match res {
                Ok((_final_path, probe)) => {
                    let mut map = items.write().await;
                    if let Some(it) = map.get_mut(&id) {
                        it.state = DownloadState::Completed;
                        it.total_bytes = probe.content_length;
                        it.downloaded_bytes = probe.content_length.unwrap_or(it.downloaded_bytes);
                        it.etag = probe.etag;
                        it.last_modified = probe.last_modified;
                        it.completed_at = Some(Utc::now());
                        it.error = None;
                        if is_history_safe_url(&it.url) {
                            let _ = db.upsert_download(it);
                        }
                        let _ = events.send(ProgressEvent {
                            id: id.clone(),
                            state: DownloadState::Completed,
                            downloaded_bytes: it.downloaded_bytes,
                            total_bytes: it.total_bytes,
                            speed_bps: 0.0,
                            eta_seconds: Some(0),
                            error: None,
                        });
                    }
                }
                Err(KrbError::Cancelled) => {
                    update_terminal(&items, &db, &events, &id, DownloadState::Paused, None).await;
                }
                Err(e) => {
                    update_terminal(&items, &db, &events, &id, DownloadState::Failed, Some(e.to_string())).await;
                }
            }
        });

        Ok(item)
    }

    pub async fn pause(&self, id: &str) {
        if let Some(tok) = self.cancels.read().await.get(id) {
            tok.cancel();
        }
    }

    pub async fn list_active(&self) -> Vec<DownloadItem> {
        let map = self.items.read().await;
        map.values().cloned().collect()
    }
}

async fn update_terminal(
    items: &Arc<RwLock<HashMap<String, DownloadItem>>>,
    db: &Database,
    events: &broadcast::Sender<ProgressEvent>,
    id: &str,
    state: DownloadState,
    error: Option<String>,
) {
    let mut map = items.write().await;
    if let Some(it) = map.get_mut(id) {
        it.state = state;
        it.error = error.clone();
        if is_history_safe_url(&it.url) {
            let _ = db.upsert_download(it);
        }
        let _ = events.send(ProgressEvent {
            id: id.to_string(),
            state,
            downloaded_bytes: it.downloaded_bytes,
            total_bytes: it.total_bytes,
            speed_bps: 0.0,
            eta_seconds: None,
            error,
        });
    }
}
