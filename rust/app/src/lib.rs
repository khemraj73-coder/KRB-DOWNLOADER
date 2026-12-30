// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! KRB DOWNLOADER desktop/mobile shell (Tauri 2). All logic lives in `krb-core`;
//! this file exposes it to the UI as narrowly-scoped commands.
use krb_core::cookies::parse_netscape;
use krb_core::engine::{build_client, ClientConfig, Control, Downloader, Event, Outcome, Request};
use krb_core::history::HistoryRow;
use krb_core::limiter::SpeedLimiter;
use krb_core::manager::{Job, JobSpec, Manager};
use krb_core::retry::Backoff;
use krb_core::settings::Settings;
use krb_core::update::{self, UpdateInfo};
use krb_core::util::{extract_urls, looks_like_download, validate_url};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager as _, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

struct AppState {
    manager: Manager,
    data_dir: PathBuf,
    migrated: Vec<String>,
    update_control: Mutex<Option<Control>>,
    handoff: Mutex<Option<krb_core::loopback::Handle>>,
}

type Cmd<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[derive(Serialize)]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    author: &'static str,
    brand: &'static str,
    email: &'static str,
    repo: &'static str,
    os: &'static str,
    arch: &'static str,
    data_dir: String,
    migrated_from_v0: Vec<String>,
}

#[tauri::command]
fn app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        name: krb_core::meta::APP_NAME,
        version: krb_core::meta::VERSION,
        author: krb_core::meta::AUTHOR,
        brand: krb_core::meta::BRAND,
        email: krb_core::meta::EMAIL,
        repo: krb_core::meta::REPO,
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        data_dir: state.data_dir.to_string_lossy().into_owned(),
        migrated_from_v0: state.migrated.clone(),
    }
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.manager.settings()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: Settings) -> Cmd<Settings> {
    // Keep keys the UI does not know about (e.g. written by v0.x).
    let mut merged = settings;
    let current = state.manager.settings();
    for (k, v) in current.extra {
        merged.extra.entry(k).or_insert(v);
    }
    if !merged.proxy.trim().is_empty() {
        build_client(&ClientConfig {
            proxy: merged.proxy.clone(),
            ..Default::default()
        })
        .map_err(err)?;
    }
    krb_core::schedule::Schedule::from_strings(
        &merged.schedule_start_at,
        &merged.schedule_stop_at,
    )?;
    krb_core::cookies::validate_site_headers(&merged.site_headers).map_err(err)?;
    merged
        .save(&state.data_dir.join("settings.json"))
        .map_err(err)?;
    state.manager.apply_settings(merged).map_err(err)?;
    Ok(state.manager.settings())
}

#[tauri::command]
fn default_download_dir(state: State<'_, AppState>) -> String {
    state.manager.default_dir().to_string_lossy().into_owned()
}

#[tauri::command]
fn add_download(state: State<'_, AppState>, spec: JobSpec) -> Cmd<Job> {
    state.manager.add(spec).map_err(err)
}

/// Add every http(s) link found in pasted text. Returns (added, skipped).
#[tauri::command]
fn add_batch(state: State<'_, AppState>, text: String, dir: Option<String>) -> (Vec<Job>, usize) {
    let mut added = Vec::new();
    let mut skipped = 0;
    for url in extract_urls(&text) {
        match state.manager.add(JobSpec {
            url,
            dir: dir.clone(),
            ..Default::default()
        }) {
            Ok(j) => added.push(j),
            Err(_) => skipped += 1,
        }
    }
    (added, skipped)
}

#[tauri::command]
fn list_jobs(state: State<'_, AppState>) -> Vec<Job> {
    state.manager.list()
}

#[tauri::command]
fn job_action(state: State<'_, AppState>, id: String, action: String) -> Cmd<()> {
    let m = &state.manager;
    match action.as_str() {
        "pause" => m.pause(&id),
        "resume" | "retry" => m.resume(&id),
        "cancel" => m.cancel(&id),
        "remove" => m.remove(&id),
        _ => return Err("unknown action".into()),
    }
    .map_err(err)
}

#[tauri::command]
fn bulk_action(state: State<'_, AppState>, action: String) -> Cmd<()> {
    match action.as_str() {
        "pause_all" => state.manager.pause_all(),
        "resume_all" => state.manager.resume_all(),
        "clear_finished" => state.manager.clear_finished(),
        _ => return Err("unknown action".into()),
    }
    Ok(())
}

#[tauri::command]
fn history(state: State<'_, AppState>, search: String, limit: u32) -> Cmd<Vec<HistoryRow>> {
    match state.manager.history() {
        Some(h) => h.list(limit, &search).map_err(err),
        None => Ok(vec![]),
    }
}

#[tauri::command]
fn clear_history(state: State<'_, AppState>) -> Cmd<usize> {
    match state.manager.history() {
        Some(h) => h.clear_finished().map_err(err),
        None => Ok(0),
    }
}

/// Load a Netscape cookies.txt. Cookies stay in memory; only the file path is remembered.
#[tauri::command]
fn import_cookies(state: State<'_, AppState>, path: String) -> Cmd<usize> {
    let text = std::fs::read_to_string(&path).map_err(err)?;
    let cookies = parse_netscape(&text).map_err(err)?;
    let n = cookies.len();
    state.manager.set_cookies(cookies);
    let mut s = state.manager.settings();
    s.extra
        .insert("cookies_file".into(), serde_json::Value::String(path));
    s.save(&state.data_dir.join("settings.json")).map_err(err)?;
    state.manager.apply_settings(s).map_err(err)?;
    Ok(n)
}

#[tauri::command]
fn forget_cookies(state: State<'_, AppState>) -> Cmd<()> {
    state.manager.set_cookies(vec![]);
    let mut s = state.manager.settings();
    s.extra.remove("cookies_file");
    s.save(&state.data_dir.join("settings.json")).map_err(err)?;
    state.manager.apply_settings(s).map_err(err)
}

#[tauri::command]
fn cookie_count(state: State<'_, AppState>) -> usize {
    state.manager.cookie_count()
}

/// Open a finished file or its folder. Only paths of jobs we downloaded are accepted.
#[tauri::command]
fn open_job(app: AppHandle, state: State<'_, AppState>, id: String, folder: bool) -> Cmd<()> {
    let job = state.manager.get(&id).ok_or("no such download")?;
    let path = PathBuf::from(job.path.ok_or("file not ready")?);
    if folder {
        app.opener().reveal_item_in_dir(&path).map_err(err)
    } else {
        app.opener()
            .open_path(path.to_string_lossy(), None::<&str>)
            .map_err(err)
    }
}

/// Open only our own GitHub pages or a mailto to the developer.
#[tauri::command]
fn open_link(app: AppHandle, url: String) -> Cmd<()> {
    let allowed = url.starts_with(krb_core::meta::REPO)
        || url.starts_with("https://github.com/khemraj73-coder")
        || url == format!("mailto:{}", krb_core::meta::EMAIL);
    if !allowed {
        return Err("link not allowed".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(err)
}

#[tauri::command]
async fn check_update(state: State<'_, AppState>, force: bool) -> Cmd<Option<UpdateInfo>> {
    let s = state.manager.settings();
    if !s.update_checks && !force {
        return Ok(None);
    }
    let skip = if force {
        String::new()
    } else {
        s.update_skip_version.clone()
    };
    update::check(krb_core::meta::VERSION, &skip)
        .await
        .map_err(err)
}

#[tauri::command]
fn skip_update(state: State<'_, AppState>, version: String) -> Cmd<()> {
    let mut s = state.manager.settings();
    s.update_skip_version = version;
    s.save(&state.data_dir.join("settings.json")).map_err(err)?;
    state.manager.apply_settings(s).map_err(err)
}

/// Download the installer for this OS, verify it against the release's SHA256SUMS,
/// then hand it to the OS installer (which asks the user as usual). Never silent.
#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    info: UpdateInfo,
) -> Cmd<String> {
    if info.asset_url.is_empty() || !info.asset_url.starts_with(update::DOWNLOAD_PREFIX) {
        app.opener()
            .open_url(&info.page_url, None::<&str>)
            .map_err(err)?;
        return Ok("opened-page".into());
    }
    let expected = update::expected_sha256(&info.sums_url, &info.asset_name)
        .await
        .map_err(err)?;
    let dir = std::env::temp_dir().join("krb-downloader-update");
    let _ = tokio::fs::create_dir_all(&dir).await;
    let control = Control::new();
    *state.update_control.lock().unwrap() = Some(control.clone());
    let client = build_client(&ClientConfig::default()).map_err(err)?;
    let dl = Downloader::new(client, Arc::new(SpeedLimiter::new(0)), Backoff::default());
    let emitter = app.clone();
    let sink = Arc::new(move |e: Event| {
        if let Event::Progress { downloaded, total } = e {
            let _ = emitter.emit("update-progress", (downloaded, total));
        }
    });
    let req = Request {
        url: validate_url(&info.asset_url).map_err(err)?,
        dir: dir.clone(),
        filename: Some(info.asset_name.clone()),
        final_path: Some(dir.join(&info.asset_name)),
        segments: 4,
        headers: vec![],
        expected_sha256: Some(expected),
    };
    let _ = tokio::fs::remove_file(dir.join(&info.asset_name)).await;
    match dl.download(req, control, sink).await.map_err(err)? {
        Outcome::Completed { path, .. } => {
            open_installer(&app, &path)?;
            Ok(path.to_string_lossy().into_owned())
        }
        _ => Ok("cancelled".into()),
    }
}

fn open_installer(app: &AppHandle, path: &Path) -> Cmd<()> {
    #[cfg(target_os = "linux")]
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("appimage"))
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
    }
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(err)
}

#[tauri::command]
fn cancel_update(state: State<'_, AppState>) {
    if let Some(c) = state.update_control.lock().unwrap().take() {
        c.cancel();
    }
}

/// Pair the browser extension: start the 127.0.0.1 handoff server for one exact
/// extension origin with a fresh token, copy the token to the clipboard.
#[tauri::command]
async fn start_handoff(app: AppHandle, state: State<'_, AppState>, origin: String) -> Cmd<String> {
    let origin = krb_core::loopback::validate_origin(&origin).map_err(err)?;
    let old = state.handoff.lock().unwrap().take();
    if let Some(old) = old {
        old.stop();
        drop(old);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let token = krb_core::loopback::new_token().map_err(err)?;
    let manager = state.manager.clone();
    let enqueue: krb_core::loopback::Enqueue = Arc::new(move |url, filename| {
        manager
            .add(JobSpec {
                url,
                filename,
                ..Default::default()
            })
            .map(|j| j.id)
            .map_err(|e| e.to_string())
    });
    let handle = krb_core::loopback::start(
        token.clone(),
        origin.clone(),
        krb_core::loopback::DEFAULT_PORT,
        enqueue,
    )
    .await
    .map_err(err)?;
    *state.handoff.lock().unwrap() = Some(handle);
    let mut s = state.manager.settings();
    s.extra
        .insert("extension_origin".into(), serde_json::Value::String(origin));
    let _ = s.save(&state.data_dir.join("settings.json"));
    let _ = state.manager.apply_settings(s);
    app.clipboard().write_text(token.clone()).map_err(err)?;
    Ok(token)
}

#[tauri::command]
fn stop_handoff(state: State<'_, AppState>) {
    if let Some(h) = state.handoff.lock().unwrap().take() {
        h.stop();
    }
}

#[tauri::command]
fn handoff_status(state: State<'_, AppState>) -> bool {
    state.handoff.lock().unwrap().is_some()
}

/// Validate one URL for the "add" form without starting anything.
#[tauri::command]
fn check_url(url: String) -> Cmd<String> {
    validate_url(&url).map(|u| u.to_string()).map_err(err)
}

fn spawn_clipboard_watch(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last = String::new();
        let mut first = true;
        loop {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let Some(state) = app.try_state::<AppState>() else {
                continue;
            };
            if !state.manager.settings().clipboard_monitor {
                first = true;
                continue;
            }
            let Ok(text) = app.clipboard().read_text() else {
                continue;
            };
            if text == last {
                continue;
            }
            last = text.clone();
            if first {
                // Do not offer whatever was on the clipboard before the user enabled capture.
                first = false;
                continue;
            }
            let urls: Vec<String> = extract_urls(&text)
                .into_iter()
                .filter(|u| looks_like_download(u))
                .take(20)
                .collect();
            if !urls.is_empty() {
                let _ = app.emit("clipboard-urls", urls);
            }
        }
    });
}

fn forward_events(app: AppHandle, manager: Manager) {
    let mut rx = manager.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(job) => {
                    if job.state == krb_core::manager::JobState::Completed
                        && manager.settings().notify_on_complete
                    {
                        let _ = app
                            .notification()
                            .builder()
                            .title("KRB DOWNLOADER")
                            .body(&job.filename)
                            .show();
                    }
                    let _ = app.emit("job", job);
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    let _ = app.emit("jobs-resync", ());
                }
                Err(_) => break,
            }
        }
    });
}

fn data_dir_for(app: &AppHandle) -> PathBuf {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        app.path()
            .app_data_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
    } else {
        krb_core::settings::default_data_dir()
    }
}

fn download_dir_for(app: &AppHandle, data_dir: &Path) -> PathBuf {
    app.path()
        .download_dir()
        .ok()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| data_dir.join("Downloads"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = data_dir_for(&handle);
            let migrated = krb_core::legacy::migrate(&data_dir)
                .map(|r| r.backed_up)
                .unwrap_or_default();
            let settings = Settings::load(&data_dir.join("settings.json"));
            let cookies_file = settings
                .extra
                .get("cookies_file")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let dl_dir = download_dir_for(&handle, &data_dir);
            // Manager spawns tasks, so build it inside the Tauri (Tokio) runtime.
            let manager = tauri::async_runtime::block_on(async {
                Manager::new(settings.clone(), Some(&data_dir), dl_dir.clone())
                    .or_else(|_| Manager::new(settings, None, dl_dir))
            })?;
            if let Some(path) = cookies_file {
                if let Ok(text) = std::fs::read_to_string(path) {
                    if let Ok(c) = parse_netscape(&text) {
                        manager.set_cookies(c);
                    }
                }
            }
            {
                let m = manager.clone();
                tauri::async_runtime::spawn(async move {
                    m.pump();
                    let _ = m.spawn_ticker().await;
                });
            }
            forward_events(handle.clone(), manager.clone());
            spawn_clipboard_watch(handle.clone());
            app.manage(AppState {
                manager,
                data_dir,
                migrated,
                update_control: Mutex::new(None),
                handoff: Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            get_settings,
            save_settings,
            default_download_dir,
            add_download,
            add_batch,
            list_jobs,
            job_action,
            bulk_action,
            history,
            clear_history,
            import_cookies,
            forget_cookies,
            cookie_count,
            open_job,
            open_link,
            check_update,
            skip_update,
            install_update,
            cancel_update,
            start_handoff,
            stop_handoff,
            handoff_status,
            check_url
        ])
        .run(tauri::generate_context!())
        .expect("error while running KRB DOWNLOADER");
}
