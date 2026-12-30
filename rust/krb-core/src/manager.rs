// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Download queue: concurrency limit, scheduler window, pause/resume/cancel/retry,
//! persistence across restarts (`queue.json`), history and live events.
use crate::categories::categorise;
use crate::cookies::{cookie_header, headers_for, Cookie};
use crate::engine::{
    build_client, ClientConfig, Control, Downloader, Event, EventSink, Outcome, Request,
};
use crate::history::{History, HistoryRow};
use crate::limiter::SpeedLimiter;
use crate::retry::Backoff;
use crate::schedule::Schedule;
use crate::settings::Settings;
use crate::util::{
    atomic_write, filename_from_url, part_path, redact_url, safe_filename, validate_url,
};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Queued,
    Downloading,
    Verifying,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl JobState {
    pub fn as_str(self) -> &'static str {
        match self {
            JobState::Queued => "queued",
            JobState::Downloading => "downloading",
            JobState::Verifying => "verifying",
            JobState::Paused => "paused",
            JobState::Completed => "completed",
            JobState::Failed => "failed",
            JobState::Cancelled => "cancelled",
        }
    }
    pub fn is_active(self) -> bool {
        matches!(self, JobState::Downloading | JobState::Verifying)
    }
}

/// What the user asks for.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JobSpec {
    pub url: String,
    #[serde(default)]
    pub dir: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// Add paused instead of starting when a slot is free.
    #[serde(default)]
    pub start_paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Job {
    pub id: String,
    pub url: String,
    /// URL without credentials/query, safe for display.
    pub display_url: String,
    pub filename: String,
    /// The user typed the name; do not replace it with the server's.
    #[serde(default)]
    pub custom_name: bool,
    pub dir: String,
    pub path: Option<String>,
    pub category: String,
    pub state: JobState,
    pub total: Option<u64>,
    pub downloaded: u64,
    #[serde(default)]
    pub speed_bps: u64,
    #[serde(default)]
    pub eta_secs: Option<u64>,
    pub error: Option<String>,
    pub sha256: Option<String>,
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub connections: u32,
    #[serde(default)]
    pub resumable: bool,
    pub created_at: String,
}

struct Inner {
    jobs: Mutex<Vec<Job>>,
    controls: Mutex<HashMap<String, Control>>,
    settings: RwLock<Settings>,
    limiter: Arc<SpeedLimiter>,
    client: RwLock<reqwest::Client>,
    cookies: RwLock<Vec<Cookie>>,
    history: Option<History>,
    queue_file: Option<PathBuf>,
    default_dir: PathBuf,
    events: broadcast::Sender<Job>,
    seq: AtomicU64,
}

#[derive(Clone)]
pub struct Manager {
    inner: Arc<Inner>,
}

fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn client_config(s: &Settings) -> ClientConfig {
    ClientConfig {
        proxy: s.proxy.clone(),
        user_agent: s.user_agent.clone(),
        timeout: Duration::from_secs(s.timeout_secs),
        connect_timeout: Duration::from_secs(s.timeout_secs.min(20)),
    }
}

impl Manager {
    /// `data_dir` = where `queue.json` / `history.sqlite3` live (None for tests).
    pub fn new(
        settings: Settings,
        data_dir: Option<&Path>,
        default_download_dir: PathBuf,
    ) -> Result<Self> {
        let mut settings = settings;
        settings.sanitise();
        let client = build_client(&client_config(&settings))?;
        let history = match data_dir {
            Some(d) => Some(History::open(&d.join("history.sqlite3"))?),
            None => None,
        };
        let queue_file = data_dir.map(|d| d.join("queue.json"));
        let mut jobs: Vec<Job> = queue_file
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for j in &mut jobs {
            // Interrupted by a quit/crash: continue automatically.
            if j.state.is_active() {
                j.state = JobState::Queued;
            }
            j.speed_bps = 0;
            j.eta_secs = None;
        }
        let (events, _) = broadcast::channel(1024);
        let limiter = Arc::new(SpeedLimiter::new(settings.speed_limit_bps));
        Ok(Self {
            inner: Arc::new(Inner {
                jobs: Mutex::new(jobs),
                controls: Mutex::new(HashMap::new()),
                settings: RwLock::new(settings),
                limiter,
                client: RwLock::new(client),
                cookies: RwLock::new(Vec::new()),
                history,
                queue_file,
                default_dir: default_download_dir,
                events,
                seq: AtomicU64::new(0),
            }),
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Job> {
        self.inner.events.subscribe()
    }

    pub fn settings(&self) -> Settings {
        self.inner.settings.read().unwrap().clone()
    }

    pub fn history(&self) -> Option<&History> {
        self.inner.history.as_ref()
    }

    pub fn default_dir(&self) -> PathBuf {
        let s = self.settings();
        if s.download_directory.trim().is_empty() {
            self.inner.default_dir.clone()
        } else {
            PathBuf::from(s.download_directory)
        }
    }

    /// Apply new settings live (limits, proxy, concurrency, schedule).
    pub fn apply_settings(&self, mut s: Settings) -> Result<()> {
        s.sanitise();
        let client = build_client(&client_config(&s))?;
        *self.inner.client.write().unwrap() = client;
        self.inner.limiter.set_rate(s.speed_limit_bps);
        *self.inner.settings.write().unwrap() = s;
        self.pump();
        Ok(())
    }

    pub fn set_cookies(&self, cookies: Vec<Cookie>) {
        *self.inner.cookies.write().unwrap() = cookies;
    }

    pub fn cookie_count(&self) -> usize {
        self.inner.cookies.read().unwrap().len()
    }

    pub fn list(&self) -> Vec<Job> {
        self.inner.jobs.lock().unwrap().clone()
    }

    pub fn get(&self, id: &str) -> Option<Job> {
        self.inner
            .jobs
            .lock()
            .unwrap()
            .iter()
            .find(|j| j.id == id)
            .cloned()
    }

    fn next_id(&self) -> String {
        let n = self.inner.seq.fetch_add(1, Ordering::Relaxed);
        format!(
            "{:x}{:04x}",
            chrono::Local::now().timestamp_millis(),
            n & 0xffff
        )
    }

    pub fn add(&self, spec: JobSpec) -> Result<Job> {
        let url = validate_url(&spec.url)?;
        for (k, v) in &spec.headers {
            crate::util::validate_header(k, v)?;
        }
        let expected = spec
            .sha256
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(crate::checksum::normalise_sha256)
            .transpose()?;
        let s = self.settings();
        let guess = spec
            .filename
            .as_deref()
            .filter(|f| !f.trim().is_empty())
            .map(safe_filename)
            .unwrap_or_else(|| filename_from_url(&url));
        let category = categorise(&guess, &s.category_rules);
        let mut dir = spec
            .dir
            .as_deref()
            .filter(|d| !d.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_dir());
        if s.category_subfolders && spec.dir.is_none() {
            dir = dir.join(&category);
        }
        let job = Job {
            id: self.next_id(),
            url: url.to_string(),
            display_url: redact_url(&url),
            filename: guess,
            custom_name: spec
                .filename
                .as_deref()
                .is_some_and(|f| !f.trim().is_empty()),
            dir: dir.to_string_lossy().into_owned(),
            path: None,
            category,
            state: if spec.start_paused {
                JobState::Paused
            } else {
                JobState::Queued
            },
            total: None,
            downloaded: 0,
            speed_bps: 0,
            eta_secs: None,
            error: None,
            sha256: None,
            expected_sha256: expected,
            headers: spec.headers.clone(),
            connections: 0,
            resumable: false,
            created_at: now_string(),
        };
        self.inner.jobs.lock().unwrap().push(job.clone());
        self.record_history(&job);
        self.persist();
        let _ = self.inner.events.send(job.clone());
        self.pump();
        Ok(job)
    }

    fn update<F: FnOnce(&mut Job)>(&self, id: &str, f: F) -> Option<Job> {
        let job = {
            let mut jobs = self.inner.jobs.lock().unwrap();
            let j = jobs.iter_mut().find(|j| j.id == id)?;
            f(j);
            j.clone()
        };
        let _ = self.inner.events.send(job.clone());
        Some(job)
    }

    pub fn pause(&self, id: &str) -> Result<()> {
        let state = self
            .get(id)
            .ok_or_else(|| Error::Other("no such download".into()))?
            .state;
        match state {
            JobState::Queued => {
                self.update(id, |j| j.state = JobState::Paused);
                self.persist();
            }
            JobState::Downloading | JobState::Verifying => {
                if let Some(c) = self.inner.controls.lock().unwrap().get(id) {
                    c.pause();
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn resume(&self, id: &str) -> Result<()> {
        let job = self
            .get(id)
            .ok_or_else(|| Error::Other("no such download".into()))?;
        if matches!(
            job.state,
            JobState::Paused | JobState::Failed | JobState::Cancelled
        ) {
            self.update(id, |j| {
                j.state = JobState::Queued;
                j.error = None;
            });
            self.persist();
            self.pump();
        }
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        let job = self
            .get(id)
            .ok_or_else(|| Error::Other("no such download".into()))?;
        if job.state.is_active() {
            if let Some(c) = self.inner.controls.lock().unwrap().get(id) {
                c.cancel();
            }
        } else if job.state != JobState::Completed {
            if let Some(p) = &job.path {
                let p = PathBuf::from(p);
                let _ = std::fs::remove_file(part_path(&p));
                let _ = std::fs::remove_file(crate::util::state_path(&p));
            }
            let job = self.update(id, |j| {
                j.state = JobState::Cancelled;
                j.speed_bps = 0;
            });
            if let Some(j) = job {
                self.record_history(&j);
            }
            self.persist();
        }
        Ok(())
    }

    /// Remove from the list (cancels first when running). Downloaded files are kept.
    pub fn remove(&self, id: &str) -> Result<()> {
        self.cancel(id)?;
        self.inner
            .jobs
            .lock()
            .unwrap()
            .retain(|j| j.id != id || j.state.is_active());
        self.persist();
        Ok(())
    }

    pub fn pause_all(&self) {
        for j in self.list() {
            let _ = self.pause(&j.id);
        }
    }

    pub fn resume_all(&self) {
        for j in self.list() {
            if j.state == JobState::Paused {
                let _ = self.resume(&j.id);
            }
        }
    }

    pub fn clear_finished(&self) {
        self.inner
            .jobs
            .lock()
            .unwrap()
            .retain(|j| !matches!(j.state, JobState::Completed | JobState::Cancelled));
        self.persist();
    }

    fn persist(&self) {
        let Some(path) = &self.inner.queue_file else {
            return;
        };
        let jobs: Vec<Job> = self
            .list()
            .into_iter()
            .filter(|j| !matches!(j.state, JobState::Completed | JobState::Cancelled))
            .collect();
        if let Ok(bytes) = serde_json::to_vec_pretty(&jobs) {
            let _ = atomic_write(path, &bytes);
        }
    }

    fn record_history(&self, j: &Job) {
        if let Some(h) = &self.inner.history {
            let _ = h.upsert(&HistoryRow {
                id: j.id.clone(),
                url: j.url.clone(),
                filename: j.filename.clone(),
                category: j.category.clone(),
                state: j.state.as_str().into(),
                total_bytes: j.total.map(|t| t as i64),
                downloaded_bytes: j.downloaded as i64,
                created_at: None,
                completed_at: None,
                error: j.error.clone(),
                path: j.path.clone(),
                sha256: j.sha256.clone(),
            });
        }
    }

    /// Start queued jobs while slots are free and the schedule allows. Needs a Tokio runtime.
    pub fn pump(&self) {
        let s = self.settings();
        let schedule =
            Schedule::from_strings(&s.schedule_start_at, &s.schedule_stop_at).unwrap_or_default();
        if !schedule.may_start() {
            return;
        }
        loop {
            let next = {
                let mut jobs = self.inner.jobs.lock().unwrap();
                let active = jobs.iter().filter(|j| j.state.is_active()).count() as u32;
                if active >= s.max_concurrent {
                    None
                } else {
                    jobs.iter_mut()
                        .find(|j| j.state == JobState::Queued)
                        .map(|j| {
                            j.state = JobState::Downloading;
                            j.error = None;
                            j.clone()
                        })
                }
            };
            let Some(job) = next else { break };
            let _ = self.inner.events.send(job.clone());
            let me = self.clone();
            tokio::spawn(async move { me.run(job).await });
        }
    }

    /// Re-check the scheduler window every few seconds (call once at startup).
    pub fn spawn_ticker(&self) -> tokio::task::JoinHandle<()> {
        let me = self.clone();
        tokio::spawn(async move {
            let mut t = tokio::time::interval(Duration::from_secs(5));
            loop {
                t.tick().await;
                me.pump();
            }
        })
    }

    async fn run(&self, job: Job) {
        let control = Control::new();
        self.inner
            .controls
            .lock()
            .unwrap()
            .insert(job.id.clone(), control.clone());
        let s = self.settings();
        let url = match validate_url(&job.url) {
            Ok(u) => u,
            Err(e) => {
                self.finish(&job.id, Err(e));
                return;
            }
        };
        let mut headers = headers_for(&s.site_headers, &url);
        headers.extend(job.headers.iter().cloned());
        let has_cookie = headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("cookie"));
        if !has_cookie {
            let now = chrono::Utc::now().timestamp();
            if let Some(c) = cookie_header(&self.inner.cookies.read().unwrap(), &url, now) {
                headers.push(("Cookie".into(), c));
            }
        }
        let final_path = job
            .path
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| part_path(p).exists());
        let req = Request {
            url,
            dir: PathBuf::from(&job.dir),
            filename: if job.custom_name {
                Some(job.filename.clone())
            } else {
                None
            },
            final_path,
            segments: s.segments,
            headers,
            expected_sha256: job.expected_sha256.clone(),
        };
        let client = self.inner.client.read().unwrap().clone();
        let backoff = Backoff {
            retries: s.retries,
            ..Backoff::default()
        };

        let me = self.clone();
        let id = job.id.clone();
        let rate = Arc::new(Mutex::new((Instant::now(), job.downloaded, 0f64)));
        let sink: EventSink = Arc::new(move |ev: Event| match ev {
            Event::Meta {
                final_path,
                filename,
                total,
                resumable,
                connections,
            } => {
                me.update(&id, |j| {
                    j.path = Some(final_path.to_string_lossy().into_owned());
                    j.filename = filename;
                    j.total = total;
                    j.resumable = resumable;
                    j.connections = connections;
                });
                me.persist();
            }
            Event::Progress { downloaded, total } => {
                let (speed, eta) = {
                    let mut r = rate.lock().unwrap();
                    let dt = r.0.elapsed().as_secs_f64();
                    if dt >= 0.4 {
                        let inst = (downloaded.saturating_sub(r.1)) as f64 / dt;
                        r.2 = if r.2 == 0.0 {
                            inst
                        } else {
                            r.2 * 0.6 + inst * 0.4
                        };
                        r.0 = Instant::now();
                        r.1 = downloaded;
                    }
                    let eta = total
                        .filter(|_| r.2 > 1.0)
                        .map(|t| (t.saturating_sub(downloaded) as f64 / r.2) as u64);
                    (r.2 as u64, eta)
                };
                me.update(&id, |j| {
                    j.downloaded = downloaded;
                    if total.is_some() {
                        j.total = total;
                    }
                    j.speed_bps = speed;
                    j.eta_secs = eta;
                });
            }
            Event::Retry { attempt, error } => {
                me.update(&id, |j| j.error = Some(format!("retry {attempt}: {error}")));
            }
            Event::Verifying => {
                me.update(&id, |j| j.state = JobState::Verifying);
            }
        });
        let result = if crate::hls::is_hls_url(&req.url) {
            match crate::engine::header_map(&req.headers) {
                Ok(headers) => {
                    let hreq = crate::hls::HlsRequest {
                        url: req.url,
                        dir: req.dir,
                        filename: req.filename,
                        final_path: req.final_path,
                        headers,
                    };
                    crate::hls::download(&client, &self.inner.limiter, backoff, hreq, control, sink)
                        .await
                }
                Err(e) => Err(e),
            }
        } else {
            Downloader::new(client, self.inner.limiter.clone(), backoff)
                .download(req, control, sink)
                .await
        };
        self.finish(&job.id, result);
    }

    fn finish(&self, id: &str, result: Result<Outcome>) {
        self.inner.controls.lock().unwrap().remove(id);
        let job = self.update(id, |j| {
            j.speed_bps = 0;
            j.eta_secs = None;
            match result {
                Ok(Outcome::Completed {
                    path,
                    bytes,
                    sha256,
                }) => {
                    j.state = JobState::Completed;
                    j.filename = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    j.path = Some(path.to_string_lossy().into_owned());
                    j.downloaded = bytes;
                    j.total = Some(bytes);
                    j.sha256 = Some(sha256);
                    j.error = None;
                }
                Ok(Outcome::Paused) => j.state = JobState::Paused,
                Ok(Outcome::Cancelled) => {
                    j.state = JobState::Cancelled;
                    j.downloaded = 0;
                }
                Err(e) => {
                    j.state = JobState::Failed;
                    j.error = Some(e.to_string());
                }
            }
        });
        if let Some(j) = job {
            self.record_history(&j);
        }
        self.persist();
        self.pump();
    }
}
