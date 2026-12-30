// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Segmented, resumable HTTP(S) download engine.
//!
//! * Probes with `Range: bytes=0-0` to learn the size and range support.
//! * Splits the file into N segments fetched in parallel, each with retry + backoff.
//! * Persists per-segment progress to `<file>.krbstate.json` (only a hash of the
//!   URL is written, never the URL itself) so pause/resume survives restarts.
//! * Writes into `<file>.krbpart` and renames atomically when complete.
//! * Computes SHA-256 and verifies it against an expected value when given.
use crate::checksum::{hex, normalise_sha256, sha256_file};
use crate::limiter::SpeedLimiter;
use crate::retry::Backoff;
use crate::util::{
    atomic_write, filename_from_disposition, filename_from_url, part_path, resolve_conflict,
    safe_filename, state_path, validate_header,
};
use crate::{Error, Result};
use futures_util::StreamExt;
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, CONTENT_DISPOSITION, CONTENT_RANGE, ETAG, LAST_MODIFIED,
};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::sync::watch;
use url::Url;

/// Smallest segment worth its own connection.
pub const MIN_SEGMENT: u64 = 512 * 1024;
const WRITE_BUFFER: usize = 256 * 1024;

#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub proxy: String,
    pub user_agent: String,
    pub timeout: Duration,
    pub connect_timeout: Duration,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            proxy: String::new(),
            user_agent: String::new(),
            timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(15),
        }
    }
}

/// HTTP client: rustls, <=10 redirects, read timeout per chunk, optional proxy.
/// reqwest strips Authorization/Cookie headers when a redirect changes host.
pub fn build_client(cfg: &ClientConfig) -> Result<reqwest::Client> {
    let ua = if cfg.user_agent.trim().is_empty() {
        crate::meta::USER_AGENT.to_string()
    } else {
        cfg.user_agent.clone()
    };
    let mut b = reqwest::Client::builder()
        .user_agent(ua)
        .redirect(reqwest::redirect::Policy::limited(10))
        .connect_timeout(cfg.connect_timeout)
        .read_timeout(cfg.timeout)
        .https_only(false);
    if !cfg.proxy.trim().is_empty() {
        b = b.proxy(
            reqwest::Proxy::all(cfg.proxy.trim())
                .map_err(|e| Error::Other(format!("proxy: {e}")))?,
        );
    }
    b.build().map_err(|e| Error::Network(e.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Signal {
    Run,
    Pause,
    Cancel,
}

/// Pause/cancel handle shared between the UI and a running download.
#[derive(Debug, Clone)]
pub struct Control {
    tx: Arc<watch::Sender<Signal>>,
}

impl Default for Control {
    fn default() -> Self {
        Self::new()
    }
}

impl Control {
    pub fn new() -> Self {
        Self {
            tx: Arc::new(watch::channel(Signal::Run).0),
        }
    }
    pub fn pause(&self) {
        self.tx.send_replace(Signal::Pause);
    }
    pub fn cancel(&self) {
        self.tx.send_replace(Signal::Cancel);
    }
    pub fn signal(&self) -> Signal {
        *self.tx.borrow()
    }
    fn subscribe(&self) -> watch::Receiver<Signal> {
        self.tx.subscribe()
    }
    /// Watch pause/cancel requests (used by protocol adapters such as HLS).
    pub fn subscribe_signal(&self) -> watch::Receiver<Signal> {
        self.tx.subscribe()
    }
}

#[derive(Debug, Clone)]
pub struct Request {
    pub url: Url,
    pub dir: PathBuf,
    /// Name chosen by the user; otherwise taken from the server.
    pub filename: Option<String>,
    /// Set when resuming a known download: keep writing to this exact path.
    pub final_path: Option<PathBuf>,
    pub segments: u32,
    pub headers: Vec<(String, String)>,
    pub expected_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub enum Event {
    /// Final destination decided (sent once, before any bytes).
    Meta {
        final_path: PathBuf,
        filename: String,
        total: Option<u64>,
        resumable: bool,
        connections: u32,
    },
    Progress {
        downloaded: u64,
        total: Option<u64>,
    },
    /// Retrying after a transient error.
    Retry {
        attempt: u32,
        error: String,
    },
    Verifying,
}

pub type EventSink = Arc<dyn Fn(Event) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Completed {
        path: PathBuf,
        bytes: u64,
        sha256: String,
    },
    Paused,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Segment {
    start: u64,
    /// Inclusive end; None = until EOF (size unknown).
    end: Option<u64>,
    done: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct ResumeState {
    version: u32,
    url_sha256: String,
    total: Option<u64>,
    etag: Option<String>,
    last_modified: Option<String>,
    ranges: bool,
    segments: Vec<Segment>,
}

#[derive(Debug, Clone)]
struct Probe {
    total: Option<u64>,
    ranges: bool,
    name: String,
    etag: Option<String>,
    last_modified: Option<String>,
}

pub struct Downloader {
    client: reqwest::Client,
    limiter: Arc<SpeedLimiter>,
    backoff: Backoff,
}

fn url_hash(url: &Url) -> String {
    hex(&Sha256::digest(url.as_str().as_bytes()))
}

/// Validated request headers.
pub fn header_map(headers: &[(String, String)]) -> Result<HeaderMap> {
    let mut map = HeaderMap::new();
    for (k, v) in headers {
        validate_header(k, v)?;
        let name = HeaderName::from_bytes(k.trim().as_bytes())
            .map_err(|e| Error::InvalidHeader(e.to_string()))?;
        let value =
            HeaderValue::from_str(v.trim()).map_err(|e| Error::InvalidHeader(e.to_string()))?;
        map.append(name, value);
    }
    Ok(map)
}

fn retry_after(resp: &reqwest::Response) -> Option<u64> {
    resp.headers()
        .get("retry-after")?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Parse `bytes a-b/total`.
fn content_range_total(v: &str) -> Option<u64> {
    v.trim()
        .strip_prefix("bytes")?
        .trim()
        .split('/')
        .nth(1)?
        .trim()
        .parse()
        .ok()
}

fn plan_segments(total: Option<u64>, ranges: bool, wanted: u32) -> Vec<Segment> {
    match (total, ranges) {
        (Some(0), _) => vec![Segment {
            start: 0,
            end: None,
            done: 0,
        }],
        (Some(total), true) => {
            let n = (wanted.max(1) as u64).min((total / MIN_SEGMENT).max(1));
            let size = total / n;
            (0..n)
                .map(|i| {
                    let start = i * size;
                    let end = if i == n - 1 {
                        total - 1
                    } else {
                        start + size - 1
                    };
                    Segment {
                        start,
                        end: Some(end),
                        done: 0,
                    }
                })
                .collect()
        }
        (Some(total), false) => vec![Segment {
            start: 0,
            end: Some(total.saturating_sub(1)),
            done: 0,
        }],
        (None, _) => vec![Segment {
            start: 0,
            end: None,
            done: 0,
        }],
    }
}

impl Downloader {
    pub fn new(client: reqwest::Client, limiter: Arc<SpeedLimiter>, backoff: Backoff) -> Self {
        Self {
            client,
            limiter,
            backoff,
        }
    }

    async fn probe(&self, url: &Url, headers: &HeaderMap, control: &Control) -> Result<Probe> {
        let mut attempt = 0;
        loop {
            if control.signal() != Signal::Run {
                return Err(Error::Other("stopped".into()));
            }
            let res = self
                .client
                .get(url.clone())
                .headers(headers.clone())
                .header("Range", "bytes=0-0")
                .send()
                .await;
            let err = match res {
                Ok(resp) => {
                    let status = resp.status();
                    if status == StatusCode::PARTIAL_CONTENT || status.is_success() {
                        let h = resp.headers();
                        let enc = h
                            .get("content-encoding")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("identity");
                        if !enc.trim().is_empty() && !enc.trim().eq_ignore_ascii_case("identity") {
                            // Compressed bodies would corrupt byte ranges and the saved file.
                            return Err(Error::Other(format!(
                                "server sent compressed content ({enc}); refusing"
                            )));
                        }
                        let ranges = status == StatusCode::PARTIAL_CONTENT;
                        let total = if ranges {
                            h.get(CONTENT_RANGE)
                                .and_then(|v| v.to_str().ok())
                                .and_then(content_range_total)
                        } else {
                            resp.content_length()
                        };
                        let name = h
                            .get(CONTENT_DISPOSITION)
                            .and_then(|v| v.to_str().ok())
                            .and_then(filename_from_disposition)
                            .unwrap_or_else(|| filename_from_url(resp.url()));
                        let etag = h
                            .get(ETAG)
                            .and_then(|v| v.to_str().ok())
                            .map(str::to_string);
                        let last_modified = h
                            .get(LAST_MODIFIED)
                            .and_then(|v| v.to_str().ok())
                            .map(str::to_string);
                        return Ok(Probe {
                            total,
                            ranges,
                            name,
                            etag,
                            last_modified,
                        });
                    }
                    if status == StatusCode::RANGE_NOT_SATISFIABLE {
                        // Empty file: the only satisfiable range would be none.
                        let name = filename_from_url(resp.url());
                        return Ok(Probe {
                            total: Some(0),
                            ranges: false,
                            name,
                            etag: None,
                            last_modified: None,
                        });
                    }
                    let hint = retry_after(&resp);
                    let e = Error::Status(status.as_u16());
                    if !e.is_transient() || attempt >= self.backoff.retries {
                        return Err(e);
                    }
                    attempt += 1;
                    tokio::time::sleep(self.backoff.delay_with_hint(attempt, hint)).await;
                    continue;
                }
                Err(e) => Error::from(e),
            };
            if !err.is_transient() || attempt >= self.backoff.retries {
                return Err(err);
            }
            attempt += 1;
            tokio::time::sleep(self.backoff.delay(attempt)).await;
        }
    }

    /// Run (or resume) a download until it completes, is paused/cancelled, or fails.
    /// On failure the partial file and state are kept so the job can be resumed.
    pub async fn download(
        &self,
        req: Request,
        control: Control,
        sink: EventSink,
    ) -> Result<Outcome> {
        let headers = header_map(&req.headers)?;
        let expected = req
            .expected_sha256
            .as_deref()
            .map(normalise_sha256)
            .transpose()?;
        let probe = match self.probe(&req.url, &headers, &control).await {
            Ok(p) => p,
            Err(_) if control.signal() == Signal::Pause => return Ok(Outcome::Paused),
            Err(_) if control.signal() == Signal::Cancel => {
                if let Some(p) = &req.final_path {
                    cleanup(p).await;
                }
                return Ok(Outcome::Cancelled);
            }
            Err(e) => return Err(e),
        };

        let final_path = match &req.final_path {
            Some(p) => p.clone(),
            None => {
                tokio::fs::create_dir_all(&req.dir).await?;
                let name = req
                    .filename
                    .as_deref()
                    .map(safe_filename)
                    .unwrap_or_else(|| probe.name.clone());
                resolve_conflict(&req.dir, &name)
            }
        };
        if let Some(parent) = final_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let part = part_path(&final_path);
        let state_file = state_path(&final_path);
        ensure_regular_or_missing(&part)?;
        ensure_regular_or_missing(&state_file)?;

        // Resume only if the saved state describes the same remote file.
        let saved: Option<ResumeState> = tokio::fs::read(&state_file)
            .await
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let part_len = tokio::fs::metadata(&part).await.map(|m| m.len()).ok();
        let mut state = match saved {
            Some(s)
                if s.url_sha256 == url_hash(&req.url)
                    && s.total == probe.total
                    && s.ranges == probe.ranges
                    && (probe.etag.is_none() || s.etag == probe.etag)
                    && (probe.last_modified.is_none()
                        || s.last_modified == probe.last_modified)
                    && part_len.is_some() =>
            {
                s
            }
            _ => ResumeState {
                version: 1,
                url_sha256: url_hash(&req.url),
                total: probe.total,
                etag: probe.etag.clone(),
                last_modified: probe.last_modified.clone(),
                ranges: probe.ranges,
                segments: plan_segments(probe.total, probe.ranges, req.segments),
            },
        };
        // Without range support a partially written file cannot be continued.
        if !state.ranges {
            for s in &mut state.segments {
                s.done = 0;
            }
        }
        let fresh = state.segments.iter().all(|s| s.done == 0);
        if fresh {
            let f = tokio::fs::File::create(&part).await?;
            if let (Some(total), true) = (state.total, state.segments.len() > 1) {
                f.set_len(total).await?;
            }
            f.sync_all().await?;
        }
        let filename = final_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download")
            .to_string();
        sink(Event::Meta {
            final_path: final_path.clone(),
            filename,
            total: state.total,
            resumable: state.ranges,
            connections: state.segments.len() as u32,
        });
        atomic_write(&state_file, &serde_json::to_vec(&state)?)?;

        let counters: Arc<Vec<AtomicU64>> = Arc::new(
            state
                .segments
                .iter()
                .map(|s| AtomicU64::new(s.done))
                .collect(),
        );
        let progress_now = {
            let counters = counters.clone();
            move || {
                counters
                    .iter()
                    .map(|c| c.load(Ordering::Relaxed))
                    .sum::<u64>()
            }
        };
        sink(Event::Progress {
            downloaded: progress_now(),
            total: state.total,
        });

        // Periodic state saver + progress reporter.
        let (stop_tx, mut stop_rx) = watch::channel(false);
        let saver = {
            let counters = counters.clone();
            let state = state.clone();
            let state_file = state_file.clone();
            let sink = sink.clone();
            let progress_now = progress_now.clone();
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_millis(500));
                let mut n = 0u32;
                loop {
                    tokio::select! {
                        _ = tick.tick() => {}
                        _ = stop_rx.changed() => break,
                    }
                    sink(Event::Progress {
                        downloaded: progress_now(),
                        total: state.total,
                    });
                    n += 1;
                    if n % 2 == 0 {
                        let mut s = state.clone();
                        for (seg, c) in s.segments.iter_mut().zip(counters.iter()) {
                            seg.done = c.load(Ordering::Relaxed);
                        }
                        if let Ok(bytes) = serde_json::to_vec(&s) {
                            let _ = atomic_write(&state_file, &bytes);
                        }
                    }
                }
            })
        };

        let mut tasks = Vec::new();
        for (i, seg) in state.segments.iter().cloned().enumerate() {
            let ctx = SegCtx {
                client: self.client.clone(),
                limiter: self.limiter.clone(),
                backoff: self.backoff,
                url: req.url.clone(),
                headers: headers.clone(),
                part: part.clone(),
                ranges: state.ranges,
                counter: counters.clone(),
                index: i,
                control: control.clone(),
                sink: sink.clone(),
                single: state.segments.len() == 1,
            };
            tasks.push(tokio::spawn(async move { ctx.run(seg).await }));
        }
        let mut first_err: Option<Error> = None;
        for t in tasks {
            match t.await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    if first_err.is_none() {
                        control_stop_others(&control);
                        first_err = Some(e);
                    }
                }
                Err(join) => {
                    first_err = first_err.or(Some(Error::Other(format!("worker crashed: {join}"))))
                }
            }
        }
        let _ = stop_tx.send(true);
        let _ = saver.await;

        // Persist the precise state before deciding what happened.
        for (seg, c) in state.segments.iter_mut().zip(counters.iter()) {
            seg.done = c.load(Ordering::Relaxed);
        }
        let signal = control.signal();
        if signal == Signal::Cancel {
            cleanup(&final_path).await;
            return Ok(Outcome::Cancelled);
        }
        atomic_write(&state_file, &serde_json::to_vec(&state)?)?;
        if signal == Signal::Pause {
            sink(Event::Progress {
                downloaded: progress_now(),
                total: state.total,
            });
            return Ok(Outcome::Paused);
        }
        if let Some(e) = first_err {
            return Err(e);
        }

        let bytes = progress_now();
        if let Some(total) = state.total {
            if bytes != total {
                return Err(Error::Other(format!(
                    "incomplete download: {bytes} of {total} bytes"
                )));
            }
        }
        sink(Event::Verifying);
        let sha256 = sha256_file(&part).await?;
        if let Some(exp) = expected {
            if exp != sha256 {
                // Keep nothing that failed verification.
                cleanup(&final_path).await;
                return Err(Error::Checksum {
                    expected: exp,
                    actual: sha256,
                });
            }
        }
        let target = if tokio::fs::try_exists(&final_path).await.unwrap_or(false) {
            let dir = final_path.parent().unwrap_or(Path::new("."));
            resolve_conflict(
                dir,
                final_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("download"),
            )
        } else {
            final_path.clone()
        };
        tokio::fs::rename(&part, &target).await?;
        let _ = tokio::fs::remove_file(&state_file).await;
        sink(Event::Progress {
            downloaded: bytes,
            total: Some(bytes),
        });
        Ok(Outcome::Completed {
            path: target,
            bytes,
            sha256,
        })
    }
}

/// Refuse pre-planted symlinks, directories or hard-linked files at our sidecar paths.
pub fn ensure_regular_or_missing(path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Err(_) => Ok(()),
        Ok(m) if m.file_type().is_symlink() || !m.is_file() => Err(Error::Other(format!(
            "refusing unsafe partial path {}",
            path.display()
        ))),
        Ok(m) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if m.nlink() > 1 {
                    return Err(Error::Other(format!(
                        "refusing hard-linked partial path {}",
                        path.display()
                    )));
                }
            }
            let _ = m;
            Ok(())
        }
    }
}

fn control_stop_others(_control: &Control) {
    // Other segments keep running on purpose: their progress is saved and the
    // job can be resumed. The first error is reported once all have stopped.
}

async fn cleanup(final_path: &Path) {
    let _ = tokio::fs::remove_file(part_path(final_path)).await;
    let _ = tokio::fs::remove_file(state_path(final_path)).await;
}

struct SegCtx {
    client: reqwest::Client,
    limiter: Arc<SpeedLimiter>,
    backoff: Backoff,
    url: Url,
    headers: HeaderMap,
    part: PathBuf,
    ranges: bool,
    counter: Arc<Vec<AtomicU64>>,
    index: usize,
    control: Control,
    sink: EventSink,
    single: bool,
}

enum Step {
    Done,
    Stopped,
}

impl SegCtx {
    fn done(&self) -> u64 {
        self.counter[self.index].load(Ordering::Relaxed)
    }

    async fn run(self, seg: Segment) -> Result<()> {
        let mut attempt = 0u32;
        loop {
            let before = self.done();
            match self.fetch(&seg).await {
                Ok(Step::Done) | Ok(Step::Stopped) => return Ok(()),
                Err((e, hint)) => {
                    if self.control.signal() != Signal::Run {
                        return Ok(());
                    }
                    if self.done() > before {
                        attempt = 0; // progress was made; this is a fresh failure
                    }
                    if !e.is_transient() || attempt >= self.backoff.retries {
                        return Err(e);
                    }
                    attempt += 1;
                    (self.sink)(Event::Retry {
                        attempt,
                        error: e.to_string(),
                    });
                    let mut rx = self.control.subscribe();
                    tokio::select! {
                        _ = tokio::time::sleep(self.backoff.delay_with_hint(attempt, hint)) => {}
                        _ = rx.changed() => return Ok(()),
                    }
                }
            }
        }
    }

    /// Write buffered bytes, then count them as durable progress.
    async fn flush(&self, buf: &mut Vec<u8>, file: &mut tokio::fs::File) -> std::io::Result<()> {
        if !buf.is_empty() {
            file.write_all(buf).await?;
            self.counter[self.index].fetch_add(buf.len() as u64, Ordering::Relaxed);
            buf.clear();
        }
        Ok(())
    }

    async fn fetch(&self, seg: &Segment) -> std::result::Result<Step, (Error, Option<u64>)> {
        let wrap = |e: Error| (e, None);
        let mut done = self.done();
        if let Some(end) = seg.end {
            if seg.start + done > end {
                return Ok(Step::Done);
            }
        }
        let mut req = self
            .client
            .get(self.url.clone())
            .headers(self.headers.clone());
        let ranged = self.ranges && (!self.single || done > 0 || seg.end.is_some());
        if ranged {
            let from = seg.start + done;
            req = req.header(
                "Range",
                match seg.end {
                    Some(end) => format!("bytes={from}-{end}"),
                    None => format!("bytes={from}-"),
                },
            );
        }
        let mut rx = self.control.subscribe();
        let resp = tokio::select! {
            r = req.send() => r.map_err(|e| wrap(e.into()))?,
            _ = rx.changed() => return Ok(Step::Stopped),
        };
        let status = resp.status();
        if status == StatusCode::RANGE_NOT_SATISFIABLE && seg.end.is_none() && done > 0 {
            return Ok(Step::Done);
        }
        if !status.is_success() {
            let hint = retry_after(&resp);
            return Err((Error::Status(status.as_u16()), hint));
        }
        if ranged && status != StatusCode::PARTIAL_CONTENT {
            if self.single && seg.start == 0 {
                // Server ignored the range: start this (only) segment over.
                self.counter[self.index].store(0, Ordering::Relaxed);
                done = 0;
            } else {
                return Err(wrap(Error::RangeUnsupported));
            }
        }
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .open(&self.part)
            .await
            .map_err(|e| wrap(e.into()))?;
        if self.single && done == 0 {
            file.set_len(0).await.map_err(|e| wrap(e.into()))?;
        }
        file.seek(std::io::SeekFrom::Start(seg.start + done))
            .await
            .map_err(|e| wrap(e.into()))?;
        let mut remaining = seg.end.map(|end| end + 1 - (seg.start + done));
        let mut buf: Vec<u8> = Vec::with_capacity(WRITE_BUFFER);
        let mut stream = resp.bytes_stream();
        loop {
            let next = tokio::select! {
                n = stream.next() => n,
                _ = rx.changed() => {
                    self.flush(&mut buf, &mut file).await.map_err(|e| wrap(e.into()))?;
                    file.flush().await.map_err(|e| wrap(e.into()))?;
                    return Ok(Step::Stopped);
                }
            };
            match next {
                Some(Ok(mut chunk)) => {
                    if let Some(rem) = remaining {
                        if chunk.len() as u64 > rem {
                            chunk.truncate(rem as usize);
                        }
                    }
                    self.limiter.acquire(chunk.len()).await;
                    if let Some(rem) = remaining.as_mut() {
                        *rem -= chunk.len() as u64;
                    }
                    buf.extend_from_slice(&chunk);
                    if buf.len() >= WRITE_BUFFER {
                        self.flush(&mut buf, &mut file)
                            .await
                            .map_err(|e| wrap(e.into()))?;
                    }
                    if remaining == Some(0) {
                        break;
                    }
                }
                Some(Err(e)) => {
                    let _ = self.flush(&mut buf, &mut file).await;
                    let _ = file.flush().await;
                    return Err(wrap(e.into()));
                }
                None => break,
            }
        }
        self.flush(&mut buf, &mut file)
            .await
            .map_err(|e| wrap(e.into()))?;
        file.flush().await.map_err(|e| wrap(e.into()))?;
        file.sync_data().await.map_err(|e| wrap(e.into()))?;
        if let Some(rem) = remaining {
            if rem > 0 {
                return Err(wrap(Error::Network(format!(
                    "connection closed with {rem} bytes left"
                ))));
            }
        }
        Ok(Step::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn segment_planning() {
        let s = plan_segments(Some(10 * MIN_SEGMENT + 3), true, 4);
        assert_eq!(s.len(), 4);
        assert_eq!(s[0].start, 0);
        assert_eq!(s.last().unwrap().end, Some(10 * MIN_SEGMENT + 2));
        for w in s.windows(2) {
            assert_eq!(w[0].end.unwrap() + 1, w[1].start);
        }
        assert_eq!(
            plan_segments(Some(100), true, 8).len(),
            1,
            "tiny files use one connection"
        );
        assert_eq!(plan_segments(None, true, 8).len(), 1);
        assert_eq!(plan_segments(Some(10 * MIN_SEGMENT), false, 8).len(), 1);
        assert_eq!(content_range_total("bytes 0-0/1234"), Some(1234));
        assert_eq!(content_range_total("bytes 0-0/*"), None);
    }
}
