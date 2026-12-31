// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

//! Bounded priority queue orchestrator (Python `DownloadQueue` +
//! `DownloadManager` parity):
//! - priority-ordered dispatch (High > Normal > Low, FIFO within priority)
//! - scheduler window gate: queued jobs only dispatch inside the window
//! - pause/resume/cancel with state persisted to SQLite; on startup,
//!   `restore_persisted` requeues paused/downloading/queued jobs
//! - HTTP/HTTPS segmented, FTP/FTPS, and finite HLS routing in one queue
//! - media auto-add to the library on completion (opt-out via settings)
//! - shutdown-after-complete consumer behind an injectable hook
//!
//! Honest limits: only history-safe URLs (no credentials/query/fragment)
//! are persisted, so query-signed jobs cannot be restored after restart.
//! Pause is cooperative cancellation of the transfer; resume re-enters the
//! transfer with saved ETag/Last-Modified validators (`.krbpart` is kept).

use crate::client::{build_http_client, ClientOptions};
use crate::protocols::ftp::download_ftp_cancellable;
use crate::protocols::hls::download_hls_cancellable;
use crate::segmented::{download_http, TransferOptions};
use chrono::Utc;
use krb_core::bandwidth::TokenBucket;
use krb_core::categories::{categorise, is_media_file};
use krb_core::error::{KrbError, KrbResult};
use krb_core::model::{DownloadItem, DownloadState, MediaItem, ProtocolKind, QueuePriority};
use krb_core::scheduler::{ScheduleGate, ScheduleWindow};
use krb_core::security::{is_history_safe_url, redact_url, safe_filename, validate_download_url};
use krb_core::shutdown::{should_shutdown, shutdown_command, QueueCounts};
use krb_storage::Database;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering as AtomicOrdering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, Mutex, Notify, RwLock};
use tokio_util::sync::CancellationToken;
use url::Url;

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

#[derive(Debug, Clone)]
pub struct EnqueueOptions {
    pub priority: QueuePriority,
    pub segments: u8,
    pub expected_sha256: Option<String>,
    pub custom_headers: Vec<(String, String)>,
    /// Plain FTP is insecure; only route it when the user explicitly opted in.
    pub allow_plain_ftp: bool,
    pub protocol: ProtocolKind,
}

impl Default for EnqueueOptions {
    fn default() -> Self {
        Self {
            priority: QueuePriority::Normal,
            segments: 8,
            expected_sha256: None,
            custom_headers: Vec::new(),
            allow_plain_ftp: false,
            protocol: ProtocolKind::Auto,
        }
    }
}

/// Resolve the concrete protocol for a URL (desktop/CLI routing parity).
pub fn infer_protocol(url: &Url, requested: ProtocolKind) -> KrbResult<ProtocolKind> {
    let scheme = url.scheme().to_ascii_lowercase();
    let inferred = match scheme.as_str() {
        "ftp" => ProtocolKind::Ftp,
        "ftps" => ProtocolKind::Ftps,
        "http" | "https" if url.path().to_ascii_lowercase().ends_with(".m3u8") => ProtocolKind::Hls,
        "http" => ProtocolKind::Http,
        "https" => ProtocolKind::Https,
        other => {
            return Err(KrbError::Unsupported(format!(
                "Unsupported URL scheme: {other}"
            )))
        }
    };
    if requested == ProtocolKind::Auto {
        return Ok(inferred);
    }
    let compatible = match requested {
        ProtocolKind::Ftp => scheme == "ftp",
        ProtocolKind::Ftps => scheme == "ftps",
        ProtocolKind::Hls | ProtocolKind::Http | ProtocolKind::Https => {
            matches!(scheme.as_str(), "http" | "https")
        }
        ProtocolKind::Auto => true,
    };
    if !compatible {
        return Err(KrbError::InvalidUrl(format!(
            "Protocol {requested:?} does not match URL scheme {scheme}"
        )));
    }
    Ok(requested)
}

#[derive(Clone)]
struct JobSpec {
    url: Url,
    dest_dir: PathBuf,
    filename: String,
    segments: u8,
    expected_sha256: Option<String>,
    custom_headers: Vec<(String, String)>,
    allow_plain_ftp: bool,
    protocol: ProtocolKind,
    progress_bytes: Arc<AtomicU64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Intent {
    Pause,
    Cancel,
}

/// Heap entry: highest priority first, FIFO (lowest seq) within priority.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    priority: QueuePriority,
    seq: u64,
    id: String,
}

impl Ord for Pending {
    fn cmp(&self, other: &Self) -> Ordering {
        self.priority
            .cmp(&other.priority)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}
impl PartialOrd for Pending {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

type ShutdownHook = Arc<dyn Fn() + Send + Sync>;

struct Inner {
    db: Database,
    limiter: TokenBucket,
    max_concurrent: usize,
    items: RwLock<HashMap<String, DownloadItem>>,
    jobs: RwLock<HashMap<String, JobSpec>>,
    pending: Mutex<BinaryHeap<Pending>>,
    active: Mutex<HashSet<String>>,
    cancels: RwLock<HashMap<String, CancellationToken>>,
    intents: RwLock<HashMap<String, Intent>>,
    events: broadcast::Sender<ProgressEvent>,
    client_opts: ClientOptions,
    notify: Notify,
    dispatcher_started: AtomicBool,
    schedule: RwLock<ScheduleWindow>,
    auto_add_to_library: AtomicBool,
    shutdown_when_done: AtomicBool,
    shutdown_hook: RwLock<Option<ShutdownHook>>,
    shutdown_fired: AtomicBool,
    completed_this_session: AtomicUsize,
    seq: AtomicU64,
    default_segments: AtomicU8,
}

pub struct DownloadEngine {
    inner: Arc<Inner>,
}

impl DownloadEngine {
    pub fn new(
        db: Database,
        max_concurrent: usize,
        global_speed_limit_bps: u64,
        client_opts: ClientOptions,
    ) -> Self {
        let (events, _) = broadcast::channel(256);
        Self {
            inner: Arc::new(Inner {
                db,
                limiter: TokenBucket::new(global_speed_limit_bps),
                max_concurrent: max_concurrent.clamp(1, 16),
                items: RwLock::new(HashMap::new()),
                jobs: RwLock::new(HashMap::new()),
                pending: Mutex::new(BinaryHeap::new()),
                active: Mutex::new(HashSet::new()),
                cancels: RwLock::new(HashMap::new()),
                intents: RwLock::new(HashMap::new()),
                events,
                client_opts,
                notify: Notify::new(),
                dispatcher_started: AtomicBool::new(false),
                schedule: RwLock::new(ScheduleWindow::default()),
                auto_add_to_library: AtomicBool::new(true),
                shutdown_when_done: AtomicBool::new(false),
                shutdown_hook: RwLock::new(None),
                shutdown_fired: AtomicBool::new(false),
                completed_this_session: AtomicUsize::new(0),
                seq: AtomicU64::new(0),
                default_segments: AtomicU8::new(8),
            }),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ProgressEvent> {
        self.inner.events.subscribe()
    }

    pub async fn set_speed_limit(&self, bps: u64) {
        self.inner.limiter.set_rate(bps).await;
    }

    pub fn max_concurrent(&self) -> usize {
        self.inner.max_concurrent
    }

    /// Apply the scheduler window; wakes the dispatcher immediately.
    pub async fn set_schedule(&self, window: ScheduleWindow) {
        *self.inner.schedule.write().await = window;
        self.inner.notify.notify_waiters();
    }

    pub async fn set_schedule_from_settings(
        &self,
        start: Option<&str>,
        stop: Option<&str>,
    ) -> KrbResult<()> {
        let window = ScheduleWindow::from_settings(start, stop)?;
        self.set_schedule(window).await;
        Ok(())
    }

    pub async fn schedule(&self) -> ScheduleWindow {
        *self.inner.schedule.read().await
    }

    pub fn set_auto_add_to_library(&self, enabled: bool) {
        self.inner
            .auto_add_to_library
            .store(enabled, AtomicOrdering::Relaxed);
    }

    pub fn set_shutdown_when_done(&self, enabled: bool) {
        self.inner
            .shutdown_when_done
            .store(enabled, AtomicOrdering::Relaxed);
        if !enabled {
            self.inner
                .shutdown_fired
                .store(false, AtomicOrdering::Relaxed);
        }
    }

    /// Inject the shutdown action (desktop uses the OS command by default;
    /// tests inject a counter so nothing powers off).
    pub async fn set_shutdown_hook(&self, hook: Option<ShutdownHook>) {
        *self.inner.shutdown_hook.write().await = hook;
    }

    pub fn set_default_segments(&self, segments: u8) {
        self.inner
            .default_segments
            .store(segments.clamp(1, 32), AtomicOrdering::Relaxed);
    }

    fn ensure_dispatcher(&self) {
        if !self
            .inner
            .dispatcher_started
            .swap(true, AtomicOrdering::SeqCst)
        {
            let inner = self.inner.clone();
            tokio::spawn(async move { dispatcher_loop(inner).await });
        }
    }

    #[allow(clippy::too_many_arguments)]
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
        self.enqueue_with_options(
            raw_url,
            dest_dir,
            custom_filename,
            EnqueueOptions {
                priority,
                segments,
                expected_sha256,
                custom_headers,
                ..Default::default()
            },
        )
        .await
    }

    pub async fn enqueue_with_options(
        &self,
        raw_url: &str,
        dest_dir: &str,
        custom_filename: Option<&str>,
        opts: EnqueueOptions,
    ) -> KrbResult<DownloadItem> {
        let parsed = validate_download_url(raw_url, opts.allow_plain_ftp)?;
        let protocol = infer_protocol(&parsed, opts.protocol)?;
        let display_url = redact_url(parsed.as_str());
        {
            let map = self.inner.items.read().await;
            if map.values().any(|i| {
                i.url == display_url
                    && matches!(
                        i.state,
                        DownloadState::Queued
                            | DownloadState::Connecting
                            | DownloadState::Downloading
                            | DownloadState::Paused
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
                let last = parsed
                    .path_segments()
                    .and_then(|mut s| s.next_back())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("download.bin")
                    .to_string();
                if protocol == ProtocolKind::Hls {
                    let stem = last
                        .strip_suffix(".m3u8")
                        .or_else(|| last.strip_suffix(".M3U8"))
                        .unwrap_or(&last);
                    format!("{stem}.ts")
                } else {
                    last
                }
            });
        let filename = safe_filename(&inferred_name);
        let category = categorise(&filename).to_string();
        let mut item = DownloadItem::new(display_url, filename.clone(), dest_dir.into(), category);
        item.priority = opts.priority;
        item.protocol = protocol;
        item.expected_sha256 = opts.expected_sha256.clone();
        if is_history_safe_url(&item.url) {
            let _ = self.inner.db.upsert_download(&item);
        }
        let id = item.id.clone();
        self.inner.jobs.write().await.insert(
            id.clone(),
            JobSpec {
                url: parsed,
                dest_dir: PathBuf::from(dest_dir),
                filename,
                segments: opts.segments.clamp(1, 32),
                expected_sha256: opts.expected_sha256,
                custom_headers: opts.custom_headers,
                allow_plain_ftp: opts.allow_plain_ftp,
                protocol,
                progress_bytes: Arc::new(AtomicU64::new(0)),
            },
        );
        self.inner
            .items
            .write()
            .await
            .insert(id.clone(), item.clone());
        self.push_pending(&id, opts.priority).await;
        self.ensure_dispatcher();
        self.inner.notify.notify_waiters();
        Ok(item)
    }

    async fn push_pending(&self, id: &str, priority: QueuePriority) {
        let seq = self.inner.seq.fetch_add(1, AtomicOrdering::SeqCst) + 1;
        self.inner.pending.lock().await.push(Pending {
            priority,
            seq,
            id: id.to_string(),
        });
    }

    /// Pause a queued job immediately, or cooperatively cancel an active
    /// transfer into the persisted `Paused` state.
    pub async fn pause(&self, id: &str) -> bool {
        let state = self.inner.items.read().await.get(id).map(|i| i.state);
        match state {
            Some(DownloadState::Queued) => {
                transition(&self.inner, id, DownloadState::Paused, None).await;
                true
            }
            Some(DownloadState::Connecting | DownloadState::Downloading) => {
                self.inner
                    .intents
                    .write()
                    .await
                    .insert(id.to_string(), Intent::Pause);
                if let Some(tok) = self.inner.cancels.read().await.get(id) {
                    tok.cancel();
                }
                true
            }
            _ => false,
        }
    }

    pub async fn cancel(&self, id: &str) -> bool {
        let state = self.inner.items.read().await.get(id).map(|i| i.state);
        match state {
            Some(DownloadState::Queued | DownloadState::Paused | DownloadState::Failed) => {
                transition(&self.inner, id, DownloadState::Cancelled, None).await;
                true
            }
            Some(DownloadState::Connecting | DownloadState::Downloading) => {
                self.inner
                    .intents
                    .write()
                    .await
                    .insert(id.to_string(), Intent::Cancel);
                if let Some(tok) = self.inner.cancels.read().await.get(id) {
                    tok.cancel();
                }
                true
            }
            _ => false,
        }
    }

    /// Requeue a paused/failed job (priority retained, FIFO position renewed).
    pub async fn resume(&self, id: &str) -> KrbResult<bool> {
        let item = self.inner.items.read().await.get(id).cloned();
        let Some(item) = item else { return Ok(false) };
        if !matches!(
            item.state,
            DownloadState::Paused | DownloadState::Failed | DownloadState::WaitingRetry
        ) {
            return Ok(false);
        }
        if !self.inner.jobs.read().await.contains_key(id) {
            let job = job_from_item(
                &item,
                self.inner.default_segments.load(AtomicOrdering::Relaxed),
            )?;
            self.inner.jobs.write().await.insert(id.to_string(), job);
        }
        transition(&self.inner, id, DownloadState::Queued, None).await;
        self.push_pending(id, item.priority).await;
        self.ensure_dispatcher();
        self.inner.notify.notify_waiters();
        Ok(true)
    }

    /// Startup restore: requeue every persisted job that was queued,
    /// connecting, downloading, waiting, merging, verifying, or paused
    /// when the app last stopped. Completed/failed/cancelled stay history.
    /// Dispatch still respects priority order and the scheduler window.
    pub async fn restore_persisted(&self) -> KrbResult<usize> {
        let mut persisted = self.inner.db.list_downloads(10_000)?;
        persisted.sort_by_key(|i| i.created_at);
        let mut restored = 0usize;
        for mut item in persisted {
            if !matches!(
                item.state,
                DownloadState::Queued
                    | DownloadState::Connecting
                    | DownloadState::Downloading
                    | DownloadState::WaitingRetry
                    | DownloadState::Merging
                    | DownloadState::Verifying
                    | DownloadState::Paused
            ) {
                continue;
            }
            if self.inner.items.read().await.contains_key(&item.id) {
                continue;
            }
            let job = match job_from_item(
                &item,
                self.inner.default_segments.load(AtomicOrdering::Relaxed),
            ) {
                Ok(j) => j,
                Err(_) => continue,
            };
            item.state = DownloadState::Queued;
            item.error = None;
            item.speed_bps = 0.0;
            item.eta_seconds = None;
            if is_history_safe_url(&item.url) {
                let _ = self.inner.db.upsert_download(&item);
            }
            let (id, priority) = (item.id.clone(), item.priority);
            self.inner.jobs.write().await.insert(id.clone(), job);
            self.inner.items.write().await.insert(id.clone(), item);
            self.push_pending(&id, priority).await;
            restored += 1;
        }
        if restored > 0 {
            self.ensure_dispatcher();
            self.inner.notify.notify_waiters();
        }
        Ok(restored)
    }

    pub async fn queue_counts(&self) -> QueueCounts {
        counts(&self.inner).await
    }

    /// Known items, priority-ordered (High first, then oldest).
    pub async fn list_active(&self) -> Vec<DownloadItem> {
        let map = self.inner.items.read().await;
        let mut items: Vec<DownloadItem> = map.values().cloned().collect();
        items.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then(a.created_at.cmp(&b.created_at))
        });
        items
    }
}

fn job_from_item(item: &DownloadItem, segments: u8) -> KrbResult<JobSpec> {
    // A persisted plain-FTP job was explicitly opted in when enqueued.
    let allow_plain_ftp = item.url.to_ascii_lowercase().starts_with("ftp://");
    let url = validate_download_url(&item.url, allow_plain_ftp)?;
    let protocol = infer_protocol(&url, item.protocol)?;
    Ok(JobSpec {
        url,
        dest_dir: PathBuf::from(&item.destination_dir),
        filename: item.filename.clone(),
        segments: segments.clamp(1, 32),
        expected_sha256: item.expected_sha256.clone(),
        custom_headers: Vec::new(),
        allow_plain_ftp,
        protocol,
        progress_bytes: Arc::new(AtomicU64::new(item.downloaded_bytes)),
    })
}

async fn counts(inner: &Inner) -> QueueCounts {
    let map = inner.items.read().await;
    QueueCounts {
        queued: map
            .values()
            .filter(|i| i.state == DownloadState::Queued)
            .count(),
        active: inner.active.lock().await.len(),
        paused: map
            .values()
            .filter(|i| i.state == DownloadState::Paused)
            .count(),
        completed_this_session: inner.completed_this_session.load(AtomicOrdering::Relaxed),
    }
}

async fn transition(inner: &Inner, id: &str, state: DownloadState, error: Option<String>) {
    let mut map = inner.items.write().await;
    if let Some(it) = map.get_mut(id) {
        it.state = state;
        if error.is_some() || state == DownloadState::Queued {
            it.error = error.clone();
        }
        if is_history_safe_url(&it.url) {
            let _ = inner.db.upsert_download(it);
        }
        let _ = inner.events.send(ProgressEvent {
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

async fn dispatcher_loop(inner: Arc<Inner>) {
    loop {
        match claim_next(&inner).await {
            Some((item, job, token)) => {
                let inner2 = inner.clone();
                tokio::spawn(async move { run_job(inner2, item, job, token).await });
            }
            None => {
                let wait = {
                    let window = *inner.schedule.read().await;
                    let now = chrono::Local::now().naive_local();
                    match window.gate_at(now) {
                        ScheduleGate::BeforeStart => window
                            .seconds_until_open(now)
                            .map(|s| Duration::from_secs((s as u64).clamp(1, 30)))
                            .unwrap_or(Duration::from_secs(1)),
                        _ => Duration::from_secs(30),
                    }
                };
                let _ = tokio::time::timeout(wait, inner.notify.notified()).await;
            }
        }
    }
}

async fn claim_next(inner: &Inner) -> Option<(DownloadItem, JobSpec, CancellationToken)> {
    if !inner.schedule.read().await.may_start_now() {
        return None;
    }
    if inner.active.lock().await.len() >= inner.max_concurrent {
        return None;
    }
    loop {
        let pending = inner.pending.lock().await.pop()?;
        let item = inner.items.read().await.get(&pending.id).cloned();
        let Some(item) = item else { continue };
        if item.state != DownloadState::Queued {
            continue; // paused/cancelled while waiting: lazy removal
        }
        let job = inner.jobs.read().await.get(&pending.id).cloned();
        let Some(job) = job else { continue };
        inner.active.lock().await.insert(pending.id.clone());
        let token = CancellationToken::new();
        inner
            .cancels
            .write()
            .await
            .insert(pending.id.clone(), token.clone());
        transition(inner, &pending.id, DownloadState::Connecting, None).await;
        let mut claimed = item;
        claimed.state = DownloadState::Connecting;
        return Some((claimed, job, token));
    }
}

struct Completion {
    final_path: PathBuf,
    total_bytes: Option<u64>,
    etag: Option<String>,
    last_modified: Option<String>,
}

async fn run_job(inner: Arc<Inner>, item: DownloadItem, job: JobSpec, token: CancellationToken) {
    let id = item.id.clone();
    let start = Instant::now();
    let result: KrbResult<Completion> = async {
        match job.protocol {
            ProtocolKind::Ftp | ProtocolKind::Ftps => {
                transition(&inner, &id, DownloadState::Downloading, None).await;
                let path = download_ftp_cancellable(
                    job.url.as_str(),
                    &job.dest_dir,
                    &job.filename,
                    job.allow_plain_ftp,
                    token.clone(),
                )
                .await?;
                Ok(Completion {
                    final_path: path,
                    total_bytes: None,
                    etag: None,
                    last_modified: None,
                })
            }
            ProtocolKind::Hls => {
                let client = build_http_client(&inner.client_opts)?;
                transition(&inner, &id, DownloadState::Downloading, None).await;
                let events = inner.events.clone();
                let id_cb = id.clone();
                let progress = job.progress_bytes.clone();
                let path = download_hls_cancellable(
                    &client,
                    &job.url,
                    &job.dest_dir,
                    &job.filename,
                    token.clone(),
                    move |_done, _total, bytes| {
                        progress.store(bytes, AtomicOrdering::Relaxed);
                        let elapsed = start.elapsed().as_secs_f64().max(0.001);
                        let _ = events.send(ProgressEvent {
                            id: id_cb.clone(),
                            state: DownloadState::Downloading,
                            downloaded_bytes: bytes,
                            total_bytes: None,
                            speed_bps: bytes as f64 / elapsed,
                            eta_seconds: None,
                            error: None,
                        });
                    },
                )
                .await?;
                Ok(Completion {
                    final_path: path,
                    total_bytes: None,
                    etag: None,
                    last_modified: None,
                })
            }
            _ => {
                let client = build_http_client(&inner.client_opts)?;
                let opts = TransferOptions {
                    segments: job.segments,
                    expected_sha256: job.expected_sha256.clone(),
                    saved_etag: item.etag.clone(),
                    saved_last_modified: item.last_modified.clone(),
                    custom_headers: job.custom_headers.clone(),
                    ..Default::default()
                };
                let events = inner.events.clone();
                let id_cb = id.clone();
                let progress = job.progress_bytes.clone();
                let (path, probe) = download_http(
                    &client,
                    &job.url,
                    &job.dest_dir,
                    &job.filename,
                    &opts,
                    inner.limiter.clone(),
                    token.clone(),
                    move |done, total| {
                        progress.store(done, AtomicOrdering::Relaxed);
                        let elapsed = start.elapsed().as_secs_f64().max(0.001);
                        let speed = done as f64 / elapsed;
                        let eta = total
                            .and_then(|t| t.checked_sub(done))
                            .map(|rem| (rem as f64 / speed.max(1.0)) as u64);
                        let _ = events.send(ProgressEvent {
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
                .await?;
                Ok(Completion {
                    final_path: path,
                    total_bytes: probe.content_length,
                    etag: probe.etag,
                    last_modified: probe.last_modified,
                })
            }
        }
    }
    .await;

    match result {
        Ok(done) => {
            let size = std::fs::metadata(&done.final_path).map(|m| m.len()).ok();
            {
                let mut map = inner.items.write().await;
                if let Some(it) = map.get_mut(&id) {
                    it.state = DownloadState::Completed;
                    it.total_bytes = done.total_bytes.or(size);
                    it.downloaded_bytes = size.or(done.total_bytes).unwrap_or(it.downloaded_bytes);
                    if done.etag.is_some() {
                        it.etag = done.etag;
                    }
                    if done.last_modified.is_some() {
                        it.last_modified = done.last_modified;
                    }
                    it.completed_at = Some(Utc::now());
                    it.error = None;
                    if is_history_safe_url(&it.url) {
                        let _ = inner.db.upsert_download(it);
                    }
                    let _ = inner.events.send(ProgressEvent {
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
            inner
                .completed_this_session
                .fetch_add(1, AtomicOrdering::Relaxed);
            if inner.auto_add_to_library.load(AtomicOrdering::Relaxed) {
                auto_add_media(&inner, &item.filename, &done.final_path, size.unwrap_or(0));
            }
        }
        Err(KrbError::Cancelled) => {
            let intent = inner.intents.read().await.get(&id).copied();
            let state = if intent == Some(Intent::Cancel) {
                DownloadState::Cancelled
            } else {
                DownloadState::Paused
            };
            {
                let mut map = inner.items.write().await;
                if let Some(it) = map.get_mut(&id) {
                    it.downloaded_bytes = it
                        .downloaded_bytes
                        .max(job.progress_bytes.load(AtomicOrdering::Relaxed));
                }
            }
            transition(&inner, &id, state, None).await;
        }
        Err(e) => {
            transition(&inner, &id, DownloadState::Failed, Some(e.to_string())).await;
        }
    }

    inner.active.lock().await.remove(&id);
    inner.cancels.write().await.remove(&id);
    inner.intents.write().await.remove(&id);
    inner.notify.notify_waiters();
    maybe_shutdown(&inner).await;
}

fn auto_add_media(inner: &Inner, filename: &str, final_path: &std::path::Path, size_bytes: u64) {
    if !is_media_file(filename) {
        return;
    }
    let title = std::path::Path::new(filename)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| filename.to_string());
    let media = MediaItem {
        id: uuid::Uuid::new_v4().to_string(),
        path: final_path.to_string_lossy().to_string(),
        title,
        media_type: categorise(filename).to_string(),
        duration_seconds: None,
        width: None,
        height: None,
        video_codec: None,
        audio_codec: None,
        size_bytes,
        thumbnail_path: None,
        last_position_seconds: 0.0,
        favorite: false,
        added_at: Utc::now(),
        last_played_at: None,
    };
    let _ = inner.db.upsert_media(&media);
}

async fn maybe_shutdown(inner: &Inner) {
    let enabled = inner.shutdown_when_done.load(AtomicOrdering::Relaxed);
    if !enabled || inner.shutdown_fired.load(AtomicOrdering::Relaxed) {
        return;
    }
    if !should_shutdown(enabled, counts(inner).await) {
        return;
    }
    if inner.shutdown_fired.swap(true, AtomicOrdering::SeqCst) {
        return;
    }
    if let Some(hook) = inner.shutdown_hook.read().await.clone() {
        hook();
        return;
    }
    // Default consumer: the OS shutdown command. Only reachable when the
    // user explicitly enabled shutdown_when_done in settings.
    if let Some((program, args)) = shutdown_command(std::env::consts::OS) {
        tracing::warn!("KRB DOWNLOADER: queue drained, shutting down via {program}");
        let _ = std::process::Command::new(program).args(args).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn temp_engine(name: &str, max_concurrent: usize) -> (DownloadEngine, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("krb-engine-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::open(dir.join("history.db")).unwrap();
        (
            DownloadEngine::new(db, max_concurrent, 0, ClientOptions::default()),
            dir,
        )
    }

    /// Minimal HTTP server: records GET paths in order, serves a small body.
    async fn spawn_server() -> (u16, Arc<StdMutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let order = Arc::new(StdMutex::new(Vec::new()));
        let order2 = order.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let order = order2.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let mut parts = req.split_whitespace();
                    let method = parts.next().unwrap_or("").to_string();
                    let path = parts.next().unwrap_or("/").to_string();
                    let body = b"hello-krb";
                    if method == "GET" {
                        order.lock().unwrap().push(path);
                    }
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(head.as_bytes()).await;
                    if method != "HEAD" {
                        let _ = sock.write_all(body).await;
                    }
                });
            }
        });
        (port, order)
    }

    async fn wait_state(engine: &DownloadEngine, id: &str, want: DownloadState) {
        for _ in 0..200 {
            if engine
                .list_active()
                .await
                .iter()
                .any(|i| i.id == id && i.state == want)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!(
            "item {id} never reached {want:?}: {:?}",
            engine.list_active().await
        );
    }

    #[test]
    fn pending_heap_orders_priority_then_fifo() {
        let mut heap = BinaryHeap::new();
        heap.push(Pending {
            priority: QueuePriority::Low,
            seq: 1,
            id: "low".into(),
        });
        heap.push(Pending {
            priority: QueuePriority::High,
            seq: 3,
            id: "high2".into(),
        });
        heap.push(Pending {
            priority: QueuePriority::Normal,
            seq: 2,
            id: "normal".into(),
        });
        heap.push(Pending {
            priority: QueuePriority::High,
            seq: 4,
            id: "high1".into(),
        });
        let order: Vec<String> = std::iter::from_fn(|| heap.pop()).map(|p| p.id).collect();
        assert_eq!(order, vec!["high2", "high1", "normal", "low"]);
    }

    #[test]
    fn protocol_routing_inference() {
        let u = |s: &str| Url::parse(s).unwrap();
        assert_eq!(
            infer_protocol(&u("https://e.org/a.zip"), ProtocolKind::Auto).unwrap(),
            ProtocolKind::Https
        );
        assert_eq!(
            infer_protocol(&u("https://e.org/v.m3u8"), ProtocolKind::Auto).unwrap(),
            ProtocolKind::Hls
        );
        assert_eq!(
            infer_protocol(&u("ftps://e.org/a.zip"), ProtocolKind::Auto).unwrap(),
            ProtocolKind::Ftps
        );
        assert_eq!(
            infer_protocol(&u("ftp://e.org/a.zip"), ProtocolKind::Auto).unwrap(),
            ProtocolKind::Ftp
        );
        assert!(infer_protocol(&u("ftp://e.org/a.zip"), ProtocolKind::Hls).is_err());
    }

    #[tokio::test]
    async fn scheduler_gates_then_priority_orders_dispatch_and_media_auto_adds() {
        let (port, order) = spawn_server().await;
        let (engine, dir) = temp_engine("priority", 1);
        engine
            .set_schedule_from_settings(Some("2999-01-01 00:00"), None)
            .await
            .unwrap();
        let dest = dir.to_string_lossy().to_string();
        let low = engine
            .enqueue(
                &format!("http://127.0.0.1:{port}/low.bin"),
                &dest,
                None,
                QueuePriority::Low,
                1,
                None,
                vec![],
            )
            .await
            .unwrap();
        let high = engine
            .enqueue(
                &format!("http://127.0.0.1:{port}/movie.mp4"),
                &dest,
                None,
                QueuePriority::High,
                1,
                None,
                vec![],
            )
            .await
            .unwrap();
        let normal = engine
            .enqueue(
                &format!("http://127.0.0.1:{port}/normal.bin"),
                &dest,
                None,
                QueuePriority::Normal,
                1,
                None,
                vec![],
            )
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(engine
            .list_active()
            .await
            .iter()
            .all(|i| i.state == DownloadState::Queued));
        assert!(order.lock().unwrap().is_empty());

        engine.set_schedule(ScheduleWindow::default()).await;
        for item in [&low, &high, &normal] {
            wait_state(&engine, &item.id, DownloadState::Completed).await;
        }
        assert_eq!(
            order.lock().unwrap().clone(),
            vec![
                "/movie.mp4".to_string(),
                "/normal.bin".to_string(),
                "/low.bin".to_string()
            ]
        );
        let media = engine.inner.db.list_media().unwrap();
        assert_eq!(media.len(), 1);
        assert_eq!(media[0].media_type, "Video");
        assert!(media[0].path.ends_with("movie.mp4"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn pause_resume_queued_and_restore_after_restart() {
        let (engine, dir) = temp_engine("restore", 1);
        engine
            .set_schedule_from_settings(Some("2999-01-01 00:00"), None)
            .await
            .unwrap();
        let dest = dir.to_string_lossy().to_string();
        let item = engine
            .enqueue(
                "https://example.org/a.bin",
                &dest,
                None,
                QueuePriority::Normal,
                1,
                None,
                vec![],
            )
            .await
            .unwrap();
        assert!(engine.pause(&item.id).await);
        wait_state(&engine, &item.id, DownloadState::Paused).await;
        let persisted = engine.inner.db.list_downloads(10).unwrap();
        assert_eq!(persisted[0].state, DownloadState::Paused);
        assert!(engine.resume(&item.id).await.unwrap());
        wait_state(&engine, &item.id, DownloadState::Queued).await;

        // Simulate restart: queued + downloading rows requeue; completed stays.
        let mut downloading = DownloadItem::new(
            "https://example.org/b.bin".into(),
            "b.bin".into(),
            dest.clone(),
            "Other".into(),
        );
        downloading.state = DownloadState::Downloading;
        engine.inner.db.upsert_download(&downloading).unwrap();
        let mut paused = DownloadItem::new(
            "https://example.org/p.bin".into(),
            "p.bin".into(),
            dest.clone(),
            "Other".into(),
        );
        paused.state = DownloadState::Paused;
        engine.inner.db.upsert_download(&paused).unwrap();
        let mut done = DownloadItem::new(
            "https://example.org/c.bin".into(),
            "c.bin".into(),
            dest.clone(),
            "Other".into(),
        );
        done.state = DownloadState::Completed;
        engine.inner.db.upsert_download(&done).unwrap();

        let db2 = Database::open(dir.join("history.db")).unwrap();
        let engine2 = DownloadEngine::new(db2, 1, 0, ClientOptions::default());
        engine2
            .set_schedule_from_settings(Some("2999-01-01 00:00"), None)
            .await
            .unwrap();
        assert_eq!(engine2.restore_persisted().await.unwrap(), 3);
        let items = engine2.list_active().await;
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|i| i.state == DownloadState::Queued));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ftp_ftps_hls_enqueue_routing() {
        let (engine, dir) = temp_engine("routing", 1);
        engine
            .set_schedule_from_settings(Some("2999-01-01 00:00"), None)
            .await
            .unwrap();
        let dest = dir.to_string_lossy().to_string();
        assert!(engine
            .enqueue(
                "ftp://files.example.org/a.zip",
                &dest,
                None,
                QueuePriority::Normal,
                1,
                None,
                vec![]
            )
            .await
            .is_err());
        let ftp = engine
            .enqueue_with_options(
                "ftp://files.example.org/a.zip",
                &dest,
                None,
                EnqueueOptions {
                    allow_plain_ftp: true,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(ftp.protocol, ProtocolKind::Ftp);
        let ftps = engine
            .enqueue(
                "ftps://files.example.org/b.zip",
                &dest,
                None,
                QueuePriority::Normal,
                1,
                None,
                vec![],
            )
            .await
            .unwrap();
        assert_eq!(ftps.protocol, ProtocolKind::Ftps);
        let hls = engine
            .enqueue(
                "https://example.org/live/list.m3u8",
                &dest,
                None,
                QueuePriority::Normal,
                1,
                None,
                vec![],
            )
            .await
            .unwrap();
        assert_eq!(hls.protocol, ProtocolKind::Hls);
        assert_eq!(hls.filename, "list.ts");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn shutdown_hook_fires_once_after_queue_drains() {
        let (port, _order) = spawn_server().await;
        let (engine, dir) = temp_engine("shutdown", 1);
        let fired = Arc::new(AtomicUsize::new(0));
        let fired2 = fired.clone();
        engine
            .set_shutdown_hook(Some(Arc::new(move || {
                fired2.fetch_add(1, AtomicOrdering::SeqCst);
            })))
            .await;
        engine.set_shutdown_when_done(true);
        let dest = dir.to_string_lossy().to_string();
        let item = engine
            .enqueue(
                &format!("http://127.0.0.1:{port}/a.bin"),
                &dest,
                None,
                QueuePriority::Normal,
                1,
                None,
                vec![],
            )
            .await
            .unwrap();
        wait_state(&engine, &item.id, DownloadState::Completed).await;
        for _ in 0..40 {
            if fired.load(AtomicOrdering::SeqCst) == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(fired.load(AtomicOrdering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
