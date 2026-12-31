// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

use krb_core::config::{resolve_data_dir, AppSettings};
use krb_core::model::{DownloadItem, DownloadState, MediaItem, QueuePriority};
use krb_core::security::validate_extension_origin;
use krb_core::update::UpdateInfo;
use krb_engine::client::ClientOptions;
use krb_engine::loopback::{generate_pairing_token, spawn_loopback_server};
use krb_engine::{DownloadEngine, EnqueueOptions};
use krb_media::ffmpeg::{ConversionRequest, FfmpegJob};
use krb_media::probe::{probe_media, MediaMetadata};
use krb_storage::{load_settings, migrate_python_data, save_settings, Database, MigrationReport};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, State, WindowEvent};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{mpsc, RwLock};
use tokio_util::sync::CancellationToken;

pub struct AppState {
    pub db: Database,
    pub engine: Arc<DownloadEngine>,
    pub settings: Arc<RwLock<AppSettings>>,
    pub settings_path: PathBuf,
}

/// Push persisted settings into the engine consumers: scheduler window,
/// media auto-add, shutdown-after-complete, speed limit, default segments.
async fn apply_settings(engine: &DownloadEngine, settings: &AppSettings) {
    engine.set_speed_limit(settings.speed_limit_bps).await;
    let _ = engine
        .set_schedule_from_settings(
            settings.schedule_start_at.as_deref(),
            settings.schedule_stop_at.as_deref(),
        )
        .await;
    engine.set_auto_add_to_library(settings.auto_add_to_library);
    engine.set_shutdown_when_done(settings.shutdown_when_done);
    engine.set_default_segments(settings.segments);
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.settings.read().await.clone())
}

#[tauri::command]
async fn update_settings(
    state: State<'_, AppState>,
    mut new_settings: AppSettings,
) -> Result<AppSettings, String> {
    new_settings.clamp();
    save_settings(&state.settings_path, &new_settings).map_err(|e| e.to_string())?;
    apply_settings(&state.engine, &new_settings).await;
    *state.settings.write().await = new_settings.clone();
    Ok(new_settings)
}

#[tauri::command]
/// Enqueue with protocol routing: HTTP/HTTPS segmented, FTP (explicit
/// opt-in only), FTPS, and finite HLS (.m3u8) all route through the queue.
#[tauri::command]
async fn enqueue_download(
    state: State<'_, AppState>,
    url: String,
    filename: Option<String>,
    dest_dir: Option<String>,
    segments: Option<u8>,
    expected_sha256: Option<String>,
    priority: Option<String>,
    allow_plain_ftp: Option<bool>,
) -> Result<DownloadItem, String> {
    let settings = state.settings.read().await.clone();
    let dir = dest_dir.unwrap_or(settings.download_directory);
    let segs = segments.unwrap_or(settings.segments);
    let priority = match priority.as_deref() {
        Some("low") => QueuePriority::Low,
        Some("high") => QueuePriority::High,
        _ => QueuePriority::Normal,
    };
    state
        .engine
        .enqueue_with_options(
            &url,
            &dir,
            filename.as_deref(),
            EnqueueOptions {
                priority,
                segments: segs,
                expected_sha256,
                allow_plain_ftp: allow_plain_ftp.unwrap_or(false),
                ..Default::default()
            },
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn pause_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.engine.pause(&id).await;
    Ok(())
}

#[tauri::command]
async fn resume_download(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    state.engine.resume(&id).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn cancel_download(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    Ok(state.engine.cancel(&id).await)
}

/// Check-only update check (never auto-installs an unverified release).
/// Returns `None` when update checks are disabled in settings.
#[tauri::command]
async fn check_for_update(state: State<'_, AppState>) -> Result<Option<UpdateInfo>, String> {
    if !state.settings.read().await.update_checks {
        return Ok(None);
    }
    Ok(krb_engine::update_check::check_for_update_current().await)
}

/// Clipboard URL detection helper: the shell supplies clipboard text,
/// this returns validated downloadable URLs found in it.
#[tauri::command]
async fn detect_clipboard_urls(text: String, allow_plain_ftp: Option<bool>) -> Vec<String> {
    krb_core::clipboard::detect_download_urls(&text, allow_plain_ftp.unwrap_or(false))
}

#[tauri::command]
async fn delete_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.engine.pause(&id).await;
    state.db.delete_download(&id).map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadItem>, String> {
    state.db.list_downloads(500).map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_media(state: State<'_, AppState>) -> Result<Vec<MediaItem>, String> {
    state.db.list_media().map_err(|e| e.to_string())
}

#[tauri::command]
async fn probe_media_file(path: String) -> Result<MediaMetadata, String> {
    probe_media(path).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn convert_media(req: ConversionRequest) -> Result<String, String> {
    let out = FfmpegJob::run(&req, CancellationToken::new())
        .await
        .map_err(|e| e.to_string())?;
    Ok(out.to_string_lossy().to_string())
}

#[tauri::command]
async fn backup_database(state: State<'_, AppState>, dest_path: String) -> Result<(), String> {
    state.db.backup_to(dest_path).map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_browser_handoff(
    state: State<'_, AppState>,
    extension_origin: String,
) -> Result<String, String> {
    let origin = validate_extension_origin(&extension_origin).map_err(|e| e.to_string())?;
    let port = state.settings.read().await.browser_handoff_port;
    let token = generate_pairing_token();
    let (tx, mut rx) = mpsc::channel::<String>(32);

    let engine = state.engine.clone();
    let settings_arc = state.settings.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(url) = rx.recv().await {
            let s = settings_arc.read().await.clone();
            let _ = engine
                .enqueue(
                    &url,
                    &s.download_directory,
                    None,
                    QueuePriority::Normal,
                    s.segments,
                    None,
                    Vec::new(),
                )
                .await;
        }
    });

    spawn_loopback_server(port, token.clone(), Some(origin), tx)
        .await
        .map_err(|e| e.to_string())?;
    Ok(token)
}

#[tauri::command]
async fn migrate_legacy_python(
    state: State<'_, AppState>,
    python_data_dir: String,
) -> Result<MigrationReport, String> {
    let (settings, report) =
        migrate_python_data(PathBuf::from(python_data_dir).as_path(), &state.db)
            .map_err(|e| e.to_string())?;
    save_settings(&state.settings_path, &settings).map_err(|e| e.to_string())?;
    apply_settings(&state.engine, &settings).await;
    *state.settings.write().await = settings;
    Ok(report)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt::init();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let data_dir = resolve_data_dir(None);
            let settings_path = data_dir.join("settings.json");
            let settings = load_settings(&settings_path);
            let db = Database::open(data_dir.join("history.db"))
                .expect("Failed to open KRB-DOWNLOADER SQLite database");
            let engine = Arc::new(DownloadEngine::new(
                db.clone(),
                settings.max_concurrent as usize,
                settings.speed_limit_bps,
                ClientOptions::default(),
            ));

            // Wire settings consumers, then requeue paused/downloading
            // jobs persisted before the last shutdown (priority + scheduler
            // window still gate dispatch).
            {
                let engine = engine.clone();
                let settings = settings.clone();
                tauri::async_runtime::spawn(async move {
                    apply_settings(&engine, &settings).await;
                    match engine.restore_persisted().await {
                        Ok(n) if n > 0 => {
                            tracing::info!("KRB DOWNLOADER: restored {n} queued download(s)")
                        }
                        Ok(_) => {}
                        Err(e) => tracing::warn!("KRB DOWNLOADER: restore failed: {e}"),
                    }
                });
            }

            let settings_arc = Arc::new(RwLock::new(settings));

            // System tray: show window / quit. Closing the window hides
            // to tray so downloads keep running (Python parity).
            {
                let show =
                    MenuItem::with_id(app, "show", "Show KRB DOWNLOADER", true, None::<&str>)?;
                let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
                let menu = Menu::with_items(app, &[&show, &quit])?;
                let mut tray = TrayIconBuilder::with_id("krb-main-tray")
                    .tooltip("KRB DOWNLOADER")
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| match event.id.as_ref() {
                        "show" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                        "quit" => app.exit(0),
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let app = tray.app_handle();
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                    });
                if let Some(icon) = app.default_window_icon().cloned() {
                    tray = tray.icon(icon);
                }
                let _ = tray.build(app)?;
            }
            if let Some(window) = app.get_webview_window("main") {
                let w = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = w.hide();
                    }
                });
            }

            // Progress events -> UI + completion/failure notifications.
            let mut rx = engine.subscribe();
            let handle = app.handle().clone();
            let notify_db = db.clone();
            tauri::async_runtime::spawn(async move {
                let mut notified: HashSet<String> = HashSet::new();
                while let Ok(evt) = rx.recv().await {
                    let terminal =
                        matches!(evt.state, DownloadState::Completed | DownloadState::Failed);
                    let _ = handle.emit("download-progress", evt.clone());
                    if terminal && notified.insert(evt.id.clone()) {
                        let name = notify_db
                            .list_downloads(500)
                            .ok()
                            .and_then(|items| items.into_iter().find(|i| i.id == evt.id))
                            .map(|i| i.filename)
                            .unwrap_or_else(|| "Download".to_string());
                        let (title, body) = if evt.state == DownloadState::Completed {
                            ("Download complete", name)
                        } else {
                            ("Download failed", evt.error.clone().unwrap_or(name))
                        };
                        let _ = handle
                            .notification()
                            .builder()
                            .title(title)
                            .body(body)
                            .show();
                    }
                }
            });

            // Clipboard monitor: poll OS clipboard only while the user
            // enabled it in settings; emit each newly copied URL once.
            {
                let handle = app.handle().clone();
                let settings_arc = settings_arc.clone();
                tauri::async_runtime::spawn(async move {
                    let mut last_text = String::new();
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                        if !settings_arc.read().await.clipboard_monitor {
                            continue;
                        }
                        if let Ok(text) = handle.clipboard().read_text() {
                            if text != last_text {
                                last_text = text.clone();
                                for url in krb_core::clipboard::detect_download_urls(&text, false) {
                                    let _ = handle.emit("clipboard-download-url", url);
                                }
                            }
                        }
                    }
                });
            }

            app.manage(AppState {
                db,
                engine,
                settings: settings_arc,
                settings_path,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            enqueue_download,
            pause_download,
            resume_download,
            cancel_download,
            check_for_update,
            detect_clipboard_urls,
            delete_download,
            list_downloads,
            list_media,
            probe_media_file,
            convert_media,
            backup_database,
            start_browser_handoff,
            migrate_legacy_python,
        ])
        .run(tauri::generate_context!())
        .expect("Error while running KRB-DOWNLOADER");
}
