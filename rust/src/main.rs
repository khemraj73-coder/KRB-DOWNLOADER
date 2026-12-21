use anyhow::{Context, Result, bail};
use clap::Parser;
use futures_util::StreamExt;
use krb_downloader::{
    download::{DownloadProgress, DownloadState},
    legacy_import::import_python_data,
    queue::DownloadQueue,
    queue_persistence::{
        PersistedDownloadJob, clear_restorable_queue, restore_restorable_queue,
        save_restorable_queue,
    },
    resume::{ResumeMetadata, apply_resume_headers, validate_resume_response},
    retry::RetryPolicy,
    settings::AppSettings,
    storage::{NewDownloadRecord, Storage},
};
use reqwest::{
    StatusCode,
    header::{ETAG, LAST_MODIFIED},
};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    io::SeekFrom,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    fs::{self, OpenOptions},
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
    sync::{Mutex, watch},
    time::{Instant, sleep},
};

#[derive(Debug, Parser)]
#[command(
    name = "krb-downloader",
    version,
    about = "KRB DOWNLOADER — Rust edition"
)]
struct Args {
    /// Launch the native desktop interface
    #[arg(long, conflicts_with_all = ["url", "queue_file", "resume_queue", "clear_queue", "import_python_data_dir"])]
    gui: bool,
    /// HTTP or HTTPS URL to download
    #[arg(required_unless_present_any = ["queue_file", "gui", "resume_queue", "clear_queue", "import_python_data_dir"], conflicts_with_all = ["queue_file", "resume_queue", "clear_queue", "import_python_data_dir"])]
    url: Option<String>,
    /// Output file path (defaults to the URL filename)
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Request timeout in seconds
    #[arg(long, default_value_t = 30)]
    timeout: u64,
    /// Optional SQLite database for download history and persistent queue recovery
    #[arg(long)]
    history_db: Option<PathBuf>,
    /// Text file containing one HTTP(S) URL per line (# comments are ignored)
    #[arg(long, conflicts_with_all = ["url", "resume_queue", "clear_queue", "import_python_data_dir"])]
    queue_file: Option<PathBuf>,
    /// Restore and continue the last persisted queue (requires --history-db)
    #[arg(long, requires = "history_db", conflicts_with_all = ["url", "queue_file", "clear_queue", "gui"])]
    resume_queue: bool,
    /// Delete the saved restart-recovery queue (requires --history-db)
    #[arg(long, requires = "history_db", conflicts_with_all = ["url", "queue_file", "resume_queue", "gui", "import_python_data_dir"])]
    clear_queue: bool,
    /// Import legacy Python settings.json and history.sqlite3 from this directory (requires --history-db)
    #[arg(long, requires = "history_db", conflicts_with_all = ["url", "queue_file", "resume_queue", "clear_queue", "gui"])]
    import_python_data_dir: Option<PathBuf>,
    /// Override the saved concurrency preference for a new queue-file run (1..=16)
    #[arg(long, requires = "queue_file", value_parser = clap::value_parser!(u8).range(1..=16))]
    max_concurrent: Option<u8>,
    /// Verify the completed file against a 64-character SHA-256 hex digest (single URL only)
    #[arg(long, value_parser = validate_sha256_argument, conflicts_with_all = ["queue_file", "resume_queue", "clear_queue", "gui", "import_python_data_dir"])]
    expected_sha256: Option<String>,
    /// Read one SHA-256 digest per queue job (64 hex chars or '-' to skip); never persisted
    #[arg(long = "queue-sha256-file", conflicts_with = "expected_sha256")]
    queue_sha256_file: Option<PathBuf>,
    /// Add an HTTP header as 'Name: Value' (repeatable; never persisted)
    #[arg(long = "header", conflicts_with_all = ["clear_queue", "gui", "import_python_data_dir"])]
    headers: Vec<String>,
    /// Use an HTTP/HTTPS proxy (credentials in proxy URLs are not accepted)
    #[arg(long, conflicts_with_all = ["clear_queue", "gui", "import_python_data_dir"])]
    proxy: Option<String>,
}

fn validate_sha256_argument(value: &str) -> Result<String, String> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("SHA-256 must contain exactly 64 hexadecimal characters".to_owned());
    }
    Ok(value.to_ascii_lowercase())
}

fn parse_custom_headers(values: &[String]) -> Result<reqwest::header::HeaderMap> {
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
    use std::str::FromStr;

    const RESERVED: &[&str] = &[
        "host",
        "range",
        "if-range",
        "content-length",
        "transfer-encoding",
        "connection",
        "proxy-authorization",
    ];
    let mut headers = HeaderMap::new();
    for value in values {
        let (raw_name, raw_value) = value
            .split_once(':')
            .context("Custom headers must use the format 'Name: Value'")?;
        let name = raw_name.trim();
        if name.is_empty()
            || RESERVED
                .iter()
                .any(|reserved| name.eq_ignore_ascii_case(reserved))
        {
            bail!("Custom header name is empty or reserved");
        }
        let name =
            HeaderName::from_bytes(name.as_bytes()).context("Custom header name is invalid")?;
        let value = HeaderValue::from_str(raw_value.trim())
            .context("Custom header value is invalid or contains forbidden characters")?;
        headers.insert(name, value);
    }
    Ok(headers)
}

fn validate_proxy_url(raw: &str) -> Result<url::Url> {
    let parsed = url::Url::parse(raw).context("Invalid proxy URL")?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        bail!("Proxy must be an HTTP/HTTPS URL without embedded credentials, query, or fragment");
    }
    Ok(parsed)
}

fn same_origin(left: &url::Url, right: &url::Url) -> bool {
    left.scheme() == right.scheme()
        && left.host_str().is_some_and(|host| {
            right
                .host_str()
                .is_some_and(|other| host.eq_ignore_ascii_case(other))
        })
        && left.port_or_known_default() == right.port_or_known_default()
}

async fn calculate_sha256(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Verify a completed temporary download and discard both temporary artifacts on mismatch.
async fn verify_sha256(temporary: &Path, sidecar: &Path, expected: &str) -> Result<String> {
    let actual = calculate_sha256(temporary).await?;
    if actual != expected {
        let _ = fs::remove_file(temporary).await;
        let _ = fs::remove_file(sidecar).await;
        bail!(
            "SHA-256 mismatch: expected {expected}, received {actual}; incomplete file discarded"
        );
    }
    Ok(actual)
}

fn safe_filename(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches([' ', '.']);
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "download".to_owned()
    } else {
        cleaned.chars().take(240).collect()
    }
}

fn validate_download_url(raw: &str) -> Result<url::Url> {
    let parsed = url::Url::parse(raw).context("Invalid URL")?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        bail!("A valid HTTP or HTTPS URL is required");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("Credentials embedded in URLs are not accepted");
    }
    Ok(parsed)
}

fn output_path(args: &Args, raw_url: &str) -> Result<PathBuf> {
    if let Some(path) = &args.output {
        return Ok(path.clone());
    }
    let parsed = validate_download_url(raw_url)?;
    let name = parsed
        .path_segments()
        .and_then(|mut segments| segments.rfind(|v| !v.is_empty()))
        .map(safe_filename)
        .unwrap_or_else(|| "download".to_owned());
    if let Some(directory) = std::env::var_os("KRB_DOWNLOADER_DOWNLOAD_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    {
        if !directory.is_absolute() {
            bail!(
                "Download directory must be an absolute path: {}",
                directory.display()
            );
        }
        std::fs::create_dir_all(&directory).with_context(|| {
            format!(
                "Could not create download directory {}",
                directory.display()
            )
        })?;
        if !directory.is_dir() {
            bail!(
                "Download directory path is not a directory: {}",
                directory.display()
            );
        }
        return Ok(directory.join(name));
    }
    Ok(PathBuf::from(name))
}

fn validate_received_length(received: u64, expected: Option<u64>) -> Result<()> {
    if let Some(expected) = expected {
        if received != expected {
            bail!("Incomplete download: received {received} of {expected} expected bytes");
        }
    }
    Ok(())
}

fn temporary_path(destination: &Path) -> Result<PathBuf> {
    let name = destination
        .file_name()
        .context("Output path has no filename")?
        .to_string_lossy();
    Ok(destination.with_file_name(format!(".{name}.krb-part")))
}

fn metadata_path(temporary: &Path) -> PathBuf {
    temporary.with_extension("krb-resume.json")
}

#[cfg(windows)]
async fn replace_metadata_file(source: &Path, destination: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };

    let source_wide: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination_wide: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    // MoveFileExW with REPLACE_EXISTING replaces the previous sidecar atomically on Windows.
    let result = unsafe {
        MoveFileExW(
            source_wide.as_ptr(),
            destination_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        return Err(std::io::Error::last_os_error())
            .context("Could not atomically replace resume metadata");
    }
    Ok(())
}

#[cfg(not(windows))]
async fn replace_metadata_file(source: &Path, destination: &Path) -> Result<()> {
    fs::rename(source, destination)
        .await
        .context("Could not atomically replace resume metadata")
}

const RESUME_CHECKPOINT_INTERVAL: u64 = 4 * 1024 * 1024;

/// Sync bytes before advancing the durable resume offset. Uncommitted tail bytes
/// are truncated safely on the next run if the process exits between checkpoints.
async fn sync_resume_checkpoint(
    file: &mut tokio::fs::File,
    sidecar: &Path,
    url: &str,
    progress: &DownloadProgress,
    total: Option<u64>,
    validator: &(Option<String>, Option<String>),
) -> Result<bool> {
    file.flush()
        .await
        .context("Could not flush download checkpoint")?;
    file.sync_data()
        .await
        .context("Could not sync download checkpoint")?;

    if let Some(total_bytes) =
        total.filter(|total| progress.received_bytes > 0 && progress.received_bytes < *total)
    {
        if validator.0.is_some() || validator.1.is_some() {
            let metadata = ResumeMetadata::new(
                url,
                progress.received_bytes,
                Some(total_bytes),
                validator.0.clone(),
                validator.1.clone(),
            )?;
            persist_metadata(sidecar, &metadata).await?;
        }
    }
    Ok(sidecar.exists())
}

async fn persist_metadata(path: &Path, metadata: &ResumeMetadata) -> Result<()> {
    let file_name = path
        .file_name()
        .context("Invalid metadata path")?
        .to_string_lossy();
    let temporary = path.with_file_name(format!(
        "{file_name}.{}.{}.new",
        std::process::id(),
        metadata.offset
    ));
    let json = metadata.to_json()?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .await
        .context("Could not safely create resume metadata staging file")?;
    file.write_all(json.as_bytes()).await?;
    file.sync_all().await?;
    drop(file);
    replace_metadata_file(&temporary, path).await?;
    Ok(())
}

async fn wait_for_resume(
    paused: &mut watch::Receiver<bool>,
    cancellation: &mut watch::Receiver<bool>,
) -> Result<()> {
    while *paused.borrow() {
        if *cancellation.borrow() {
            bail!("Download cancelled by user");
        }
        tokio::select! {
            result = paused.changed() => {
                result.context("Pause control channel closed")?;
            }
            result = cancellation.changed() => {
                result.context("Cancellation control channel closed")?;
                if *cancellation.borrow() {
                    bail!("Download cancelled by user");
                }
            }
        }
    }
    if *cancellation.borrow() {
        bail!("Download cancelled by user");
    }
    Ok(())
}

async fn send_with_retry(
    request: reqwest::RequestBuilder,
    policy: RetryPolicy,
    cancellation: &mut watch::Receiver<bool>,
) -> Result<reqwest::Response> {
    let attempts = policy.attempts();

    for attempt in 1..=attempts {
        let retryable_request = request
            .try_clone()
            .context("Could not safely clone the idempotent download request")?;
        let send_result = tokio::select! {
            result = retryable_request.send() => result,
            signal = cancellation.changed() => {
                signal.context("Cancellation channel closed")?;
                bail!("Download cancelled by user");
            }
        };
        match send_result {
            Ok(response) if policy.retries_status(response.status()) && attempt < attempts => {
                let status = response.status();
                let delay = policy.delay_for_response(response.headers(), attempt);
                drop(response);
                eprintln!(
                    "Transient HTTP status {status}; retrying attempt {}/{} after {:.1}s",
                    attempt + 1,
                    attempts,
                    delay.as_secs_f64()
                );
                tokio::select! {
                    _ = sleep(delay) => {},
                    signal = cancellation.changed() => {
                        signal.context("Cancellation channel closed")?;
                        bail!("Download cancelled by user");
                    }
                }
            }
            Ok(response) => return Ok(response),
            Err(error) if policy.retries_error(&error) && attempt < attempts => {
                let delay = policy.delay_before_retry(attempt);
                eprintln!(
                    "Temporary network error; retrying attempt {}/{} after {:.1}s",
                    attempt + 1,
                    attempts,
                    delay.as_secs_f64()
                );
                tokio::select! {
                    _ = sleep(delay) => {},
                    signal = cancellation.changed() => {
                        signal.context("Cancellation channel closed")?;
                        bail!("Download cancelled by user");
                    }
                }
            }
            Err(error) => return Err(error).context("HTTP download request failed"),
        }
    }

    bail!("Download request exhausted its retry attempts")
}

/// A process-wide bandwidth scheduler shared by every download worker.
/// Each chunk reserves its transmission time before it is written, so parallel
/// queue workers share one aggregate cap rather than each receiving a full cap.
#[derive(Debug)]
struct BandwidthLimiter {
    bytes_per_second: u64,
    next_available: Instant,
}

impl BandwidthLimiter {
    fn new(bytes_per_second: u64) -> Result<Self> {
        if bytes_per_second == 0 {
            bail!("Bandwidth limit must be greater than zero");
        }
        Ok(Self {
            bytes_per_second,
            next_available: Instant::now(),
        })
    }

    fn reserve_delay(&mut self, byte_count: usize) -> Duration {
        if byte_count == 0 {
            return Duration::ZERO;
        }
        let now = Instant::now();
        let start = self.next_available.max(now);
        let seconds = byte_count as f64 / self.bytes_per_second as f64;
        let finish = start + Duration::from_secs_f64(seconds);
        self.next_available = finish;
        finish.saturating_duration_since(now)
    }
}

type SharedBandwidthLimiter = Arc<Mutex<BandwidthLimiter>>;

async fn load_settings(database_path: Option<PathBuf>) -> Result<AppSettings> {
    let Some(database_path) = database_path else {
        return Ok(AppSettings::default());
    };
    tokio::task::spawn_blocking(move || -> Result<AppSettings> {
        let storage = Storage::open(database_path)?;
        AppSettings::load(&storage)
    })
    .await
    .context("Could not load saved download preferences")?
}

fn retry_policy_from_settings(settings: &AppSettings) -> RetryPolicy {
    RetryPolicy {
        max_attempts: u32::from(settings.retry_attempts),
        ..RetryPolicy::default()
    }
}

async fn update_history(
    database_path: &Path,
    entry_id: i64,
    downloaded_bytes: u64,
    status: &'static str,
    finished_at: Option<i64>,
) -> Result<()> {
    let database_path = database_path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let storage = Storage::open(database_path)?;
        if !storage.update_download_progress(entry_id, downloaded_bytes, status, finished_at)? {
            bail!("SQLite history entry disappeared before progress update");
        }
        Ok(())
    })
    .await
    .context("SQLite history update task failed")??;
    Ok(())
}

async fn set_history_total(database_path: &Path, entry_id: i64, total_bytes: u64) -> Result<()> {
    let database_path = database_path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let storage = Storage::open(database_path)?;
        if !storage.set_download_total(entry_id, total_bytes)? {
            bail!("SQLite history entry disappeared before total-size update");
        }
        Ok(())
    })
    .await
    .context("SQLite history total-size update task failed")??;
    Ok(())
}

async fn mark_history_failed(
    database_path: Option<&Path>,
    entry_id: Option<i64>,
    downloaded_bytes: u64,
) -> Result<()> {
    if let (Some(database_path), Some(entry_id)) = (database_path, entry_id) {
        update_history(
            database_path,
            entry_id,
            downloaded_bytes,
            "failed",
            Some(unix_timestamp()?),
        )
        .await?;
    }
    Ok(())
}

async fn mark_history_cancelled(
    database_path: Option<&Path>,
    entry_id: Option<i64>,
    downloaded_bytes: u64,
) -> Result<()> {
    if let (Some(database_path), Some(entry_id)) = (database_path, entry_id) {
        update_history(
            database_path,
            entry_id,
            downloaded_bytes,
            "cancelled",
            Some(unix_timestamp()?),
        )
        .await?;
    }
    Ok(())
}

fn unix_timestamp() -> Result<i64> {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .context("System clock is earlier than the Unix epoch")?
            .as_secs(),
    )
    .context("System time exceeds SQLite's supported integer range")
}

fn response_validator(headers: &reqwest::header::HeaderMap) -> (Option<String>, Option<String>) {
    let etag = headers
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .filter(|value| value.starts_with('"') && value.ends_with('"') && !value.starts_with("W/"))
        .map(str::to_owned);
    let last_modified = headers
        .get(LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    (etag, last_modified)
}

fn validate_queue_destinations(urls: &[String]) -> Result<()> {
    let mut destinations = HashSet::new();
    for url in urls {
        let args = Args {
            url: Some(url.clone()),
            output: None,
            timeout: 30,
            history_db: None,
            queue_file: None,
            max_concurrent: None,
            gui: false,
            resume_queue: false,
            clear_queue: false,
            import_python_data_dir: None,
            expected_sha256: None,
            queue_sha256_file: None,
            headers: Vec::new(),
            proxy: None,
        };
        let destination = output_path(&args, url)?;
        // Windows filesystems are normally case-insensitive. Normalize keys so
        // a queue cannot race two workers against the same output/partial file.
        let key = destination.to_string_lossy().to_lowercase();
        if !destinations.insert(key) {
            bail!(
                "Queue contains multiple URLs with the same destination filename: {}",
                destination.display()
            );
        }
    }
    Ok(())
}

fn parse_queue_sha256_manifest(
    contents: &str,
    expected_jobs: usize,
) -> Result<Vec<Option<String>>> {
    let mut digests = Vec::new();
    for (index, line) in contents.lines().enumerate() {
        let value = line.trim();
        if value.is_empty() || value.starts_with('#') {
            continue;
        }
        if value == "-" {
            digests.push(None);
            continue;
        }
        let digest = validate_sha256_argument(value).map_err(|error| {
            anyhow::anyhow!(
                "Invalid SHA-256 manifest entry on line {}: {error}",
                index + 1
            )
        })?;
        digests.push(Some(digest));
    }
    if digests.len() != expected_jobs {
        bail!(
            "SHA-256 manifest has {} entries, but the queue has {expected_jobs} jobs",
            digests.len()
        );
    }
    Ok(digests)
}

fn parse_queue_text(contents: &str) -> Result<Vec<String>> {
    let mut urls = Vec::new();
    for (index, line) in contents.lines().enumerate() {
        let value = line.trim();
        if value.is_empty() || value.starts_with('#') {
            continue;
        }
        validate_download_url(value)
            .with_context(|| format!("Invalid URL on queue-file line {}", index + 1))?;
        urls.push(value.to_owned());
    }
    if urls.is_empty() {
        bail!("Queue file contains no download URLs");
    }
    Ok(urls)
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    if args.queue_sha256_file.is_some() && !(args.resume_queue || args.queue_file.is_some()) {
        bail!("--queue-sha256-file requires --queue-file or --resume-queue");
    }
    if let Some(source_directory) = args.import_python_data_dir.clone() {
        let database = args
            .history_db
            .clone()
            .context("--history-db is required")?;
        let report =
            tokio::task::spawn_blocking(move || import_python_data(source_directory, database))
                .await
                .context("Python data import task failed")??;
        println!(
            "Python data migration backup: {}",
            report.backup_directory.display()
        );
        println!("Settings imported: {}", report.settings_imported);
        println!("History entries imported: {}", report.history_imported);
        println!(
            "Sensitive history rows skipped: {}",
            report.sensitive_rows_skipped
        );
        if report.already_imported {
            println!(
                "This exact Python data snapshot was already imported; no duplicate rows were added."
            );
        }
        return Ok(());
    }
    if args.gui {
        krb_downloader::gui::run().map_err(|error| anyhow::anyhow!("GUI failed: {error}"))?;
        return Ok(());
    }
    let (cancel_tx, cancellation) = watch::channel(false);
    let ctrl_c_sender = cancel_tx.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            let _ = ctrl_c_sender.send(true);
        }
    });
    if let Some(cancel_path) = std::env::var_os("KRB_DOWNLOADER_CANCEL_FILE").map(PathBuf::from) {
        tokio::spawn(async move {
            loop {
                if fs::try_exists(&cancel_path).await.unwrap_or(false) {
                    let _ = cancel_tx.send(true);
                    break;
                }
                sleep(Duration::from_millis(100)).await;
            }
        });
    }
    let (pause_tx, pause_receiver) = watch::channel(false);
    if let Some(pause_path) = std::env::var_os("KRB_DOWNLOADER_PAUSE_FILE").map(PathBuf::from) {
        tokio::spawn(async move {
            let mut last_state = false;
            loop {
                let paused = fs::try_exists(&pause_path).await.unwrap_or(false);
                if paused != last_state {
                    let _ = pause_tx.send(paused);
                    last_state = paused;
                }
                sleep(Duration::from_millis(100)).await;
            }
        });
    }
    let settings = load_settings(args.history_db.clone()).await?;
    settings.validate()?;
    let retry_policy = retry_policy_from_settings(&settings);
    let bandwidth_limiter = settings
        .max_bandwidth_bytes_per_second
        .map(BandwidthLimiter::new)
        .transpose()?
        .map(|limiter| Arc::new(Mutex::new(limiter)));
    if args.clear_queue {
        let database = args
            .history_db
            .clone()
            .context("--history-db is required")?;
        tokio::task::spawn_blocking(move || -> Result<()> {
            let storage = Storage::open(database)?;
            clear_restorable_queue(&storage)
        })
        .await
        .context("Queue-clear task failed")??;
        println!("Saved download queue cleared.");
        return Ok(());
    }

    if args.resume_queue || args.queue_file.is_some() {
        if args.queue_sha256_file.is_some() && args.expected_sha256.is_some() {
            bail!("Use either --expected-sha256 or --queue-sha256-file, not both");
        }
        if args.output.is_some() {
            bail!("--output cannot be used with a queue; each job has its own destination");
        }

        let (mut queue, jobs) = if args.resume_queue {
            let database = args
                .history_db
                .clone()
                .context("--history-db is required")?;
            tokio::task::spawn_blocking(move || -> Result<_> {
                let storage = Storage::open(database)?;
                restore_restorable_queue(&storage)?.context("No saved download queue was found")
            })
            .await
            .context("Queue restore task failed")??
        } else {
            let queue_path = args
                .queue_file
                .clone()
                .context("--queue-file is required")?;
            let queue_text = fs::read_to_string(&queue_path)
                .await
                .with_context(|| format!("Could not read queue file: {}", queue_path.display()))?;
            let urls = parse_queue_text(&queue_text)?;
            validate_queue_destinations(&urls)?;

            let mut queue_settings = settings.clone();
            if let Some(limit) = args.max_concurrent {
                queue_settings.max_concurrent_downloads = limit;
            }
            queue_settings.validate()?;

            let mut queue = DownloadQueue::from_settings(&queue_settings)?;
            let mut jobs = Vec::with_capacity(urls.len());
            for (index, url) in urls.into_iter().enumerate() {
                let id = format!("job-{:04}", index + 1);
                let destination = output_path(
                    &Args {
                        url: Some(url.clone()),
                        output: None,
                        timeout: args.timeout,
                        history_db: None,
                        queue_file: None,
                        max_concurrent: None,
                        gui: false,
                        resume_queue: false,
                        clear_queue: false,
                        import_python_data_dir: None,
                        expected_sha256: None,
                        queue_sha256_file: None,
                        headers: Vec::new(),
                        proxy: None,
                    },
                    &url,
                )?;
                queue.enqueue(id.clone())?;
                jobs.push(PersistedDownloadJob {
                    id,
                    source_url: url,
                    destination: destination.to_string_lossy().into_owned(),
                });
            }
            (queue, jobs)
        };

        if jobs.is_empty() {
            if args.resume_queue {
                let database = args
                    .history_db
                    .clone()
                    .context("--history-db is required")?;
                tokio::task::spawn_blocking(move || -> Result<()> {
                    let storage = Storage::open(database)?;
                    clear_restorable_queue(&storage)
                })
                .await
                .context("Could not clear an empty saved queue")??;
                println!("There are no unfinished downloads to resume.");
                return Ok(());
            }
            bail!("The download queue is empty");
        }
        let urls: Vec<String> = jobs.iter().map(|job| job.source_url.clone()).collect();
        validate_queue_destinations(&urls)?;

        let expected_digests = if let Some(manifest_path) = args.queue_sha256_file.as_ref() {
            let contents = fs::read_to_string(manifest_path).await.with_context(|| {
                format!(
                    "Could not read SHA-256 manifest: {}",
                    manifest_path.display()
                )
            })?;
            parse_queue_sha256_manifest(&contents, jobs.len())?
        } else {
            vec![None; jobs.len()]
        };
        let expected_digest_by_id: HashMap<String, Option<String>> = jobs
            .iter()
            .zip(expected_digests)
            .map(|(job, digest)| (job.id.clone(), digest))
            .collect();

        let url_by_id: HashMap<String, String> = jobs
            .iter()
            .map(|job| (job.id.clone(), job.source_url.clone()))
            .collect();
        let job_by_id: HashMap<String, PersistedDownloadJob> = jobs
            .iter()
            .cloned()
            .map(|job| (job.id.clone(), job))
            .collect();

        let queue_is_persistable = jobs.iter().all(|job| {
            url::Url::parse(&job.source_url)
                .map(|url| {
                    matches!(url.scheme(), "http" | "https")
                        && url.host_str().is_some()
                        && url.username().is_empty()
                        && url.password().is_none()
                        && url.query().is_none()
                        && url.fragment().is_none()
                })
                .unwrap_or(false)
        });
        let checkpoint_database = args.history_db.clone().filter(|_| queue_is_persistable);
        if args.history_db.is_some() && !queue_is_persistable {
            eprintln!(
                "Warning: this queue contains signed or query-bearing URLs. It will run normally, but restart recovery is disabled for this queue to avoid saving access tokens."
            );
            if let Some(database) = args.history_db.clone() {
                tokio::task::spawn_blocking(move || -> Result<()> {
                    let storage = Storage::open(database)?;
                    clear_restorable_queue(&storage)
                })
                .await
                .context("Could not clear previous queue snapshot")??;
            }
        }
        if let Some(database) = checkpoint_database.clone() {
            let queue_jobs = jobs.clone();
            let queue_for_save = queue.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                let storage = Storage::open(database)?;
                save_restorable_queue(&queue_for_save, &queue_jobs, &storage)
            })
            .await
            .context("Initial queue persistence task failed")??;
        }

        let timeout = args.timeout;
        let worker_job_by_id = job_by_id.clone();
        let worker_expected_digest_by_id = expected_digest_by_id.clone();
        let worker_headers_seed = args.headers.clone();
        let worker_proxy_seed = args.proxy.clone();
        let history_db = args.history_db.clone();
        let worker_retry_policy = retry_policy;
        let worker_bandwidth_limiter = bandwidth_limiter.clone();
        let scheduler_cancellation = cancellation.clone();
        let scheduler_pause = pause_receiver.clone();
        let worker_pause_seed = pause_receiver.clone();
        let worker_cancellation_seed = cancellation.clone();
        let checkpoint_database_for_worker = checkpoint_database.clone();
        let outcomes = queue
            .run_workers_with_pause_and_checkpoint(
                move |id| {
                    let url = url_by_id.get(&id).cloned();
                    let job = worker_job_by_id.get(&id).cloned();
                    let expected_sha256 = worker_expected_digest_by_id.get(&id).cloned().flatten();
                    let history_db = history_db.clone();
                    let worker_headers = worker_headers_seed.clone();
                    let worker_proxy = worker_proxy_seed.clone();
                    let worker_bandwidth_limiter = worker_bandwidth_limiter.clone();
                    let worker_cancellation = worker_cancellation_seed.clone();
                    let worker_pause = worker_pause_seed.clone();
                    async move {
                        let url = url.context("Queue item has no associated URL")?;
                        let job = job.context("Queue item has no associated descriptor")?;
                        download_one(
                            Args {
                                url: Some(url),
                                output: Some(PathBuf::from(job.destination)),
                                timeout,
                                history_db,
                                queue_file: None,
                                max_concurrent: None,
                                gui: false,
                                resume_queue: false,
                                clear_queue: false,
                                import_python_data_dir: None,
                                expected_sha256,
                                queue_sha256_file: None,
                                headers: worker_headers,
                                proxy: worker_proxy,
                            },
                            worker_retry_policy,
                            worker_bandwidth_limiter,
                            worker_cancellation,
                            worker_pause,
                        )
                        .await
                    }
                },
                scheduler_cancellation,
                scheduler_pause,
                move |queue_state| {
                    let Some(database) = checkpoint_database_for_worker.as_ref() else {
                        return Ok(());
                    };
                    let pending_jobs: Vec<PersistedDownloadJob> = queue_state
                        .items()
                        .iter()
                        .filter(|item| {
                            matches!(
                                item.state,
                                DownloadState::Queued
                                    | DownloadState::Connecting
                                    | DownloadState::Downloading
                                    | DownloadState::Finalizing
                            )
                        })
                        .filter_map(|item| job_by_id.get(&item.id).cloned())
                        .collect();
                    let storage = Storage::open(database)?;
                    save_restorable_queue(queue_state, &pending_jobs, &storage)
                },
            )
            .await?;

        let mut failures = 0;
        for outcome in outcomes {
            if outcome.succeeded {
                println!("{} completed", outcome.id);
            } else if outcome.error.as_deref() == Some("cancelled by user") {
                eprintln!("{} cancelled", outcome.id);
            } else {
                failures += 1;
                eprintln!(
                    "{} failed: {}",
                    outcome.id,
                    outcome.error.as_deref().unwrap_or("unknown worker error")
                );
            }
        }
        if let Some(database) = checkpoint_database {
            let queue_finished = queue.items().iter().all(|item| {
                matches!(
                    item.state,
                    DownloadState::Completed | DownloadState::Failed | DownloadState::Cancelled
                )
            });
            if queue_finished {
                tokio::task::spawn_blocking(move || -> Result<()> {
                    let storage = Storage::open(database)?;
                    clear_restorable_queue(&storage)
                })
                .await
                .context("Could not clear completed queue snapshot")??;
            }
        }
        if *cancellation.borrow() {
            bail!("Batch cancelled by user; resumable partial files were retained");
        }
        if failures > 0 {
            bail!("{failures} queued download(s) failed");
        }
        return Ok(());
    }

    download_one(
        args,
        retry_policy,
        bandwidth_limiter,
        cancellation,
        pause_receiver,
    )
    .await
}

const SEGMENTED_DOWNLOAD_MIN_SIZE: u64 = 16 * 1024 * 1024;
const SEGMENTED_DOWNLOAD_WORKERS: u64 = 4;

/// Attempt a validator-protected multi-range transfer for a fresh large file.
/// Returns false when the server does not advertise safe byte-range support.
struct SegmentedDownloadOptions {
    retry_policy: RetryPolicy,
    bandwidth_limiter: Option<SharedBandwidthLimiter>,
    cancellation: watch::Receiver<bool>,
    paused: watch::Receiver<bool>,
    history_db: Option<PathBuf>,
    history_entry_id: Option<i64>,
}

async fn download_segmented(
    client: &reqwest::Client,
    url: &str,
    destination: &Path,
    temporary: &Path,
    options: SegmentedDownloadOptions,
) -> Result<bool> {
    let SegmentedDownloadOptions {
        retry_policy,
        bandwidth_limiter,
        mut cancellation,
        paused,
        history_db,
        history_entry_id,
    } = options;
    use reqwest::header::{ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, IF_RANGE, RANGE};

    let head = send_with_retry(client.head(url), retry_policy, &mut cancellation).await?;
    if head.status() != StatusCode::OK
        || head
            .headers()
            .get(ACCEPT_RANGES)
            .and_then(|value| value.to_str().ok())
            .is_none_or(|value| !value.eq_ignore_ascii_case("bytes"))
    {
        return Ok(false);
    }
    // reqwest may report an empty body length for HEAD even when the
    // server correctly sends Content-Length for the corresponding GET.
    let Some(total) = head
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
    else {
        return Ok(false);
    };
    if total < SEGMENTED_DOWNLOAD_MIN_SIZE {
        return Ok(false);
    }
    let validator = response_validator(head.headers());
    let if_range = validator.0.clone().or_else(|| validator.1.clone());
    let Some(if_range) = if_range else {
        return Ok(false);
    };

    if let (Some(database), Some(entry_id)) = (history_db.as_deref(), history_entry_id) {
        set_history_total(database, entry_id, total).await?;
        update_history(database, entry_id, 0, "downloading", None).await?;
    }

    let output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temporary)
        .await
        .with_context(|| {
            format!(
                "Could not create segmented temporary file: {}",
                temporary.display()
            )
        })?;
    output.set_len(total).await?;
    output.sync_data().await?;
    drop(output);

    let file = Arc::new(Mutex::new(
        OpenOptions::new()
            .write(true)
            .read(true)
            .open(temporary)
            .await?,
    ));
    let segment_size = total.div_ceil(SEGMENTED_DOWNLOAD_WORKERS);
    let mut tasks = futures_util::stream::FuturesUnordered::new();
    let total_received = Arc::new(AtomicU64::new(0));
    let mut start = 0_u64;
    while start < total {
        let end = (start + segment_size - 1).min(total - 1);
        let expected_bytes = end - start + 1;
        let client = client.clone();
        let url = url.to_owned();
        let if_range = if_range.clone();
        let validator = validator.clone();
        let file = file.clone();
        let total_received = total_received.clone();
        let limiter = bandwidth_limiter.clone();
        let mut worker_cancellation = cancellation.clone();
        let mut worker_paused = paused.clone();

        tasks.push(async move {
            wait_for_resume(&mut worker_paused, &mut worker_cancellation).await?;
            let request = client
                .get(&url)
                .header(RANGE, format!("bytes={start}-{end}"))
                .header(IF_RANGE, if_range);
            let response = send_with_retry(request, retry_policy, &mut worker_cancellation)
                .await
                .context("Segment request failed")?;
            if response.status() != StatusCode::PARTIAL_CONTENT {
                bail!("Server did not honor byte range {start}-{end}");
            }
            let expected_range = format!("bytes {start}-{end}/{total}");
            let actual_range = response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .context("Segment response omitted a valid Content-Range")?;
            if actual_range != expected_range {
                bail!(
                    "Segment Content-Range mismatch: expected {expected_range}, got {actual_range}"
                );
            }
            if response.content_length() != Some(expected_bytes) {
                bail!("Segment Content-Length does not match the requested byte range");
            }
            let received_validator = response_validator(response.headers());
            if validator.0.is_some() && received_validator.0 != validator.0 {
                bail!("Resource ETag changed during segmented download");
            }
            if validator.1.is_some() && received_validator.1 != validator.1 {
                bail!("Resource Last-Modified changed during segmented download");
            }

            let mut stream = response.bytes_stream();
            let mut received = 0_u64;
            let mut last_progress_report = 0_u64;
            loop {
                let chunk_result = tokio::select! {
                    result = stream.next() => result,
                    signal = worker_paused.changed() => {
                        signal.context("Pause control channel closed")?;
                        wait_for_resume(&mut worker_paused, &mut worker_cancellation).await?;
                        continue;
                    }
                    signal = worker_cancellation.changed() => {
                        signal.context("Cancellation channel closed")?;
                        bail!("Download cancelled by user");
                    }
                };
                let Some(chunk_result) = chunk_result else {
                    break;
                };
                let chunk = chunk_result.context("Segment body stream failed")?;
                if let Some(limiter) = &limiter {
                    let delay = limiter.lock().await.reserve_delay(chunk.len());
                    if !delay.is_zero() {
                        sleep(delay).await;
                    }
                }
                let next = received
                    .checked_add(chunk.len() as u64)
                    .context("Segment byte counter overflow")?;
                if next > expected_bytes {
                    bail!("Server sent more bytes than the requested segment length");
                }
                let mut output = file.lock().await;
                output.seek(SeekFrom::Start(start + received)).await?;
                output.write_all(&chunk).await?;
                received = next;
                let aggregate = total_received.fetch_add(chunk.len() as u64, Ordering::Relaxed)
                    + chunk.len() as u64;
                if aggregate.saturating_sub(last_progress_report) >= 1024 * 1024
                    || aggregate == total
                {
                    eprintln!("Downloaded {aggregate} / {total} bytes");
                    last_progress_report = aggregate;
                }
            }
            if received != expected_bytes {
                bail!("Incomplete segment: received {received} of {expected_bytes} bytes");
            }
            Ok(())
        });
        start = end + 1;
    }

    while let Some(result) = tasks.next().await {
        if let Err(error) = result {
            drop(tasks);
            drop(file);
            let _ = fs::remove_file(temporary).await;
            return Err(error).context("Multi-connection download failed");
        }
    }

    let mut output = file.lock().await;
    if output.metadata().await?.len() != total {
        bail!("Segmented output file size does not match the server's advertised total");
    }
    output.flush().await?;
    output.sync_all().await?;
    drop(output);
    drop(file);

    fs::hard_link(temporary, destination)
        .await
        .context("Could not finalize segmented download without overwriting")?;
    if let (Some(database), Some(entry_id)) = (history_db.as_deref(), history_entry_id) {
        update_history(
            database,
            entry_id,
            total,
            "completed",
            Some(unix_timestamp()?),
        )
        .await?;
    }
    if let Err(error) = fs::remove_file(temporary).await {
        eprintln!("Warning: segmented download completed but temporary cleanup failed: {error}");
    }
    eprintln!(
        "\nCompleted with {SEGMENTED_DOWNLOAD_WORKERS} parallel range workers: {}",
        destination.display()
    );
    Ok(true)
}

async fn download_one(
    args: Args,
    retry_policy: RetryPolicy,
    bandwidth_limiter: Option<SharedBandwidthLimiter>,
    mut cancellation: watch::Receiver<bool>,
    mut paused: watch::Receiver<bool>,
) -> Result<()> {
    let url = args
        .url
        .as_deref()
        .context("Provide a URL or use --queue-file")?;
    let parsed = validate_download_url(url)?;
    let path = output_path(&args, url)?;

    if path.exists() {
        bail!(
            "Destination already exists: {} (choose another --output)",
            path.display()
        );
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if !parent.is_dir() {
            bail!("Output directory does not exist: {}", parent.display());
        }
    }

    let temporary = temporary_path(&path)?;
    let sidecar = metadata_path(&temporary);
    let history_entry_id = if let Some(database_path) = &args.history_db {
        let database_path = database_path.clone();
        let source_url = url.to_owned();
        let destination = path.clone();
        Some(
            tokio::task::spawn_blocking(move || -> Result<i64> {
                let storage = Storage::open(database_path)?;
                storage.record_download(NewDownloadRecord {
                    source_url: &source_url,
                    destination: &destination,
                    total_bytes: None,
                    downloaded_bytes: 0,
                    status: "queued",
                    finished_at: None,
                })
            })
            .await
            .context("SQLite history creation task failed")??,
        )
    } else {
        None
    };

    let custom_headers = parse_custom_headers(&args.headers)?;
    let has_custom_headers = !custom_headers.is_empty();
    let mut client_builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(args.timeout.clamp(1, 600)))
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().iter().any(|url| url.scheme() == "https")
                && attempt.url().scheme() != "https"
            {
                attempt.error("HTTPS-to-HTTP redirect blocked")
            } else if has_custom_headers
                && attempt
                    .previous()
                    .last()
                    .is_some_and(|previous| !same_origin(previous, attempt.url()))
            {
                // Arbitrary user headers may contain credentials. Never forward them
                // to another origin, even when their names are not recognizable.
                attempt.error("Cross-origin redirect blocked while custom headers are configured")
            } else if attempt.previous().len() >= 10 {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .user_agent(concat!("KRB-DOWNLOADER/", env!("CARGO_PKG_VERSION")));

    if !custom_headers.is_empty() {
        client_builder = client_builder.default_headers(custom_headers);
    }
    if let Some(proxy) = &args.proxy {
        let proxy_url = validate_proxy_url(proxy)?;
        client_builder = client_builder.proxy(reqwest::Proxy::all(proxy_url.as_str())?);
    }
    let client = client_builder.build()?;

    if args.expected_sha256.is_none() && !temporary.exists() && !sidecar.exists() {
        match download_segmented(
            &client,
            url,
            &path,
            &temporary,
            SegmentedDownloadOptions {
                retry_policy,
                bandwidth_limiter: bandwidth_limiter.clone(),
                cancellation: cancellation.clone(),
                paused: paused.clone(),
                history_db: args.history_db.clone(),
                history_entry_id,
            },
        )
        .await
        {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => {
                let _ = fs::remove_file(&temporary).await;
                if *cancellation.borrow() {
                    mark_history_cancelled(args.history_db.as_deref(), history_entry_id, 0).await?;
                } else {
                    mark_history_failed(args.history_db.as_deref(), history_entry_id, 0).await?;
                }
                return Err(error);
            }
        }
    }

    let mut state = DownloadState::Queued.transition(DownloadState::Connecting)?;
    let (response, mut file, mut progress, total, validator) = if temporary.exists() {
        let partial_info = fs::symlink_metadata(&temporary).await?;
        if partial_info.file_type().is_symlink() || !partial_info.is_file() {
            bail!("Partial download path must be a regular file, not a symlink");
        }
        if !sidecar.is_file() {
            bail!(
                "A partial file exists without resume metadata: {}. It was not modified.",
                temporary.display()
            );
        }
        let sidecar_info = fs::symlink_metadata(&sidecar).await?;
        if sidecar_info.file_type().is_symlink() || !sidecar_info.is_file() {
            bail!("Resume metadata path must be a regular file, not a symlink");
        }
        let metadata_text = fs::read_to_string(&sidecar)
            .await
            .context("Could not read resume metadata")?;
        let metadata = ResumeMetadata::from_json(&metadata_text)?;
        if !metadata.matches_url(url)? {
            bail!("The partial file belongs to a different URL; refusing to resume it");
        }
        let actual_length = fs::metadata(&temporary).await?.len();
        if actual_length < metadata.offset {
            bail!("Partial file is shorter than its saved resume offset");
        }
        if actual_length > metadata.offset {
            let repair = OpenOptions::new().write(true).open(&temporary).await?;
            repair.set_len(metadata.offset).await?;
            repair.sync_all().await?;
        }
        metadata.validate_partial_length(fs::metadata(&temporary).await?.len())?;

        let request = apply_resume_headers(client.get(parsed), &metadata)?;
        let response = match send_with_retry(request, retry_policy, &mut cancellation).await {
            Ok(response) => response,
            Err(error) => {
                if *cancellation.borrow() {
                    mark_history_cancelled(
                        args.history_db.as_deref(),
                        history_entry_id,
                        metadata.offset,
                    )
                    .await?;
                } else {
                    mark_history_failed(
                        args.history_db.as_deref(),
                        history_entry_id,
                        metadata.offset,
                    )
                    .await?;
                }
                return Err(error).context("Resume request failed");
            }
        };
        let total = match validate_resume_response(response.status(), response.headers(), &metadata)
        {
            Ok(total) => total,
            Err(error) => {
                mark_history_failed(
                    args.history_db.as_deref(),
                    history_entry_id,
                    metadata.offset,
                )
                .await?;
                return Err(error);
            }
        };
        let validator = (metadata.etag.clone(), metadata.last_modified.clone());
        let file = OpenOptions::new()
            .write(true)
            .append(true)
            .open(&temporary)
            .await?;
        let mut progress = DownloadProgress::new(Some(total));
        progress.record(metadata.offset)?;
        (response, file, progress, Some(total), validator)
    } else {
        if sidecar.exists() {
            bail!("Resume metadata exists without its partial file; refusing an unsafe restart");
        }
        let response = match send_with_retry(client.get(parsed), retry_policy, &mut cancellation)
            .await
        {
            Ok(response) => response,
            Err(error) => {
                if *cancellation.borrow() {
                    mark_history_cancelled(args.history_db.as_deref(), history_entry_id, 0).await?;
                } else {
                    mark_history_failed(args.history_db.as_deref(), history_entry_id, 0).await?;
                }
                return Err(error).context("Download request failed");
            }
        };
        if response.status() != StatusCode::OK {
            let status = response.status();
            drop(response);
            mark_history_failed(args.history_db.as_deref(), history_entry_id, 0).await?;
            bail!("A new download must start with HTTP 200; received {status}");
        }
        let total = response.content_length();
        let validator = response_validator(response.headers());
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .await
            .with_context(|| format!("Could not create temporary file: {}", temporary.display()))?;
        let progress = DownloadProgress::new(total);
        (response, file, progress, total, validator)
    };

    state = state.transition(DownloadState::Downloading)?;
    if let (Some(database_path), Some(entry_id)) = (&args.history_db, history_entry_id) {
        if let Some(total_bytes) = total {
            set_history_total(database_path, entry_id, total_bytes).await?;
        }
        update_history(
            database_path,
            entry_id,
            progress.received_bytes,
            "downloading",
            None,
        )
        .await?;
    }
    let mut stream = response.bytes_stream();
    let mut last_checkpoint = progress.received_bytes;
    let mut stream_retries = 0_u32;
    loop {
        if *paused.borrow() && !*cancellation.borrow() {
            let mut pause_cancellation = cancellation.clone();
            if let Err(error) = wait_for_resume(&mut paused, &mut pause_cancellation).await {
                if !*cancellation.borrow() {
                    return Err(error);
                }
            }
        }
        let chunk_result = tokio::select! {
            result = stream.next() => result,
            signal = paused.changed() => {
                signal.context("Pause control channel closed")?;
                let mut pause_cancellation = cancellation.clone();
                if let Err(error) = wait_for_resume(&mut paused, &mut pause_cancellation).await {
                    if !*cancellation.borrow() {
                        return Err(error);
                    }
                }
                continue;
            }
            signal = cancellation.changed() => {
                signal.context("Cancellation channel closed")?;
                let resumable = sync_resume_checkpoint(
                    &mut file,
                    &sidecar,
                    url,
                    &progress,
                    total,
                    &validator,
                )
                .await?;
                if let (Some(database_path), Some(entry_id)) = (&args.history_db, history_entry_id) {
                    update_history(
                        database_path,
                        entry_id,
                        progress.received_bytes,
                        "cancelled",
                        Some(unix_timestamp()?),
                    )
                    .await?;
                }
                state = state.transition(DownloadState::Cancelled)?;
                drop(file);
                if !resumable {
                    let _ = fs::remove_file(&temporary).await;
                    let _ = fs::remove_file(&sidecar).await;
                }
                if resumable {
                    eprintln!("\n{}: partial download retained at {}", state.label(), temporary.display());
                } else {
                    eprintln!("\n{}: non-resumable temporary data discarded", state.label());
                }
                bail!("Download cancelled by user");
            }
        };
        let Some(chunk_result) = chunk_result else {
            break;
        };
        let chunk = match chunk_result {
            Ok(chunk) => chunk,
            Err(error) => {
                let can_resume = total.is_some_and(|expected| {
                    progress.received_bytes > 0 && progress.received_bytes < expected
                }) && (validator.0.is_some() || validator.1.is_some());

                if !can_resume || stream_retries + 1 >= retry_policy.attempts() {
                    let resumable = if can_resume {
                        sync_resume_checkpoint(
                            &mut file, &sidecar, url, &progress, total, &validator,
                        )
                        .await?
                    } else {
                        false
                    };
                    if !resumable {
                        drop(file);
                        let _ = fs::remove_file(&temporary).await;
                        let _ = fs::remove_file(&sidecar).await;
                    }
                    if let (Some(database_path), Some(entry_id)) =
                        (&args.history_db, history_entry_id)
                    {
                        update_history(
                            database_path,
                            entry_id,
                            progress.received_bytes,
                            "failed",
                            Some(unix_timestamp()?),
                        )
                        .await?;
                    }
                    return Err(error).context(
                        "Network stream interrupted; partial data was retained only when resumable",
                    );
                }

                sync_resume_checkpoint(&mut file, &sidecar, url, &progress, total, &validator)
                    .await?;
                let metadata = ResumeMetadata::new(
                    url,
                    progress.received_bytes,
                    total,
                    validator.0.clone(),
                    validator.1.clone(),
                )?;
                stream_retries += 1;
                let delay = retry_policy.delay_before_retry(stream_retries);
                eprintln!(
                    "\nNetwork stream interrupted; resuming attempt {}/{} from byte {} after {:.1}s",
                    stream_retries + 1,
                    retry_policy.attempts(),
                    metadata.offset,
                    delay.as_secs_f64()
                );
                tokio::select! {
                    _ = sleep(delay) => {},
                    signal = cancellation.changed() => {
                        signal.context("Cancellation channel closed")?;
                        if let (Some(database_path), Some(entry_id)) =
                        (&args.history_db, history_entry_id)
                    {
                            update_history(
                                database_path,
                                entry_id,
                                progress.received_bytes,
                                "cancelled",
                                Some(unix_timestamp()?),
                            )
                            .await?;
                        }
                        state = state.transition(DownloadState::Cancelled)?;
                        eprintln!("\n{}: partial download retained for a future resume", state.label());
                        bail!("Download cancelled by user");
                    }
                }

                let request = match apply_resume_headers(client.get(url), &metadata) {
                    Ok(request) => request,
                    Err(error) => {
                        mark_history_failed(
                            args.history_db.as_deref(),
                            history_entry_id,
                            progress.received_bytes,
                        )
                        .await?;
                        return Err(error).context("Could not prepare automatic resume request");
                    }
                };
                let resumed = match send_with_retry(request, retry_policy, &mut cancellation).await
                {
                    Ok(response) => response,
                    Err(error) => {
                        if *cancellation.borrow() {
                            mark_history_cancelled(
                                args.history_db.as_deref(),
                                history_entry_id,
                                progress.received_bytes,
                            )
                            .await?;
                        } else {
                            mark_history_failed(
                                args.history_db.as_deref(),
                                history_entry_id,
                                progress.received_bytes,
                            )
                            .await?;
                        }
                        return Err(error).context("Automatic stream resume request failed");
                    }
                };
                let resumed_total = match validate_resume_response(
                    resumed.status(),
                    resumed.headers(),
                    &metadata,
                ) {
                    Ok(total_bytes) => total_bytes,
                    Err(error) => {
                        mark_history_failed(
                            args.history_db.as_deref(),
                            history_entry_id,
                            progress.received_bytes,
                        )
                        .await?;
                        return Err(error).context("Automatic stream resume validation failed");
                    }
                };
                if Some(resumed_total) != total {
                    mark_history_failed(
                        args.history_db.as_deref(),
                        history_entry_id,
                        progress.received_bytes,
                    )
                    .await?;
                    bail!("Remote file size changed during automatic stream resume");
                }

                drop(file);
                file = OpenOptions::new()
                    .write(true)
                    .append(true)
                    .open(&temporary)
                    .await
                    .context("Could not reopen partial file for automatic resume")?;
                stream = resumed.bytes_stream();
                last_checkpoint = progress.received_bytes;
                continue;
            }
        };
        if let Some(limiter) = &bandwidth_limiter {
            let delay = limiter.lock().await.reserve_delay(chunk.len());
            if !delay.is_zero() {
                sleep(delay).await;
            }
        }
        file.write_all(&chunk).await?;
        progress.record(chunk.len() as u64)?;

        if progress.received_bytes.saturating_sub(last_checkpoint) >= RESUME_CHECKPOINT_INTERVAL {
            sync_resume_checkpoint(&mut file, &sidecar, url, &progress, total, &validator).await?;
            last_checkpoint = progress.received_bytes;
            if let (Some(database_path), Some(entry_id)) = (&args.history_db, history_entry_id) {
                update_history(
                    database_path,
                    entry_id,
                    progress.received_bytes,
                    "downloading",
                    None,
                )
                .await?;
            }
        }

        if let Some(percent) = progress.percent() {
            eprint!(
                "\rDownloaded {}/{} bytes ({percent:.1}%)",
                progress.received_bytes,
                progress.total_bytes.unwrap_or_default()
            );
        } else {
            eprint!("\rDownloaded {} bytes", progress.received_bytes);
        }
    }
    if total.is_some_and(|total_bytes| progress.received_bytes < total_bytes)
        && progress.received_bytes > last_checkpoint
    {
        sync_resume_checkpoint(&mut file, &sidecar, url, &progress, total, &validator).await?;
    }

    if let Err(error) = validate_received_length(progress.received_bytes, total) {
        mark_history_failed(
            args.history_db.as_deref(),
            history_entry_id,
            progress.received_bytes,
        )
        .await?;
        return Err(error);
    }
    state = state.transition(DownloadState::Finalizing)?;
    if let Err(error) = file.flush().await {
        mark_history_failed(
            args.history_db.as_deref(),
            history_entry_id,
            progress.received_bytes,
        )
        .await?;
        return Err(error).context("Could not flush completed download");
    }
    if let Err(error) = file.sync_all().await {
        mark_history_failed(
            args.history_db.as_deref(),
            history_entry_id,
            progress.received_bytes,
        )
        .await?;
        return Err(error).context("Could not sync completed download");
    }
    drop(file);

    if let Some(expected) = args.expected_sha256.as_deref() {
        match verify_sha256(&temporary, &sidecar, expected).await {
            Ok(actual) => eprintln!("SHA-256 verified: {actual}"),
            Err(error) => {
                mark_history_failed(
                    args.history_db.as_deref(),
                    history_entry_id,
                    progress.received_bytes,
                )
                .await?;
                return Err(error).context("Could not verify SHA-256 for downloaded file");
            }
        }
    }

    // Hard-link creation is atomic and fails if the destination already exists.
    if let Err(error) = fs::hard_link(&temporary, &path).await {
        mark_history_failed(
            args.history_db.as_deref(),
            history_entry_id,
            progress.received_bytes,
        )
        .await?;
        return Err(error)
            .context("Could not finalize download without overwriting an existing file");
    }

    // Once the destination hard link exists, the downloaded file is complete.
    // Record success before best-effort cleanup so history never stays "downloading".
    state = state.transition(DownloadState::Completed)?;
    if let (Some(database_path), Some(entry_id)) = (&args.history_db, history_entry_id) {
        update_history(
            database_path,
            entry_id,
            progress.received_bytes,
            "completed",
            Some(unix_timestamp()?),
        )
        .await?;
    }
    if let Err(error) = fs::remove_file(&temporary).await {
        eprintln!("Warning: completed file is safe, but temporary link cleanup failed: {error}");
    }
    if sidecar.exists() {
        if let Err(error) = fs::remove_file(&sidecar).await {
            eprintln!(
                "Warning: completed file is safe, but resume metadata cleanup failed: {error}"
            );
        }
    }

    eprintln!("\n{}: {}", state.label(), path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bandwidth_limiter_rejects_a_zero_rate() {
        assert!(BandwidthLimiter::new(0).is_err());
        assert!(BandwidthLimiter::new(1).is_ok());
    }

    #[test]
    fn bandwidth_limiter_does_not_reserve_time_for_empty_chunks() {
        let now = Instant::now();
        let mut limiter = BandwidthLimiter {
            bytes_per_second: 1_024,
            next_available: now,
        };

        assert_eq!(limiter.reserve_delay(0), Duration::ZERO);
        assert_eq!(limiter.next_available, now);
    }

    #[test]
    fn bandwidth_limiter_reserves_one_shared_schedule_for_sequential_workers() {
        let now = Instant::now();
        let mut limiter = BandwidthLimiter {
            bytes_per_second: 1_024,
            next_available: now,
        };

        let first = limiter.reserve_delay(1_024);
        let second = limiter.reserve_delay(1_024);

        assert!(first <= Duration::from_secs(1));
        assert!(first >= Duration::from_millis(900));
        assert!(second <= Duration::from_secs(2));
        assert!(second >= Duration::from_millis(1_900));
        assert!(limiter.next_available.duration_since(now) >= Duration::from_secs(2));
    }

    #[test]
    fn validates_custom_headers_and_rejects_reserved_or_malformed_values() {
        let headers = super::parse_custom_headers(&[
            "X-Client: krb".to_owned(),
            "Authorization: Bearer example".to_owned(),
        ])
        .unwrap();
        assert_eq!(headers.get("x-client").unwrap(), "krb");
        assert_eq!(headers.get("authorization").unwrap(), "Bearer example");
        assert!(super::parse_custom_headers(&["Range: bytes=0-10".to_owned()]).is_err());
        assert!(super::parse_custom_headers(&["Bad Header: value".to_owned()]).is_err());
        assert!(super::parse_custom_headers(&["X-Test: bad\r\nInjected: yes".to_owned()]).is_err());
    }

    #[test]
    fn validates_proxy_urls_without_embedded_secrets() {
        assert!(super::validate_proxy_url("http://127.0.0.1:8080").is_ok());
        assert!(super::validate_proxy_url("https://proxy.example:8443").is_ok());
        assert!(super::validate_proxy_url("http://user:secret@127.0.0.1:8080").is_err());
        assert!(super::validate_proxy_url("socks5://127.0.0.1:1080").is_err());
        assert!(super::validate_proxy_url("http://127.0.0.1:8080/?token=secret").is_err());
    }

    #[test]
    fn custom_headers_block_cross_origin_redirects() {
        let a = url::Url::parse("https://example.com/file").unwrap();
        let b = url::Url::parse("https://cdn.example.net/file").unwrap();
        let same = url::Url::parse("https://example.com/other").unwrap();
        assert!(!super::same_origin(&a, &b));
        assert!(super::same_origin(&a, &same));
    }

    #[tokio::test]
    async fn pause_gate_waits_until_resume_signal() {
        let (pause_tx, mut paused) = watch::channel(true);
        let (_cancel_tx, mut cancellation) = watch::channel(false);
        let waiter =
            tokio::spawn(async move { wait_for_resume(&mut paused, &mut cancellation).await });

        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!waiter.is_finished());
        pause_tx.send(false).unwrap();
        assert!(waiter.await.unwrap().is_ok());
    }

    #[test]
    fn validates_sha256_cli_digests_and_normalizes_case() {
        let digest = "A".repeat(64);
        assert_eq!(validate_sha256_argument(&digest).unwrap(), "a".repeat(64));
        assert!(validate_sha256_argument("abc").is_err());
        assert!(validate_sha256_argument(&"g".repeat(64)).is_err());
    }

    #[test]
    fn parses_expected_sha256_for_single_url_and_rejects_queue_mode() {
        let digest = "A".repeat(64);
        let args = Args::try_parse_from([
            "krb-downloader",
            "https://example.test/file.zip",
            "--expected-sha256",
            &digest,
        ])
        .unwrap();
        assert_eq!(args.expected_sha256, Some("a".repeat(64)));

        let queue_args = Args::try_parse_from([
            "krb-downloader",
            "--queue-file",
            "downloads.txt",
            "--expected-sha256",
            &digest,
        ]);
        assert!(queue_args.is_err());
    }

    #[tokio::test]
    async fn sha256_mismatch_discards_temporary_file_and_resume_sidecar() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temporary = std::env::temp_dir().join(format!(
            "krb-sha256-mismatch-{}-{nonce}.part",
            std::process::id()
        ));
        let sidecar = temporary.with_extension("resume.json");
        fs::write(&temporary, b"downloaded bytes").await.unwrap();
        fs::write(&sidecar, b"resume metadata").await.unwrap();

        let error = verify_sha256(&temporary, &sidecar, &"0".repeat(64))
            .await
            .unwrap_err();

        assert!(error.to_string().contains("SHA-256 mismatch"));
        assert!(!temporary.exists());
        assert!(!sidecar.exists());
    }

    #[tokio::test]
    async fn sha256_verification_accepts_matching_digest() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temporary = std::env::temp_dir().join(format!(
            "krb-sha256-match-{}-{nonce}.part",
            std::process::id()
        ));
        let sidecar = temporary.with_extension("resume.json");
        fs::write(&temporary, b"hello world").await.unwrap();

        let actual = verify_sha256(
            &temporary,
            &sidecar,
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9",
        )
        .await
        .unwrap();

        assert_eq!(
            actual,
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
        assert!(temporary.exists());
        let _ = fs::remove_file(&temporary).await;
    }

    #[tokio::test]
    async fn calculates_sha256_without_loading_the_whole_file_into_memory() {
        let path = std::env::temp_dir().join(format!(
            "krb-sha256-{}-{}.bin",
            std::process::id(),
            unix_timestamp().unwrap()
        ));
        fs::write(&path, b"hello world").await.unwrap();
        assert_eq!(
            calculate_sha256(&path).await.unwrap(),
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
        fs::remove_file(path).await.unwrap();
    }

    #[tokio::test]
    async fn cancellation_releases_a_paused_transfer_with_an_error() {
        let (_pause_tx, mut paused) = watch::channel(true);
        let (cancel_tx, mut cancellation) = watch::channel(false);
        let waiter =
            tokio::spawn(async move { wait_for_resume(&mut paused, &mut cancellation).await });

        tokio::time::sleep(Duration::from_millis(10)).await;
        cancel_tx.send(true).unwrap();
        assert!(waiter.await.unwrap().is_err());
    }

    #[tokio::test]
    async fn active_download_pause_waits_for_resume_and_honors_cancel() {
        let (pause_tx, mut pause_rx) = watch::channel(false);
        let (_cancel_tx, mut cancel_rx) = watch::channel(false);

        pause_tx.send(true).unwrap();
        let wait =
            tokio::spawn(async move { wait_for_resume(&mut pause_rx, &mut cancel_rx).await });
        tokio::task::yield_now().await;
        assert!(!wait.is_finished());

        pause_tx.send(false).unwrap();
        assert!(wait.await.unwrap().is_ok());

        let (pause_tx, mut pause_rx) = watch::channel(true);
        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        let wait =
            tokio::spawn(async move { wait_for_resume(&mut pause_rx, &mut cancel_rx).await });
        tokio::task::yield_now().await;
        cancel_tx.send(true).unwrap();
        assert!(wait.await.unwrap().is_err());
        drop(pause_tx);
    }

    #[test]
    fn bandwidth_reservations_share_one_aggregate_schedule() {
        let mut limiter = BandwidthLimiter::new(1_000).unwrap();
        let first = limiter.reserve_delay(500);
        let second = limiter.reserve_delay(500);
        assert!(first <= Duration::from_millis(500));
        assert!(second >= Duration::from_millis(500));
        assert!(BandwidthLimiter::new(0).is_err());
    }

    #[test]
    fn parses_queue_sha256_manifest_and_checks_entry_count() {
        let manifest = format!("{}\n-\n", "A".repeat(64));
        let parsed = parse_queue_sha256_manifest(&manifest, 2).unwrap();
        assert_eq!(parsed[0], Some("a".repeat(64)));
        assert_eq!(parsed[1], None);
        assert!(parse_queue_sha256_manifest("abc\n", 1).is_err());
        assert!(parse_queue_sha256_manifest("-\n", 2).is_err());
        assert!(parse_queue_sha256_manifest(&format!("{}\n", "g".repeat(64)), 1).is_err());
    }

    #[test]
    fn queue_sha256_manifest_ignores_comments_and_blank_lines_without_shifting_jobs() {
        let first = "B".repeat(64);
        let second = "C".repeat(64);
        let manifest =
            format!("# ordered checksums\\n\\n{first}\\n  # optional item\\n-\\n{second}\\n");
        let parsed = parse_queue_sha256_manifest(&manifest, 3).unwrap();
        assert_eq!(
            parsed,
            vec![
                Some(first.to_ascii_lowercase()),
                None,
                Some(second.to_ascii_lowercase())
            ]
        );
    }

    #[test]
    fn queue_sha256_manifest_reports_the_physical_line_of_invalid_digest() {
        let manifest = format!("# checksums\\n\\n{}\\nnot-a-digest\\n", "D".repeat(64));
        let error = parse_queue_sha256_manifest(&manifest, 2).unwrap_err();
        assert!(error.to_string().contains("line 4"));
    }

    #[test]
    fn parses_queue_files_and_ignores_blank_lines_and_comments() {
        let urls = parse_queue_text(
            "# downloads\n\nhttps://example.test/a.zip\n  https://example.test/b.zip  \n",
        )
        .unwrap();
        assert_eq!(
            urls,
            vec![
                "https://example.test/a.zip".to_owned(),
                "https://example.test/b.zip".to_owned()
            ]
        );
    }

    #[test]
    fn rejects_queue_urls_that_resolve_to_the_same_destination() {
        let urls = vec![
            "https://one.example.test/files/archive.zip".to_owned(),
            "https://two.example.test/other/archive.zip".to_owned(),
        ];
        assert!(validate_queue_destinations(&urls).is_err());

        let case_collision = vec![
            "https://one.example.test/files/Archive.zip".to_owned(),
            "https://two.example.test/files/archive.zip".to_owned(),
        ];
        assert!(validate_queue_destinations(&case_collision).is_err());

        let unique = vec![
            "https://one.example.test/files/one.zip".to_owned(),
            "https://two.example.test/files/two.zip".to_owned(),
        ];
        assert!(validate_queue_destinations(&unique).is_ok());
    }

    #[test]
    fn rejects_invalid_or_empty_queue_files() {
        assert!(parse_queue_text("# no jobs yet\n\n").is_err());
        assert!(parse_queue_text("https://example.test/a.zip\nftp://example.test/b.zip").is_err());
    }

    #[test]
    fn rejects_truncated_downloads_when_length_is_known() {
        assert!(validate_received_length(99, Some(100)).is_err());
        assert!(validate_received_length(101, Some(100)).is_err());
    }

    #[test]
    fn accepts_exact_or_unknown_download_lengths() {
        assert!(validate_received_length(100, Some(100)).is_ok());
        assert!(validate_received_length(100, None).is_ok());
    }

    #[test]
    fn sanitizes_untrusted_url_filenames() {
        assert_eq!(safe_filename("../../hello.zip"), "_.._hello.zip");
        assert_eq!(safe_filename(""), "download");
        assert_eq!(safe_filename("..."), "download");
        assert!(!safe_filename("folder\\evil.exe").contains('\\'));
    }

    #[test]
    fn rejects_unsupported_url_schemes() {
        assert!(validate_download_url("ftp://example.test/file.zip").is_err());
        assert!(validate_download_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn rejects_credentials_embedded_in_url() {
        assert!(validate_download_url("https://user:secret@example.test/file.zip").is_err());
    }

    #[test]
    fn history_database_is_opt_in_and_parsed() {
        let without_history =
            Args::try_parse_from(["krb-downloader", "https://example.test/file.zip"]).unwrap();
        assert!(without_history.history_db.is_none());

        let with_history = Args::try_parse_from([
            "krb-downloader",
            "https://example.test/file.zip",
            "--history-db",
            "state/history.sqlite3",
        ])
        .unwrap();
        assert_eq!(
            with_history.history_db,
            Some(PathBuf::from("state/history.sqlite3"))
        );
    }

    #[test]
    fn parses_python_data_import_without_a_download_url() {
        let args = Args::try_parse_from([
            "krb-downloader",
            "--import-python-data-dir",
            "C:/Users/test/AppData/Local/KRB DOWNLOADER",
            "--history-db",
            "state/history.sqlite3",
        ])
        .unwrap();
        assert_eq!(
            args.import_python_data_dir,
            Some(PathBuf::from("C:/Users/test/AppData/Local/KRB DOWNLOADER"))
        );
        assert!(args.url.is_none());
    }

    #[tokio::test]
    async fn history_helper_reports_missing_entries() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let database = std::env::temp_dir().join(format!(
            "krb-cli-history-missing-{}-{unique}.sqlite3",
            std::process::id()
        ));
        Storage::open(&database).unwrap();
        assert!(
            update_history(&database, 404, 0, "failed", Some(1_800_000_000))
                .await
                .is_err()
        );
        let _ = std::fs::remove_file(&database);
    }

    #[tokio::test]
    async fn failed_history_helper_records_terminal_failure() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let database = std::env::temp_dir().join(format!(
            "krb-cli-history-failure-{}-{unique}.sqlite3",
            std::process::id()
        ));
        let storage = Storage::open(&database).unwrap();
        let id = storage
            .record_download(NewDownloadRecord {
                source_url: "https://example.test/file.bin",
                destination: Path::new("file.bin"),
                total_bytes: None,
                downloaded_bytes: 0,
                status: "queued",
                finished_at: None,
            })
            .unwrap();
        drop(storage);

        mark_history_failed(Some(&database), Some(id), 0)
            .await
            .unwrap();

        let storage = Storage::open(&database).unwrap();
        let entry = storage.list_history(10).unwrap().remove(0);
        assert_eq!(entry.status, "failed");
        assert!(entry.finished_at.is_some());
        drop(storage);
        let _ = std::fs::remove_file(&database);
        let _ = std::fs::remove_file(database.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(database.with_extension("sqlite3-shm"));
    }

    #[tokio::test]
    async fn history_helper_persists_progress_and_terminal_status() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let database = std::env::temp_dir().join(format!(
            "krb-cli-history-{}-{unique}.sqlite3",
            std::process::id()
        ));
        let storage = Storage::open(&database).unwrap();
        let id = storage
            .record_download(NewDownloadRecord {
                source_url: "https://example.test/file.bin?token=do-not-store",
                destination: Path::new("file.bin"),
                total_bytes: None,
                downloaded_bytes: 0,
                status: "queued",
                finished_at: None,
            })
            .unwrap();
        drop(storage);

        set_history_total(&database, id, 20).await.unwrap();
        update_history(&database, id, 12, "downloading", None)
            .await
            .unwrap();
        update_history(&database, id, 20, "completed", Some(1_800_000_000))
            .await
            .unwrap();

        let storage = Storage::open(&database).unwrap();
        let entry = storage.list_history(10).unwrap().remove(0);
        assert_eq!(entry.downloaded_bytes, 20);
        assert_eq!(entry.status, "completed");
        assert_eq!(entry.finished_at, Some(1_800_000_000));
        assert!(!entry.source_path.contains("token"));
        drop(storage);
        let _ = std::fs::remove_file(&database);
        let _ = std::fs::remove_file(database.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(database.with_extension("sqlite3-shm"));
    }

    #[test]
    fn accepts_http_and_https_urls() {
        assert!(validate_download_url("http://example.test/file.zip").is_ok());
        assert!(validate_download_url("https://example.test/file.zip").is_ok());
    }

    #[test]
    fn derives_filename_from_url_path() {
        let args = Args::try_parse_from([
            "krb-downloader",
            "https://example.test/files/archive.zip?token=secret",
        ])
        .unwrap();
        assert_eq!(
            output_path(&args, args.url.as_deref().unwrap()).unwrap(),
            PathBuf::from("archive.zip")
        );
    }

    #[test]
    fn uses_default_name_for_root_url() {
        let args = Args::try_parse_from(["krb-downloader", "https://example.test/"]).unwrap();
        assert_eq!(
            output_path(&args, args.url.as_deref().unwrap()).unwrap(),
            PathBuf::from("download")
        );
    }

    #[test]
    fn temporary_file_is_hidden_and_sibling() {
        let path = PathBuf::from("downloads/archive.zip");
        assert_eq!(
            temporary_path(&path).unwrap(),
            PathBuf::from("downloads/.archive.zip.krb-part")
        );
    }

    #[test]
    fn weak_etag_falls_back_to_last_modified_validator() {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            ETAG,
            reqwest::header::HeaderValue::from_static("W/\"weak\""),
        );
        headers.insert(
            LAST_MODIFIED,
            reqwest::header::HeaderValue::from_static("Wed, 21 Oct 2015 07:28:00 GMT"),
        );
        let (etag, modified) = response_validator(&headers);
        assert!(etag.is_none());
        assert_eq!(modified.as_deref(), Some("Wed, 21 Oct 2015 07:28:00 GMT"));
    }

    #[test]
    fn resume_metadata_sidecar_is_separate_from_partial_data() {
        let path = PathBuf::from("downloads/.archive.zip.krb-part");
        assert_eq!(
            metadata_path(&path),
            PathBuf::from("downloads/.archive.zip.krb-resume.json")
        );
    }

    #[tokio::test]
    async fn persist_metadata_replaces_an_existing_sidecar() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "krb-downloader-metadata-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&directory).await.unwrap();
        let sidecar = directory.join("resume.json");

        let first = ResumeMetadata::new(
            "https://example.test/archive.zip",
            100,
            Some(500),
            Some(r#""v1-tag""#.to_owned()),
            None,
        )
        .unwrap();
        let second = ResumeMetadata::new(
            "https://example.test/archive.zip",
            200,
            Some(500),
            Some(r#""v1-tag""#.to_owned()),
            None,
        )
        .unwrap();

        persist_metadata(&sidecar, &first).await.unwrap();
        persist_metadata(&sidecar, &second).await.unwrap();

        let stored = fs::read_to_string(&sidecar).await.unwrap();
        let restored = ResumeMetadata::from_json(&stored).unwrap();
        assert_eq!(restored.offset, 200);

        fs::remove_dir_all(directory).await.unwrap();
    }
}
