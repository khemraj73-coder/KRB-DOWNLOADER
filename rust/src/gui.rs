//! Lightweight native desktop front end for the Rust downloader CLI.
//!
//! The GUI delegates transfers to the same CLI engine and supports one
//! foreground transfer or batch queue at a time. Cancellation is cooperative
//! through a per-run signal file so the engine can preserve resume checkpoints.
//! Pause/resume suspends active HTTP stream reads and stops new queue admissions;
//! saved jobs can be restored, reordered, or removed before they are resumed.

use eframe::egui;
use std::{
    collections::{HashMap, VecDeque},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

use crate::{
    queue_persistence::{
        PersistedDownloadJob, clear_restorable_queue, restore_restorable_queue,
        save_restorable_queue,
    },
    settings::{AppSettings, UiLanguage, UiTheme},
    storage::{DownloadHistoryEntry, Storage},
};

enum UiEvent {
    Log(String),
    Progress { received: u64, total: Option<u64> },
    Finished(String),
    MediaProgress(String),
    MediaFinished(String),
}

fn localized(
    language: UiLanguage,
    english: &'static str,
    nepali: &'static str,
    hindi: &'static str,
) -> &'static str {
    match language {
        UiLanguage::English => english,
        UiLanguage::Nepali => nepali,
        UiLanguage::Hindi => hindi,
    }
}

#[cfg(windows)]
fn choose_download_directory() -> Option<PathBuf> {
    use std::ffi::c_void;
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{
            BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
            SHGetPathFromIDListW,
        },
    };

    let title: Vec<u16> = "Select download folder"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mut display_name = [0u16; 260];
    let info = BROWSEINFOW {
        hwndOwner: std::ptr::null_mut(),
        pidlRoot: std::ptr::null_mut(),
        pszDisplayName: display_name.as_mut_ptr(),
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        lpfn: None,
        lParam: 0,
        iImage: 0,
    };

    let item = unsafe { SHBrowseForFolderW(&info) };
    if item.is_null() {
        return None;
    }

    let mut path = [0u16; 32_768];
    let found = unsafe { SHGetPathFromIDListW(item, path.as_mut_ptr()) };
    unsafe { CoTaskMemFree(item as *const c_void) };
    if found == 0 {
        return None;
    }

    let length = path
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(path.len());
    (length > 0).then(|| PathBuf::from(String::from_utf16_lossy(&path[..length])))
}

fn validate_expected_sha256(value: &str) -> Result<Option<String>, &'static str> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Enter a valid 64-character SHA-256 hexadecimal digest.");
    }
    Ok(Some(value.to_ascii_lowercase()))
}

fn parse_progress_line(line: &str) -> Option<(u64, Option<u64>)> {
    let value = line.trim().strip_prefix("Downloaded ")?;
    let value = value.split(" bytes").next()?;
    let (received, total) = match value.split_once('/') {
        Some((received, total)) => (received.parse().ok()?, Some(total.parse().ok()?)),
        None => (value.parse().ok()?, None),
    };
    Some((received, total))
}

fn format_bytes_per_second(value: f64) -> String {
    let units = ["B/s", "KB/s", "MB/s", "GB/s"];
    let mut amount = value.max(0.0);
    let mut unit = 0;
    while amount >= 1024.0 && unit < units.len() - 1 {
        amount /= 1024.0;
        unit += 1;
    }
    format!("{amount:.1} {}", units[unit])
}

fn format_eta(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let remaining = seconds % 60;
    if hours > 0 {
        format!("{hours}h {minutes}m {remaining}s")
    } else if minutes > 0 {
        format!("{minutes}m {remaining}s")
    } else {
        format!("{remaining}s")
    }
}

fn portable_history_db_path(executable: &Path) -> Option<PathBuf> {
    let directory = executable.parent()?;
    directory.join("portable.flag").is_file().then(|| {
        directory
            .join("data")
            .join(".krb-downloader")
            .join("history.sqlite3")
    })
}

fn default_history_db_path() -> PathBuf {
    if let Some(path) = std::env::current_exe()
        .ok()
        .and_then(|executable| portable_history_db_path(&executable))
    {
        return path;
    }

    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        base.join("KRB DOWNLOADER")
            .join(".krb-downloader")
            .join("history.sqlite3")
    }
    #[cfg(not(windows))]
    {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(".krb-downloader")
            .join("history.sqlite3")
    }
}

pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 680.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "KRB DOWNLOADER",
        options,
        Box::new(|_creation_context| Ok(Box::new(DownloaderApp::default()))),
    )
}

struct DownloaderApp {
    url: String,
    output: String,
    media_input: String,
    media_output: String,
    media_running: bool,
    media_status: String,
    expected_sha256: String,
    custom_headers: String,
    proxy_url: String,
    download_directory: String,
    show_onboarding: bool,
    history_db: PathBuf,
    running: bool,
    max_concurrent: u8,
    retry_attempts: u8,
    bandwidth_limit_kib: u64,
    theme: UiTheme,
    language: UiLanguage,
    page: usize,
    confirm_clear_history: bool,
    cancel_file: Option<PathBuf>,
    cancel_requested: bool,
    pause_file: Option<PathBuf>,
    pause_requested: bool,
    queue_mode: bool,
    progress_received: u64,
    progress_total: Option<u64>,
    speed_bytes_per_sec: f64,
    eta_seconds: Option<u64>,
    last_progress_sample: Option<(Instant, u64)>,
    queue_baseline_id: i64,
    queue_total_items: usize,
    queue_started_items: usize,
    queue_completed_items: usize,
    queue_failed_items: usize,
    queue_cancelled_items: usize,
    queue_received_bytes: u64,
    queue_total_bytes: u64,
    queue_known_total_items: usize,
    queue_entries: Vec<DownloadHistoryEntry>,
    queue_speed_bytes_per_sec: f64,
    queue_eta_seconds: Option<u64>,
    queue_last_sample: Option<(Instant, u64)>,
    queue_last_refresh: Option<Instant>,
    status: String,
    logs: VecDeque<String>,
    history: Vec<DownloadHistoryEntry>,
    saved_queue: Vec<PersistedDownloadJob>,
    sender: Sender<UiEvent>,
    receiver: Receiver<UiEvent>,
}

impl Default for DownloaderApp {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        let history_db = default_history_db_path();
        let settings = Storage::open(&history_db)
            .and_then(|storage| AppSettings::load(&storage))
            .unwrap_or_default();
        let mut app = Self {
            url: String::new(),
            output: String::new(),
            media_input: String::new(),
            media_output: String::new(),
            media_running: false,
            media_status: "FFmpeg not checked yet".to_owned(),
            expected_sha256: String::new(),
            custom_headers: String::new(),
            proxy_url: String::new(),
            download_directory: settings.download_directory.clone(),
            show_onboarding: !settings.onboarding_completed,
            history_db,
            running: false,
            max_concurrent: settings.max_concurrent_downloads,
            retry_attempts: settings.retry_attempts,
            bandwidth_limit_kib: settings.max_bandwidth_bytes_per_second.unwrap_or(0) / 1024,
            theme: settings.theme,
            language: settings.language,
            page: 0,
            confirm_clear_history: false,
            cancel_file: None,
            cancel_requested: false,
            pause_file: None,
            pause_requested: false,
            queue_mode: false,
            progress_received: 0,
            progress_total: None,
            speed_bytes_per_sec: 0.0,
            eta_seconds: None,
            last_progress_sample: None,
            queue_baseline_id: 0,
            queue_total_items: 0,
            queue_started_items: 0,
            queue_completed_items: 0,
            queue_failed_items: 0,
            queue_cancelled_items: 0,
            queue_received_bytes: 0,
            queue_total_bytes: 0,
            queue_known_total_items: 0,
            queue_entries: Vec::new(),
            queue_speed_bytes_per_sec: 0.0,
            queue_eta_seconds: None,
            queue_last_sample: None,
            queue_last_refresh: None,
            status: "Ready".to_owned(),
            logs: VecDeque::new(),
            history: Vec::new(),
            saved_queue: Vec::new(),
            sender,
            receiver,
        };
        app.refresh_history();
        app.refresh_saved_queue();
        app
    }
}

impl DownloaderApp {
    fn persist_preferences(&mut self) {
        match Storage::open(&self.history_db).and_then(|storage| {
            let mut settings = AppSettings::load(&storage)?;
            settings.max_concurrent_downloads = self.max_concurrent;
            settings.retry_attempts = self.retry_attempts;
            settings.max_bandwidth_bytes_per_second = if self.bandwidth_limit_kib == 0 {
                None
            } else {
                Some(self.bandwidth_limit_kib.saturating_mul(1024))
            };
            settings.download_directory = self.download_directory.trim().to_owned();
            settings.onboarding_completed = !self.show_onboarding;
            settings.theme = self.theme;
            settings.language = self.language;
            settings.save(&storage)
        }) {
            Ok(()) => {}
            Err(error) => self.status = format!("Could not save preferences: {error:#}"),
        }
    }

    fn refresh_history(&mut self) {
        match Storage::open(&self.history_db).and_then(|storage| storage.list_history(30)) {
            Ok(entries) => self.history = entries,
            Err(error) => {
                self.status = format!("History unavailable: {error:#}");
            }
        }
    }

    fn refresh_saved_queue(&mut self) {
        match Storage::open(&self.history_db).and_then(|storage| restore_restorable_queue(&storage))
        {
            Ok(Some((_queue, jobs))) => self.saved_queue = jobs,
            Ok(None) => self.saved_queue.clear(),
            Err(error) => {
                self.status = format!("Saved queue unavailable: {error:#}");
                self.saved_queue.clear();
            }
        }
    }

    fn persist_queue_order(
        queue: &crate::queue::DownloadQueue,
        jobs: &[PersistedDownloadJob],
        storage: &Storage,
    ) -> anyhow::Result<()> {
        let by_id: HashMap<&str, &PersistedDownloadJob> =
            jobs.iter().map(|job| (job.id.as_str(), job)).collect();
        let ordered: Vec<PersistedDownloadJob> = queue
            .items()
            .iter()
            .filter_map(|item| by_id.get(item.id.as_str()).map(|job| (*job).clone()))
            .collect();
        save_restorable_queue(queue, &ordered, storage)
    }

    fn move_saved_job(&mut self, id: &str, direction: isize) {
        let result = (|| -> anyhow::Result<()> {
            let storage = Storage::open(&self.history_db)?;
            let (mut queue, jobs) = restore_restorable_queue(&storage)?
                .ok_or_else(|| anyhow::anyhow!("No saved queue is available"))?;
            let index = queue
                .items()
                .iter()
                .position(|item| item.id == id)
                .ok_or_else(|| anyhow::anyhow!("Saved queue item no longer exists"))?;
            let target = (index as isize + direction)
                .clamp(0, queue.items().len().saturating_sub(1) as isize)
                as usize;
            queue.move_queued(id, target)?;
            Self::persist_queue_order(&queue, &jobs, &storage)
        })();
        match result {
            Ok(()) => self.status = "Saved queue order updated.".to_owned(),
            Err(error) => self.status = format!("Could not reorder saved queue: {error:#}"),
        }
        self.refresh_saved_queue();
    }

    fn remove_saved_job(&mut self, id: &str) {
        let result = (|| -> anyhow::Result<()> {
            let storage = Storage::open(&self.history_db)?;
            let (mut queue, jobs) = restore_restorable_queue(&storage)?
                .ok_or_else(|| anyhow::anyhow!("No saved queue is available"))?;
            queue.remove_queued(id)?;
            let retained: Vec<PersistedDownloadJob> =
                jobs.into_iter().filter(|job| job.id != id).collect();
            if queue.items().is_empty() {
                clear_restorable_queue(&storage)
            } else {
                save_restorable_queue(&queue, &retained, &storage)
            }
        })();
        match result {
            Ok(()) => self.status = "Saved queue item removed.".to_owned(),
            Err(error) => self.status = format!("Could not remove saved queue item: {error:#}"),
        }
        self.refresh_saved_queue();
    }

    fn push_log(&mut self, message: String) {
        self.logs.push_back(message);
        while self.logs.len() > 300 {
            self.logs.pop_front();
        }
    }

    fn start_download(&mut self) {
        let urls: Vec<String> = self
            .url
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_owned)
            .collect();
        let resume_saved = urls.is_empty() && !self.saved_queue.is_empty();
        if urls.is_empty() && !resume_saved {
            self.status = "Enter URLs or restore a saved queue.".to_owned();
            return;
        }
        if !self.expected_sha256.trim().is_empty() && (resume_saved || urls.len() != 1) {
            self.status = "SHA-256 verification is available for one new download only.".to_owned();
            return;
        }
        let expected_sha256 = match validate_expected_sha256(&self.expected_sha256) {
            Ok(value) => value.unwrap_or_default(),
            Err(message) => {
                self.status = message.to_owned();
                return;
            }
        };
        let custom_headers: Vec<String> = self
            .custom_headers
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        if custom_headers.iter().any(|header| !header.contains(':')) {
            self.status = "Each custom header must use the format Name: Value.".to_owned();
            return;
        }
        let proxy_url = self.proxy_url.trim().to_owned();
        let download_directory = self.download_directory.trim().to_owned();
        if !download_directory.is_empty() {
            let directory = PathBuf::from(&download_directory);
            if !directory.is_absolute() {
                self.status = "Enter an absolute download folder path.".to_owned();
                return;
            }
            if let Err(error) = std::fs::create_dir_all(&directory) {
                self.status = format!("Could not create download directory: {error}");
                return;
            }
            if !directory.is_dir() {
                self.status = "Download directory path is not a directory.".to_owned();
                return;
            }
        }
        if !resume_saved && urls.len() > 1 && !self.output.trim().is_empty() {
            self.status = "A shared output filename cannot be used for a queue.".to_owned();
            return;
        }
        if self.running || self.media_running {
            self.status = "Another download or media task is already running.".to_owned();
            return;
        }

        let executable = match std::env::current_exe() {
            Ok(path) => path,
            Err(error) => {
                self.status = format!("Could not locate downloader executable: {error}");
                return;
            }
        };
        let database = self.history_db.clone();
        let cancel_file = database
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join(format!("cancel-{}.signal", std::process::id()));
        let _ = std::fs::remove_file(&cancel_file);
        self.cancel_file = Some(cancel_file.clone());
        self.cancel_requested = false;
        let pause_file = database
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join(format!("pause-{}.signal", std::process::id()));
        let _ = std::fs::remove_file(&pause_file);
        self.pause_file = Some(pause_file.clone());
        self.pause_requested = false;
        self.queue_mode = resume_saved || urls.len() > 1;
        self.queue_baseline_id = Storage::open(&self.history_db)
            .and_then(|storage| storage.list_history(10_000))
            .map(|entries| entries.iter().map(|entry| entry.id).max().unwrap_or(0))
            .unwrap_or(0);
        self.queue_total_items = if resume_saved {
            self.saved_queue.len()
        } else if self.queue_mode {
            urls.len()
        } else {
            0
        };
        self.queue_started_items = 0;
        self.queue_completed_items = 0;
        self.queue_failed_items = 0;
        self.queue_cancelled_items = 0;
        self.queue_received_bytes = 0;
        self.queue_total_bytes = 0;
        self.queue_known_total_items = 0;
        self.queue_entries.clear();
        self.queue_speed_bytes_per_sec = 0.0;
        self.queue_eta_seconds = None;
        self.queue_last_sample = None;
        self.queue_last_refresh = None;
        let output = self.output.trim().to_owned();
        let max_concurrent = self.max_concurrent;
        let sender = self.sender.clone();

        self.running = true;
        self.progress_received = 0;
        self.progress_total = None;
        self.speed_bytes_per_sec = 0.0;
        self.eta_seconds = None;
        self.last_progress_sample = None;
        self.status = "Starting download…".to_owned();
        let item_count = if resume_saved {
            self.saved_queue.len()
        } else {
            urls.len()
        };
        self.push_log(format!("Starting {} download item(s).", item_count));

        thread::spawn(move || {
            let mut command = Command::new(executable);
            command
                .arg("--history-db")
                .arg(&database)
                .env("KRB_DOWNLOADER_CANCEL_FILE", &cancel_file)
                .env("KRB_DOWNLOADER_PAUSE_FILE", &pause_file)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            for header in &custom_headers {
                command.arg("--header").arg(header);
            }
            if !proxy_url.is_empty() {
                command.arg("--proxy").arg(&proxy_url);
            }
            if !download_directory.is_empty() {
                command.env("KRB_DOWNLOADER_DOWNLOAD_DIR", &download_directory);
            }
            if resume_saved {
                command.arg("--resume-queue");
            } else if urls.len() == 1 {
                command.arg(&urls[0]);
                if !expected_sha256.is_empty() {
                    command.arg("--expected-sha256").arg(&expected_sha256);
                }
                if !output.is_empty() {
                    command.arg("--output").arg(output);
                }
            } else {
                let queue_file = database
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new("."))
                    .join("queue.txt");
                if let Some(parent) = queue_file.parent() {
                    if let Err(error) = std::fs::create_dir_all(parent) {
                        let _ = sender.send(UiEvent::Finished(format!(
                            "Could not create queue directory: {error}"
                        )));
                        return;
                    }
                }
                if let Err(error) = std::fs::write(&queue_file, urls.join("\n")) {
                    let _ = sender.send(UiEvent::Finished(format!(
                        "Could not save queue file: {error}"
                    )));
                    return;
                }
                command
                    .arg("--queue-file")
                    .arg(queue_file)
                    .arg("--max-concurrent")
                    .arg(max_concurrent.to_string());
            }

            let mut child = match command.spawn() {
                Ok(child) => child,
                Err(error) => {
                    let _ = sender.send(UiEvent::Finished(format!(
                        "Could not start downloader process: {error}"
                    )));
                    return;
                }
            };

            let stdout = child.stdout.take();
            let stderr = child.stderr.take();
            let stdout_sender = sender.clone();
            let stdout_reader = thread::spawn(move || {
                if let Some(stdout) = stdout {
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        let _ = stdout_sender.send(UiEvent::Log(line));
                    }
                }
            });
            let stderr_sender = sender.clone();
            let stderr_reader = thread::spawn(move || {
                if let Some(mut stderr) = stderr {
                    let mut buffer = [0_u8; 2048];
                    let mut pending = String::new();
                    loop {
                        let count = match stderr.read(&mut buffer) {
                            Ok(0) | Err(_) => break,
                            Ok(count) => count,
                        };
                        pending.push_str(&String::from_utf8_lossy(&buffer[..count]));
                        while let Some(index) = pending.find(['\r', '\n']) {
                            let line: String = pending.drain(..index).collect();
                            let delimiter = pending.chars().next();
                            if delimiter.is_some() {
                                pending.remove(0);
                            }
                            if let Some((received, total)) = parse_progress_line(&line) {
                                let _ = stderr_sender.send(UiEvent::Progress { received, total });
                            } else if !line.trim().is_empty() {
                                let _ = stderr_sender.send(UiEvent::Log(line));
                            }
                        }
                    }
                    if !pending.trim().is_empty() {
                        if let Some((received, total)) = parse_progress_line(&pending) {
                            let _ = stderr_sender.send(UiEvent::Progress { received, total });
                        } else {
                            let _ = stderr_sender.send(UiEvent::Log(pending));
                        }
                    }
                }
            });

            let result = child.wait();
            let was_cancelled = cancel_file.exists();
            let _ = std::fs::remove_file(&cancel_file);
            let _ = std::fs::remove_file(&pause_file);
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            let message = match result {
                Ok(status) if status.success() => "Download completed.".to_owned(),
                Ok(_) if was_cancelled => {
                    "Download cancelled safely; resumable partial data was preserved.".to_owned()
                }
                Ok(status) => format!("Download process exited with {status}."),
                Err(error) => format!("Could not wait for download process: {error}"),
            };
            let _ = sender.send(UiEvent::Finished(message));
        });
    }

    fn start_media_conversion(&mut self) {
        if self.media_running || self.running {
            self.media_status = "Wait for the active task to finish.".to_owned();
            return;
        }
        let input = PathBuf::from(self.media_input.trim());
        let output = PathBuf::from(self.media_output.trim());
        if input.as_os_str().is_empty() || output.as_os_str().is_empty() {
            self.media_status = "Select both an input and output file.".to_owned();
            return;
        }
        let sender = self.sender.clone();
        self.media_running = true;
        self.media_status = "Starting FFmpeg…".to_owned();
        thread::spawn(move || {
            let result = (|| -> anyhow::Result<()> {
                let installation = crate::ffmpeg::discover_ffmpeg()?;
                let options = crate::ffmpeg::ConvertOptions {
                    input,
                    output,
                    video_codec: "mpeg4".to_owned(),
                    audio_codec: "aac".to_owned(),
                    ..Default::default()
                };
                crate::ffmpeg::convert_media(&installation, &options, |record| {
                    if record.starts_with("out_time=") || record == "progress=end" {
                        let _ = sender.send(UiEvent::MediaProgress(record.to_owned()));
                    }
                })?;
                Ok(())
            })();
            let message = match result {
                Ok(()) => "Media conversion completed successfully.".to_owned(),
                Err(error) => format!("Media conversion failed: {error:#}"),
            };
            let _ = sender.send(UiEvent::MediaFinished(message));
        });
    }

    fn show_media_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(localized(
            self.language,
            "Media tools",
            "मिडिया उपकरण",
            "मीडिया टूल्स",
        ));
        ui.label(localized(
            self.language,
            "Convert or remux local media using FFmpeg. Processing runs in the background.",
            "FFmpeg प्रयोग गरेर स्थानीय मिडिया रूपान्तरण वा Remux गर्नुहोस्।",
            "FFmpeg से स्थानीय मीडिया कन्वर्ट या Remux करें।",
        ));
        ui.add_space(10.0);
        ui.group(|ui| {
            ui.label("Input file");
            ui.text_edit_singleline(&mut self.media_input);
            ui.label("Output file");
            ui.text_edit_singleline(&mut self.media_output);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.media_running && !self.running,
                        egui::Button::new("Convert to MP4 (MPEG-4 + AAC)"),
                    )
                    .clicked()
                {
                    self.start_media_conversion();
                }
                if ui.button("Check FFmpeg").clicked() {
                    self.media_status = match crate::ffmpeg::discover_ffmpeg() {
                        Ok(found) => format!("{} · {}", found.version, found.executable.display()),
                        Err(error) => format!("FFmpeg unavailable: {error:#}"),
                    };
                }
            });
        });
        ui.add_space(8.0);
        ui.label(&self.media_status);
        if self.media_running {
            ui.spinner();
        }
        ui.weak("The installer bundles FFmpeg. For portable builds, place ffmpeg.exe and its required DLLs in tools/ffmpeg/bin, or add FFmpeg to PATH / set KRB_FFMPEG_PATH.");
        ui.weak("This first GUI integration uses MPEG-4 Part 2 + AAC for compatibility with the bundled LGPL build. Advanced codec controls and cancellation are still pending.");
    }

    fn show_settings_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(localized(self.language, "Settings", "सेटिङहरू", "सेटिंग्स"));
        ui.label(localized(
            self.language,
            "Changes are saved automatically on this device.",
            "परिवर्तनहरू यस उपकरणमा स्वतः सुरक्षित हुन्छन्।",
            "बदलाव इस डिवाइस पर अपने-आप सहेजे जाते हैं।",
        ));
        ui.add_space(10.0);
        ui.group(|ui| {
            ui.heading(localized(
                self.language,
                "General & downloads",
                "सामान्य तथा डाउनलोड",
                "सामान्य और डाउनलोड",
            ));
            ui.horizontal(|ui| {
                ui.label(localized(
                    self.language,
                    "Maximum concurrent downloads",
                    "एकैपटक हुने डाउनलोड",
                    "एक साथ डाउनलोड",
                ));
                if ui
                    .add(egui::Slider::new(&mut self.max_concurrent, 1..=16).text("workers"))
                    .changed()
                {
                    self.persist_preferences();
                }
            });
            ui.label(localized(
                self.language,
                "Higher worker counts may use more network bandwidth and system resources.",
                "धेरै Workers प्रयोग गर्दा नेटवर्क र प्रणालीका स्रोत बढी प्रयोग हुन सक्छन्।",
                "अधिक Workers से नेटवर्क और सिस्टम संसाधन अधिक उपयोग हो सकते हैं।",
            ));
            ui.horizontal(|ui| {
                ui.label(localized(self.language, "Retry attempts", "पुनः प्रयास", "पुनः प्रयास"));
                if ui.add(egui::Slider::new(&mut self.retry_attempts, 1..=5).text("attempts")).changed() {
                    self.persist_preferences();
                }
            });
            ui.horizontal(|ui| {
                ui.label(localized(self.language, "Global speed limit (KiB/s; 0 = unlimited)", "विश्वव्यापी गति सीमा (KiB/s; ० = असीमित)", "वैश्विक गति सीमा (KiB/s; ० = असीमित)"));
                if ui.add(egui::DragValue::new(&mut self.bandwidth_limit_kib).range(0..=1_048_576).speed(64)).changed() {
                    self.persist_preferences();
                }
            });
            ui.label(localized(self.language, "The limit is shared by the active download workers.", "यो सीमा सक्रिय डाउनलोड कार्यकर्ताहरूमा साझा हुन्छ।", "यह सीमा सक्रिय डाउनलोड वर्करों के बीच साझा होती है।"));
            ui.add_space(6.0);
            ui.label(localized(self.language, "Default download folder (leave empty for current folder)", "पूर्वनिर्धारित डाउनलोड फोल्डर (खाली छोडे हालको फोल्डर)", "डिफ़ॉल्ट डाउनलोड फ़ोल्डर (खाली छोड़ने पर वर्तमान फ़ोल्डर)"));
            if ui.add_enabled(!self.running, egui::TextEdit::singleline(&mut self.download_directory).hint_text("C:/Users/Name/Downloads")).changed() {
                self.persist_preferences();
            }
            #[cfg(windows)]
            if ui.add_enabled(!self.running, egui::Button::new(localized(
                self.language,
                "Browse…",
                "फोल्डर छान्नुहोस्…",
                "फ़ोल्डर चुनें…",
            ))).clicked() {
                if let Some(directory) = choose_download_directory() {
                    self.download_directory = directory.to_string_lossy().into_owned();
                    self.persist_preferences();
                }
            }
            ui.label(localized(self.language, "Enter a full folder path. The folder is created automatically when a download starts.", "पूरा फोल्डर पथ लेख्नुहोस्। डाउनलोड सुरु हुँदा फोल्डर आफैँ बनाइन्छ।", "पूरा फ़ोल्डर पथ दर्ज करें। डाउनलोड शुरू होने पर फ़ोल्डर अपने-आप बनाया जाएगा।"));
        });
        ui.add_space(8.0);
        ui.group(|ui| {
            ui.heading(localized(self.language, "Appearance", "रूपरङ", "दिखावट"));
            let previous = self.theme;
            egui::ComboBox::from_id_salt("settings-theme-selector")
                .selected_text(match self.theme {
                    UiTheme::Light => "Light",
                    UiTheme::Dark => "Dark",
                    UiTheme::System => "System",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.theme, UiTheme::System, "System");
                    ui.selectable_value(&mut self.theme, UiTheme::Light, "Light");
                    ui.selectable_value(&mut self.theme, UiTheme::Dark, "Dark");
                });
            if self.theme != previous {
                self.persist_preferences();
            }
        });
        ui.add_space(8.0);
        ui.group(|ui| {
            ui.heading(localized(self.language, "Language", "भाषा", "भाषा"));
            let previous = self.language;
            egui::ComboBox::from_id_salt("settings-language-selector")
                .selected_text(match self.language {
                    UiLanguage::English => "English",
                    UiLanguage::Nepali => "नेपाली",
                    UiLanguage::Hindi => "हिन्दी",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.language, UiLanguage::English, "English");
                    ui.selectable_value(&mut self.language, UiLanguage::Nepali, "नेपाली");
                    ui.selectable_value(&mut self.language, UiLanguage::Hindi, "हिन्दी");
                });
            if self.language != previous {
                self.persist_preferences();
            }
            ui.label(localized(
                self.language,
                "Some screens and messages are still being translated.",
                "केही स्क्रिन र सन्देशहरूको अनुवाद अझै पूरा हुँदैछ।",
                "कुछ स्क्रीन और संदेशों का अनुवाद अभी पूरा होना बाकी है।",
            ));
        });
        ui.add_space(8.0);
        ui.group(|ui| {
            ui.heading(localized(self.language, "History & storage", "इतिहास तथा भण्डारण", "इतिहास और स्टोरेज"));
            ui.label(localized(self.language, "Download history database", "डाउनलोड इतिहास डाटाबेस", "डाउनलोड इतिहास डेटाबेस"));
            ui.monospace(self.history_db.display().to_string());
            ui.label(localized(self.language, "History is stored locally. Queue URLs containing credentials or query secrets are not persisted.", "इतिहास उपकरणमै सुरक्षित हुन्छ। गोप्य विवरण भएका URL सुरक्षित सूचीमा राखिँदैनन्।", "इतिहास स्थानीय रूप से सहेजा जाता है। गोपनीय जानकारी वाले URL सहेजी गई कतार में नहीं रखे जाते।"));
        });
        ui.add_space(8.0);
        ui.group(|ui| {
            ui.heading(localized(self.language, "About", "एपबारे", "ऐप के बारे में"));
            ui.label("KRB DOWNLOADER · Rust 2.0.0-alpha.1");
            ui.label(localized(
                self.language,
                "A preview release. Some advanced features are not available yet.",
                "यो पूर्वावलोकन संस्करण हो। केही उन्नत सुविधाहरू अझै उपलब्ध छैनन्।",
                "यह पूर्वावलोकन संस्करण है। कुछ उन्नत सुविधाएँ अभी उपलब्ध नहीं हैं।",
            ));
        });
        ui.add_space(10.0);
        if ui
            .button(localized(
                self.language,
                "Reset supported settings to defaults",
                "समर्थित सेटिङहरू पूर्वनिर्धारितमा फर्काउनुहोस्",
                "समर्थित सेटिंग्स डिफ़ॉल्ट पर रीसेट करें",
            ))
            .clicked()
        {
            let defaults = AppSettings::default();
            self.max_concurrent = defaults.max_concurrent_downloads;
            self.retry_attempts = defaults.retry_attempts;
            self.bandwidth_limit_kib = 0;
            self.download_directory.clear();
            self.show_onboarding = false;
            self.theme = defaults.theme;
            self.language = defaults.language;
            self.persist_preferences();
            self.status = "Supported settings reset to defaults.".to_owned();
        }
    }

    fn show_queue_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(localized(
            self.language,
            "Download queue",
            "डाउनलोड सूची",
            "डाउनलोड कतार",
        ));
        ui.label(format!(
            "{} item(s) saved for restart-safe recovery",
            self.saved_queue.len()
        ));
        if self.saved_queue.is_empty() {
            ui.weak(localized(
                self.language,
                "No saved queue items. Add multiple URLs on Home to create a queue.",
                "सुरक्षित सूची खाली छ। गृहपृष्ठमा धेरै URL राखेर सूची बनाउनुहोस्।",
                "कोई सहेजी गई कतार नहीं है। होम पर कई URL जोड़ें।",
            ));
        }
        let jobs = self.saved_queue.clone();
        for (index, job) in jobs.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("{}. {}", index + 1, job.destination));
                ui.small(&job.source_url);
                if ui
                    .add_enabled(!self.running && index > 0, egui::Button::new("↑"))
                    .clicked()
                {
                    self.move_saved_job(&job.id, -1);
                }
                if ui
                    .add_enabled(
                        !self.running && index + 1 < jobs.len(),
                        egui::Button::new("↓"),
                    )
                    .clicked()
                {
                    self.move_saved_job(&job.id, 1);
                }
                if ui
                    .add_enabled(
                        !self.running,
                        egui::Button::new(localized(self.language, "Remove", "हटाउनुहोस्", "हटाएँ")),
                    )
                    .clicked()
                {
                    self.remove_saved_job(&job.id);
                }
            });
        }
        ui.add_space(8.0);
        if ui
            .add_enabled(
                !self.running && !self.saved_queue.is_empty(),
                egui::Button::new(localized(
                    self.language,
                    "Resume saved queue",
                    "सुरक्षित सूची पुनः सुरु गर्नुहोस्",
                    "सहेजी कतार फिर शुरू करें",
                )),
            )
            .clicked()
        {
            self.url.clear();
            self.output.clear();
            self.start_download();
        }
    }

    fn show_downloads_page(&mut self, ui: &mut egui::Ui) {
        ui.heading(localized(
            self.language,
            "Downloads",
            "डाउनलोडहरू",
            "डाउनलोड",
        ));
        ui.horizontal(|ui| {
            ui.label(localized(
                self.language,
                "Current task",
                "हालको कार्य",
                "वर्तमान कार्य",
            ));
            ui.colored_label(
                if self.running {
                    egui::Color32::from_rgb(225, 170, 60)
                } else {
                    egui::Color32::from_rgb(80, 180, 120)
                },
                if self.running { "RUNNING" } else { "IDLE" },
            );
        });
        ui.label(&self.status);
        if let Some(total) = self.progress_total.filter(|total| *total > 0) {
            let fraction = (self.progress_received as f64 / total as f64).clamp(0.0, 1.0) as f32;
            ui.add(
                egui::ProgressBar::new(fraction)
                    .show_percentage()
                    .text(format!("{} / {} bytes", self.progress_received, total)),
            );
        } else if self.running || self.progress_received > 0 {
            ui.label(format!("Downloaded {} bytes", self.progress_received));
        }
        if self.running || self.progress_received > 0 {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "Speed: {}",
                    format_bytes_per_second(self.speed_bytes_per_sec)
                ));
                ui.separator();
                ui.label(format!(
                    "ETA: {}",
                    self.eta_seconds
                        .map(format_eta)
                        .unwrap_or_else(|| "Calculating…".to_owned())
                ));
            });
        }
        self.show_queue_metrics(ui);
        ui.separator();
        ui.heading(localized(
            self.language,
            "Transfer activity",
            "डाउनलोड गतिविधि",
            "डाउनलोड गतिविधि",
        ));
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.logs.is_empty() {
                ui.weak(localized(
                    self.language,
                    "No transfer activity yet.",
                    "अहिलेसम्म डाउनलोड गतिविधि छैन।",
                    "अभी तक कोई डाउनलोड गतिविधि नहीं है।",
                ));
            }
            for line in &self.logs {
                ui.monospace(line);
            }
        });
    }

    fn show_history_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(localized(
                self.language,
                "Download history",
                "डाउनलोड इतिहास",
                "डाउनलोड इतिहास",
            ));
            if ui
                .button(localized(self.language, "Refresh", "ताजा गर्नुहोस्", "रीफ़्रेश"))
                .clicked()
            {
                self.refresh_history();
            }
            if !self.confirm_clear_history
                && ui
                    .button(localized(
                        self.language,
                        "Clear history…",
                        "इतिहास मेटाउनुहोस्…",
                        "इतिहास मिटाएँ…",
                    ))
                    .clicked()
            {
                self.confirm_clear_history = true;
            }
        });
        if self.confirm_clear_history {
            ui.horizontal(|ui| {
                if ui
                    .button(localized(
                        self.language,
                        "Confirm clear",
                        "मेटाउने पुष्टि गर्नुहोस्",
                        "मिटाने की पुष्टि करें",
                    ))
                    .clicked()
                {
                    match Storage::open(&self.history_db)
                        .and_then(|storage| storage.clear_history())
                    {
                        Ok(_) => {
                            self.history.clear();
                            self.status = "Download history cleared.".to_owned();
                        }
                        Err(error) => self.status = format!("Could not clear history: {error:#}"),
                    }
                    self.confirm_clear_history = false;
                }
                if ui
                    .button(localized(
                        self.language,
                        "Keep history",
                        "इतिहास राख्नुहोस्",
                        "इतिहास रखें",
                    ))
                    .clicked()
                {
                    self.confirm_clear_history = false;
                }
            });
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.history.is_empty() {
                ui.weak(localized(
                    self.language,
                    "No saved download history yet.",
                    "अहिलेसम्म डाउनलोड इतिहास छैन।",
                    "अभी तक डाउनलोड इतिहास नहीं है।",
                ));
            }
            for entry in &self.history {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.strong(&entry.destination);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(&entry.status);
                        });
                    });
                    ui.small(format!(
                        "{}{} · {} / {} bytes",
                        entry.source_origin,
                        entry.source_path,
                        entry.downloaded_bytes,
                        entry
                            .total_bytes
                            .map_or_else(|| "?".to_owned(), |v| v.to_string())
                    ));
                });
            }
        });
    }

    fn show_statistics_page(&self, ui: &mut egui::Ui) {
        ui.heading(localized(self.language, "Statistics", "तथ्याङ्क", "आंकड़े"));
        let total = self.history.len();
        let completed = self
            .history
            .iter()
            .filter(|entry| entry.status == "completed")
            .count();
        let failed = self
            .history
            .iter()
            .filter(|entry| entry.status == "failed")
            .count();
        let cancelled = self
            .history
            .iter()
            .filter(|entry| entry.status == "cancelled")
            .count();
        let bytes: u64 = self
            .history
            .iter()
            .map(|entry| entry.downloaded_bytes)
            .sum();
        ui.columns(2, |columns| {
            columns[0].group(|ui| {
                ui.label(localized(
                    self.language,
                    "Recorded downloads",
                    "रेकर्ड भएका डाउनलोड",
                    "दर्ज डाउनलोड",
                ));
                ui.heading(total.to_string());
            });
            columns[1].group(|ui| {
                ui.label(localized(self.language, "Completed", "पूरा भएका", "पूर्ण"));
                ui.heading(completed.to_string());
            });
        });
        ui.columns(2, |columns| {
            columns[0].group(|ui| {
                ui.label(localized(self.language, "Failed", "असफल", "विफल"));
                ui.heading(failed.to_string());
            });
            columns[1].group(|ui| {
                ui.label(localized(self.language, "Cancelled", "रद्द भएका", "रद्द"));
                ui.heading(cancelled.to_string());
            });
        });
        ui.group(|ui| {
            ui.label(localized(
                self.language,
                "Bytes recorded in loaded history",
                "लोड गरिएको इतिहासमा रेकर्ड भएका बाइट",
                "लोड इतिहास में दर्ज बाइट",
            ));
            ui.heading(format!("{bytes} bytes"));
        });
        ui.weak(localized(self.language, "Statistics are calculated from the latest 30 history records currently loaded; they are not lifetime totals.", "तथ्याङ्क हाल लोड गरिएका पछिल्ला ३० इतिहास रेकर्डमा आधारित छन्; यी जीवनभरका कुल तथ्याङ्क होइनन्।", "आंकड़े वर्तमान में लोड किए गए नवीनतम 30 इतिहास रिकॉर्ड पर आधारित हैं; ये कुल आजीवन आंकड़े नहीं हैं।"));
    }

    fn refresh_queue_metrics(&mut self) {
        if !self.running || !self.queue_mode || self.queue_total_items == 0 {
            return;
        }
        if self
            .queue_last_refresh
            .is_some_and(|last| last.elapsed() < Duration::from_millis(500))
        {
            return;
        }
        self.queue_last_refresh = Some(Instant::now());

        let entries = match Storage::open(&self.history_db)
            .and_then(|storage| storage.list_history(10_000))
        {
            Ok(entries) => entries,
            Err(error) => {
                self.push_log(format!("Queue metrics unavailable: {error:#}"));
                return;
            }
        };

        let mut started = 0_usize;
        let mut completed = 0_usize;
        let mut failed = 0_usize;
        let mut cancelled = 0_usize;
        let mut received = 0_u64;
        let mut total = 0_u64;
        let mut known_totals = 0_usize;

        let queue_entries: Vec<DownloadHistoryEntry> = entries
            .into_iter()
            .filter(|entry| entry.id > self.queue_baseline_id)
            .collect();
        for entry in &queue_entries {
            started += 1;
            received = received.saturating_add(entry.downloaded_bytes);
            if let Some(item_total) = entry.total_bytes {
                total = total.saturating_add(item_total);
                known_totals += 1;
            }
            match entry.status.as_str() {
                "completed" => completed += 1,
                "failed" => failed += 1,
                "cancelled" => cancelled += 1,
                _ => {}
            }
        }

        let now = Instant::now();
        if let Some((previous_time, previous_bytes)) = self.queue_last_sample {
            let elapsed = now.duration_since(previous_time).as_secs_f64();
            if elapsed >= 0.20 && received >= previous_bytes {
                let sample = (received - previous_bytes) as f64 / elapsed;
                self.queue_speed_bytes_per_sec = if self.queue_speed_bytes_per_sec <= 0.0 {
                    sample
                } else {
                    self.queue_speed_bytes_per_sec * 0.65 + sample * 0.35
                };
            }
        }
        self.queue_last_sample = Some((now, received));
        self.queue_started_items = started.min(self.queue_total_items);
        self.queue_completed_items = completed;
        self.queue_failed_items = failed;
        self.queue_cancelled_items = cancelled;
        self.queue_received_bytes = received;
        self.queue_total_bytes = total;
        self.queue_known_total_items = known_totals;
        self.queue_entries = queue_entries;

        self.queue_eta_seconds = if started >= self.queue_total_items
            && known_totals == self.queue_total_items
            && total > received
            && self.queue_speed_bytes_per_sec > 1.0
        {
            Some(((total - received) as f64 / self.queue_speed_bytes_per_sec).ceil() as u64)
        } else {
            None
        };
    }

    fn show_queue_metrics(&self, ui: &mut egui::Ui) {
        if !self.queue_mode || self.queue_total_items == 0 {
            return;
        }
        ui.separator();
        ui.strong("Queue aggregate");
        ui.label(format!(
            "Started: {}/{} · Completed: {} · Failed: {} · Cancelled: {}",
            self.queue_started_items,
            self.queue_total_items,
            self.queue_completed_items,
            self.queue_failed_items,
            self.queue_cancelled_items
        ));
        if self.queue_known_total_items == self.queue_total_items {
            let fraction = if self.queue_total_bytes > 0 {
                (self.queue_received_bytes as f64 / self.queue_total_bytes as f64).clamp(0.0, 1.0)
                    as f32
            } else {
                0.0
            };
            ui.add(
                egui::ProgressBar::new(fraction)
                    .show_percentage()
                    .text(format!(
                        "{} / {} bytes",
                        self.queue_received_bytes, self.queue_total_bytes
                    )),
            );
        } else {
            ui.label(format!(
                "Transferred {} bytes · known file sizes: {}/{}",
                self.queue_received_bytes, self.queue_known_total_items, self.queue_total_items
            ));
        }
        ui.horizontal(|ui| {
            ui.label(format!(
                "Combined speed: {}",
                format_bytes_per_second(self.queue_speed_bytes_per_sec)
            ));
            ui.separator();
            ui.label(format!(
                "Queue ETA: {}",
                self.queue_eta_seconds
                    .map(format_eta)
                    .unwrap_or_else(|| "Waiting for all file sizes".to_owned())
            ));
        });
        ui.collapsing("Queue item status", |ui| {
            if self.queue_entries.is_empty() {
                ui.weak("Waiting for download workers to create history records.");
            }
            for entry in self.queue_entries.iter().take(8) {
                ui.horizontal(|ui| {
                    ui.label(&entry.destination);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.strong(&entry.status);
                    });
                });
                ui.small(format!(
                    "{} / {} bytes",
                    entry.downloaded_bytes,
                    entry
                        .total_bytes
                        .map_or_else(|| "?".to_owned(), |size| size.to_string())
                ));
            }
            if self.queue_entries.len() > 8 {
                ui.weak(format!(
                    "Showing 8 of {} queue items.",
                    self.queue_entries.len()
                ));
            }
        });
    }

    fn receive_events(&mut self) {
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                UiEvent::Log(message) => self.push_log(message),
                UiEvent::Progress { received, total } => {
                    let now = Instant::now();
                    if let Some((previous_time, previous_bytes)) = self.last_progress_sample {
                        let elapsed = now.duration_since(previous_time).as_secs_f64();
                        if elapsed >= 0.20 && received >= previous_bytes {
                            let sample_speed = (received - previous_bytes) as f64 / elapsed;
                            self.speed_bytes_per_sec = if self.speed_bytes_per_sec <= 0.0 {
                                sample_speed
                            } else {
                                self.speed_bytes_per_sec * 0.65 + sample_speed * 0.35
                            };
                        }
                    }
                    self.last_progress_sample = Some((now, received));
                    self.progress_received = received;
                    self.progress_total = total;
                    self.eta_seconds = total.and_then(|size| {
                        let remaining = size.saturating_sub(received);
                        (self.speed_bytes_per_sec > 1.0)
                            .then_some((remaining as f64 / self.speed_bytes_per_sec).ceil() as u64)
                    });
                }
                UiEvent::MediaProgress(record) => {
                    self.media_status = format!("Processing · {record}");
                }
                UiEvent::MediaFinished(message) => {
                    self.media_running = false;
                    self.media_status = message.clone();
                    self.push_log(message);
                }
                UiEvent::Finished(message) => {
                    if self.queue_mode {
                        // Capture the final persisted states before stopping live polling.
                        self.queue_last_refresh = None;
                        self.refresh_queue_metrics();
                    }
                    self.running = false;
                    self.cancel_file = None;
                    self.cancel_requested = false;
                    self.pause_file = None;
                    self.pause_requested = false;
                    self.status = message.clone();
                    self.push_log(message);
                    self.refresh_history();
                    self.refresh_saved_queue();
                }
            }
        }
    }
}

impl eframe::App for DownloaderApp {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive_events();
        self.refresh_queue_metrics();
        match self.theme {
            UiTheme::Light => context.set_visuals(egui::Visuals::light()),
            UiTheme::Dark => context.set_visuals(egui::Visuals::dark()),
            UiTheme::System => context.set_visuals(egui::Visuals::default()),
        }
        context.request_repaint_after(std::time::Duration::from_millis(250));

        egui::SidePanel::left("primary-navigation")
            .resizable(false)
            .default_width(148.0)
            .show(context, |ui| {
                ui.add_space(8.0);
                ui.heading("KRB DOWNLOADER");
                ui.separator();
                for (index, label) in [
                    localized(self.language, "⌂  Home", "⌂  गृहपृष्ठ", "⌂  होम"),
                    localized(self.language, "☷  Queue", "☷  सूची", "☷  कतार"),
                    localized(self.language, "↓  Downloads", "↓  डाउनलोडहरू", "↓  डाउनलोड"),
                    localized(self.language, "◷  History", "◷  इतिहास", "◷  इतिहास"),
                    localized(self.language, "▤  Statistics", "▤  तथ्याङ्क", "▤  आंकड़े"),
                    localized(self.language, "🎞  Media tools", "🎞  मिडिया", "🎞  मीडिया"),
                    localized(self.language, "⚙  Settings", "⚙  सेटिङहरू", "⚙  सेटिंग्स"),
                ]
                .iter()
                .enumerate()
                {
                    if ui.selectable_label(self.page == index, *label).clicked() {
                        self.page = index;
                    }
                }
                ui.separator();
                ui.weak(localized(
                    self.language,
                    "Use the navigation above to manage your downloads and preferences.",
                    "डाउनलोड र प्राथमिकताहरू व्यवस्थापन गर्न माथिको नेभिगेसन प्रयोग गर्नुहोस्।",
                    "डाउनलोड और प्राथमिकताएँ प्रबंधित करने के लिए ऊपर दिए गए नेविगेशन का उपयोग करें।",
                ));
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.small("Rust 2.0 · alpha");
                });
            });

        egui::TopBottomPanel::top("header").show(context, |ui| {
            ui.horizontal(|ui| {
                ui.heading("KRB DOWNLOADER");
                ui.separator();
                ui.label(localized(
                    self.language,
                    "Rust desktop preview",
                    "Rust डेस्कटप पूर्वावलोकन",
                    "Rust डेस्कटॉप पूर्वावलोकन",
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let color = if self.running {
                        egui::Color32::from_rgb(225, 170, 60)
                    } else {
                        egui::Color32::from_rgb(80, 180, 120)
                    };
                    ui.colored_label(color, if self.running { "RUNNING" } else { "READY" });
                });
            });
        });

        egui::CentralPanel::default().show(context, |ui| {
            match self.page {
                1 => self.show_queue_page(ui),
                2 => self.show_downloads_page(ui),
                3 => self.show_history_page(ui),
                4 => self.show_statistics_page(ui),
                5 => self.show_media_page(ui),
                6 => self.show_settings_page(ui),
                _ => {
            ui.add_space(8.0);
            ui.heading(localized(self.language, "New download", "नयाँ डाउनलोड", "नया डाउनलोड"));
            ui.label(localized(self.language, "Paste one direct HTTP or HTTPS URL per line. Multiple URLs run as a queue.", "प्रति पङ्क्ति एउटा HTTP वा HTTPS लिङ्क राख्नुहोस्। धेरै लिङ्कहरू क्रमशः डाउनलोड हुन्छन्।", "हर पंक्ति में एक HTTP या HTTPS लिंक डालें। कई लिंक कतार में डाउनलोड होंगे।"));
            ui.add(
                egui::TextEdit::multiline(&mut self.url)
                    .hint_text("https://example.com/file.zip")
                    .desired_width(f32::INFINITY)
                    .desired_rows(3),
            );
            if !self.saved_queue.is_empty() {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.heading(localized(self.language, "Saved queue", "सुरक्षित डाउनलोड सूची", "सहेजी गई कतार"));
                    ui.label(format!("{} item(s)", self.saved_queue.len()));
                    if ui.button(localized(self.language, "Resume saved queue", "सुरक्षित सूची पुनः सुरु गर्नुहोस्", "सहेजी कतार फिर शुरू करें")).clicked() {
                        self.url.clear();
                        self.output.clear();
                        self.start_download();
                    }
                });
                let saved_jobs = self.saved_queue.clone();
                for (index, job) in saved_jobs.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("{}. {}", index + 1, job.destination));
                        ui.small(&job.source_url);
                        if ui.add_enabled(!self.running && index > 0, egui::Button::new("↑")).clicked() {
                            self.move_saved_job(&job.id, -1);
                        }
                        if ui.add_enabled(!self.running && index + 1 < saved_jobs.len(), egui::Button::new("↓")).clicked() {
                            self.move_saved_job(&job.id, 1);
                        }
                        if ui.add_enabled(!self.running, egui::Button::new(localized(self.language, "Remove", "हटाउनुहोस्", "हटाएँ"))).clicked() {
                            self.remove_saved_job(&job.id);
                        }
                    });
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(localized(self.language, "Expected SHA-256 (optional, single download)", "अपेक्षित SHA-256 (ऐच्छिक, एउटा डाउनलोड)", "अपेक्षित SHA-256 (वैकल्पिक, एक डाउनलोड)"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.expected_sha256)
                        .hint_text("64-character hexadecimal digest")
                        .desired_width(340.0),
                );
            });
            ui.add_space(6.0);
            ui.label(localized(self.language, "Custom HTTP headers (optional; one Name: Value per line)", "Custom HTTP Headers (ऐच्छिक; प्रत्येक पङ्क्तिमा Name: Value)", "Custom HTTP headers (वैकल्पिक; हर पंक्ति में Name: Value)"));
            ui.add(
                egui::TextEdit::multiline(&mut self.custom_headers)
                    .hint_text("Authorization: Bearer …\nX-Client: KRB")
                    .desired_width(f32::INFINITY)
                    .desired_rows(2),
            );
            ui.horizontal(|ui| {
                ui.label(localized(self.language, "HTTP/HTTPS proxy (optional)", "HTTP/HTTPS Proxy (ऐच्छिक)", "HTTP/HTTPS proxy (वैकल्पिक)"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.proxy_url)
                        .hint_text("http://127.0.0.1:8080")
                        .desired_width(300.0),
                );
            });
            ui.weak(localized(
                self.language,
                "Headers and proxy apply to this queue run only and are not saved. Proxy URL credentials are rejected; custom headers block cross-origin redirects.",
                "Headers र Proxy यो Queue चल्दा मात्र प्रयोग हुन्छन् र सुरक्षित गरिँदैनन्। Proxy URL मा credentials निषेध छन्।",
                "Headers और Proxy केवल इस कतार रन में उपयोग होते हैं और सहेजे नहीं जाते। Proxy URL में credentials निषिद्ध हैं।",
            ));
            ui.horizontal(|ui| {
                ui.label(localized(self.language, "Save as (single download only)", "यस नाममा सुरक्षित गर्नुहोस्", "इस नाम से सहेजें"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.output)
                        .hint_text("file.zip")
                        .desired_width(260.0),
                );
                let button = ui.add_enabled(
                    !self.running,
                    egui::Button::new(localized(self.language, "Start download / queue", "डाउनलोड सुरु गर्नुहोस्", "डाउनलोड शुरू करें")),
                );
                if button.clicked() {
                    self.start_download();
                }
                let pause_button = ui.add_enabled(
                    self.running && !self.cancel_requested,
                    egui::Button::new(if self.pause_requested {
                        localized(self.language, "Resume", "पुनः सुरु गर्नुहोस्", "फिर शुरू करें")
                    } else {
                        localized(self.language, "Pause", "रोक्नुहोस्", "रोकें")
                    }),
                );
                if pause_button.clicked() {
                    if let Some(path) = &self.pause_file {
                        if self.pause_requested {
                            match std::fs::remove_file(path) {
                                Ok(()) => {
                                    self.pause_requested = false;
                                    self.status = "Resumed; the active transfer continues from its saved stream position.".to_owned();
                                }
                                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                                    self.pause_requested = false;
                                    self.status = "Queue is already running.".to_owned();
                                }
                                Err(error) => self.status = format!("Could not resume queue: {error}"),
                            }
                        } else {
                            match std::fs::write(path, b"pause") {
                                Ok(()) => {
                                    self.pause_requested = true;
                                    self.status = "Paused; active transfer streams are suspended and the queue will not start new jobs.".to_owned();
                                }
                                Err(error) => self.status = format!("Could not pause queue: {error}"),
                            }
                        }
                    }
                }
                let cancel_button = ui.add_enabled(
                    self.running && !self.cancel_requested,
                    egui::Button::new(localized(self.language, "Cancel safely", "डाउनलोड रद्द गर्नुहोस्", "डाउनलोड रद्द करें")),
                );
                if cancel_button.clicked() {
                    if let Some(path) = &self.cancel_file {
                        match std::fs::write(path, b"cancel") {
                            Ok(()) => {
                                self.cancel_requested = true;
                                self.status = "Cancellation requested; saving resumable progress…".to_owned();
                            }
                            Err(error) => self.status = format!("Could not request cancellation: {error}"),
                        }
                    }
                }
            });
            ui.label(&self.status);
            if self.running || self.progress_received > 0 {
                if let Some(total) = self.progress_total.filter(|total| *total > 0) {
                    let fraction = (self.progress_received as f64 / total as f64).clamp(0.0, 1.0) as f32;
                    ui.add(egui::ProgressBar::new(fraction).show_percentage().text(format!("{} / {} bytes", self.progress_received, total)));
                } else {
                    ui.label(format!("Downloaded {} bytes", self.progress_received));
                }
                ui.horizontal(|ui| {
                    ui.label(format!("Speed: {}", format_bytes_per_second(self.speed_bytes_per_sec)));
                    ui.separator();
                    ui.label(format!("ETA: {}", self.eta_seconds.map(format_eta).unwrap_or_else(|| "Calculating…".to_owned())));
                });
            }
            self.show_queue_metrics(ui);
            ui.separator();

            ui.columns(2, |columns| {
                columns[0].heading(localized(self.language, "Activity", "गतिविधि", "गतिविधि"));
                egui::ScrollArea::vertical()
                    .max_height(250.0)
                    .stick_to_bottom(true)
                    .show(&mut columns[0], |ui| {
                        if self.logs.is_empty() {
                            ui.weak(localized(self.language, "No activity yet.", "अहिलेसम्म कुनै गतिविधि छैन।", "अभी तक कोई गतिविधि नहीं है।"));
                        }
                        for line in &self.logs {
                            ui.monospace(line);
                        }
                    });

                columns[1].horizontal(|ui| {
                    ui.heading(localized(self.language, "Recent downloads", "हालैका डाउनलोडहरू", "हाल के डाउनलोड"));
                    if ui.button(localized(self.language, "Refresh", "ताजा गर्नुहोस्", "रीफ़्रेश")).clicked() {
                        self.refresh_history();
                    }
                    if !self.confirm_clear_history && ui.button(localized(self.language, "Clear history…", "इतिहास मेटाउनुहोस्…", "इतिहास मिटाएँ…")).clicked() {
                        self.confirm_clear_history = true;
                    }
                    if self.confirm_clear_history {
                        if ui.button(localized(self.language, "Confirm clear", "मेटाउने पुष्टि गर्नुहोस्", "मिटाने की पुष्टि करें")).clicked() {
                            match Storage::open(&self.history_db).and_then(|storage| storage.clear_history()) {
                                Ok(_) => {
                                    self.history.clear();
                                    self.status = "Download history cleared.".to_owned();
                                }
                                Err(error) => self.status = format!("Could not clear history: {error:#}"),
                            }
                            self.confirm_clear_history = false;
                        }
                        if ui.button(localized(self.language, "Keep history", "इतिहास राख्नुहोस्", "इतिहास रखें")).clicked() {
                            self.confirm_clear_history = false;
                        }
                    }
                });
                egui::ScrollArea::vertical()
                    .max_height(250.0)
                    .show(&mut columns[1], |ui| {
                        if self.history.is_empty() {
                            ui.weak(localized(self.language, "No saved download history yet.", "अहिलेसम्म डाउनलोड इतिहास छैन।", "अभी तक डाउनलोड इतिहास नहीं है।"));
                        }
                        for entry in &self.history {
                            ui.group(|ui| {
                                ui.label(&entry.destination);
                                ui.small(format!(
                                    "{} · {} / {} bytes",
                                    entry.status,
                                    entry.downloaded_bytes,
                                    entry.total_bytes.map_or_else(|| "?".to_owned(), |v| v.to_string())
                                ));
                            });
                        }
                    });
            });

            ui.separator();
            ui.weak(format!("{}: {}", localized(self.language, "History database", "इतिहास डाटाबेस", "इतिहास डेटाबेस"), self.history_db.display()));
            ui.weak(localized(self.language, "Saved queues can be restored, reordered and edited. Pause stops new queue admissions while already-running downloads finish; Resume starts the remaining queue.", "सुरक्षित सूची पुनः सुरु गर्न, क्रम मिलाउन र सम्पादन गर्न सकिन्छ। रोक्दा सक्रिय डाउनलोड सुरक्षित बिन्दुमा रोकिन्छन् र नयाँ डाउनलोड सुरु हुँदैनन्।", "सहेजी कतार को फिर शुरू, क्रमबद्ध और संपादित किया जा सकता है। रोकने पर सक्रिय डाउनलोड सुरक्षित सीमा पर रुकते हैं और नए डाउनलोड शुरू नहीं होते।"));
                }
            }
        });

        if self.show_onboarding {
            let mut accepted = false;
            egui::Window::new(localized(
                self.language,
                "Welcome to KRB DOWNLOADER",
                "KRB DOWNLOADER मा स्वागत छ",
                "KRB DOWNLOADER में आपका स्वागत है",
            ))
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(context, |ui| {
                ui.set_width(420.0);
                ui.heading(localized(
                    self.language,
                    "A quick safety note",
                    "सुरक्षासम्बन्धी छोटो जानकारी",
                    "एक छोटा सुरक्षा संदेश",
                ));
                ui.label(localized(
                    self.language,
                    "This is an alpha preview. Features may change and occasional bugs are possible.",
                    "यो Alpha पूर्वावलोकन संस्करण हो। सुविधाहरू परिवर्तन हुन सक्छन् र कहिलेकाहीँ त्रुटि आउन सक्छ।",
                    "यह Alpha पूर्वावलोकन संस्करण है। सुविधाएँ बदल सकती हैं और कभी-कभी त्रुटियाँ हो सकती हैं।",
                ));
                ui.add_space(6.0);
                ui.label(localized(
                    self.language,
                    "Only download files you are authorized to access. Check the source and scan downloaded files with trusted security software.",
                    "आफूलाई पहुँच अनुमति भएका फाइल मात्र डाउनलोड गर्नुहोस्। स्रोत जाँच्नुहोस् र डाउनलोड गरिएका फाइल विश्वसनीय सुरक्षा सफ्टवेयरबाट स्क्यान गर्नुहोस्।",
                    "केवल उन्हीं फ़ाइलों को डाउनलोड करें जिनकी पहुँच की अनुमति आपके पास है। स्रोत जाँचें और डाउनलोड की गई फ़ाइलों को विश्वसनीय सुरक्षा सॉफ़्टवेयर से स्कैन करें।",
                ));
                ui.add_space(6.0);
                ui.label(localized(
                    self.language,
                    "The app does not guarantee that a downloaded file is safe, legal, or free of malware. You are responsible for your downloads.",
                    "डाउनलोड गरिएको फाइल सुरक्षित, कानुनी वा मालवेयररहित छ भन्ने एपले ग्यारेन्टी गर्दैन। आफ्ना डाउनलोडका लागि तपाईं स्वयं जिम्मेवार हुनुहुन्छ।",
                    "ऐप यह गारंटी नहीं देता कि डाउनलोड की गई फ़ाइल सुरक्षित, कानूनी या मैलवेयर-मुक्त है। अपने डाउनलोड के लिए आप स्वयं जिम्मेदार हैं।",
                ));
                ui.add_space(12.0);
                if ui.button(localized(
                    self.language,
                    "I understand — continue",
                    "बुझें — अगाडि बढ्नुहोस्",
                    "समझ गया — आगे बढ़ें",
                )).clicked() {
                    accepted = true;
                }
            });
            if accepted {
                self.show_onboarding = false;
                self.persist_preferences();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_progress_line;

    #[test]
    fn portable_marker_places_database_beside_the_application() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("krb-portable-mode-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let executable = directory.join("KRB DOWNLOADER.exe");

        assert_eq!(super::portable_history_db_path(&executable), None);
        std::fs::write(directory.join("portable.flag"), b"").unwrap();
        assert_eq!(
            super::portable_history_db_path(&executable),
            Some(
                directory
                    .join("data")
                    .join(".krb-downloader")
                    .join("history.sqlite3")
            )
        );

        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn parses_progress_with_known_total() {
        assert_eq!(
            parse_progress_line("Downloaded 512/1024 bytes (50.0%)"),
            Some((512, Some(1024)))
        );
    }

    #[test]
    fn parses_progress_without_known_total() {
        assert_eq!(
            parse_progress_line("Downloaded 2048 bytes"),
            Some((2048, None))
        );
    }

    #[test]
    fn formats_speed_in_binary_units() {
        assert_eq!(super::format_bytes_per_second(512.0), "512.0 B/s");
        assert_eq!(super::format_bytes_per_second(1536.0), "1.5 KB/s");
        assert_eq!(super::format_bytes_per_second(1_572_864.0), "1.5 MB/s");
    }

    #[test]
    fn formats_eta_as_compact_duration() {
        assert_eq!(super::format_eta(42), "42s");
        assert_eq!(super::format_eta(125), "2m 5s");
        assert_eq!(super::format_eta(3_661), "1h 1m 1s");
    }

    #[test]
    fn accepts_and_normalizes_sha256_digest() {
        let digest = "A".repeat(64);
        assert_eq!(
            super::validate_expected_sha256(&digest),
            Ok(Some("a".repeat(64)))
        );
    }

    #[test]
    fn rejects_invalid_sha256_digest() {
        assert!(super::validate_expected_sha256("abc").is_err());
        assert!(super::validate_expected_sha256(&"g".repeat(64)).is_err());
    }

    #[test]
    fn allows_empty_sha256_digest() {
        assert_eq!(super::validate_expected_sha256("  "), Ok(None));
    }

    #[test]
    fn ignores_non_progress_output() {
        assert_eq!(parse_progress_line("Connecting to example.com"), None);
    }
}
