// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use krb_core::config::{resolve_data_dir, AppSettings};
use krb_core::model::{DownloadItem, MediaItem, QueuePriority};
use krb_core::security::validate_extension_origin;
use krb_engine::client::ClientOptions;
use krb_engine::loopback::{generate_pairing_token, spawn_loopback_server};
use krb_engine::DownloadEngine;
use krb_media::ffmpeg::{ConversionRequest, FfmpegJob};
use krb_media::probe::{probe_media, MediaMetadata};
use krb_storage::{load_settings, migrate_python_data, save_settings, Database, MigrationReport};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};
use tokio::sync::{mpsc, RwLock};
use tokio_util::sync::CancellationToken;

pub struct AppState {
    pub db: Database,
    pub engine: Arc<DownloadEngine>,
    pub settings: Arc<RwLock<AppSettings>>,
    pub settings_path: PathBuf,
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
    state.engine.set_speed_limit(new_settings.speed_limit_bps).await;
    *state.settings.write().await = new_settings.clone();
    Ok(new_settings)
}

#[tauri::command]
async fn enqueue_download(
    state: State<'_, AppState>,
    url: String,
    filename: Option<String>,
    dest_dir: Option<String>,
    segments: Option<u8>,
    expected_sha256: Option<String>,
) -> Result<DownloadItem, String> {
    let settings = state.settings.read().await.clone();
    let dir = dest_dir.unwrap_or(settings.download_directory);
    let segs = segments.unwrap_or(settings.segments);
    state
        .engine
        .enqueue(
            &url,
            &dir,
            filename.as_deref(),
            QueuePriority::Normal,
            segs,
            expected_sha256,
            Vec::new(),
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
    state
        .db
        .backup_to(dest_path)
        .map_err(|e| e.to_string())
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
    *state.settings.write().await = settings;
    Ok(report)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt::init();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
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

            let mut rx = engine.subscribe();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Ok(evt) = rx.recv().await {
                    let _ = handle.emit("download-progress", evt);
                }
            });

            app.manage(AppState {
                db,
                engine,
                settings: Arc::new(RwLock::new(settings)),
                settings_path,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            enqueue_download,
            pause_download,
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
