// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

use clap::{Parser, Subcommand, ValueEnum};
use krb_core::bandwidth::TokenBucket;
use krb_core::config::resolve_data_dir;
use krb_core::model::ConflictPolicy;
use krb_core::security::{
    resolve_conflict_path, safe_filename, validate_custom_header, validate_download_url,
};
use krb_engine::client::{build_http_client, ClientOptions};
use krb_engine::protocols::ftp::download_ftp;
use krb_engine::protocols::hls::download_hls;
use krb_engine::segmented::{download_http, TransferOptions};
use krb_media::probe::probe_media;
use krb_storage::{migrate_python_data, save_settings, Database};
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
enum CliProtocol {
    Auto,
    Http,
    Hls,
    Ftp,
    Ftps,
}

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
enum CliConflict {
    Rename,
    Overwrite,
    Skip,
}

impl From<CliConflict> for ConflictPolicy {
    fn from(c: CliConflict) -> Self {
        match c {
            CliConflict::Rename => ConflictPolicy::Rename,
            CliConflict::Overwrite => ConflictPolicy::Overwrite,
            CliConflict::Skip => ConflictPolicy::Skip,
        }
    }
}

#[derive(Parser)]
#[command(
    name = "krb-downloader",
    version,
    about = "KRB-DOWNLOADER v2.2.0 native Rust CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Download a file over HTTP/HTTPS, FTP (opt-in), FTPS, or finite unencrypted HLS.
    Download {
        url: String,
        #[arg(short, long, default_value = ".")]
        output: PathBuf,
        #[arg(short, long)]
        filename: Option<String>,
        #[arg(long, value_enum, default_value_t = CliProtocol::Auto)]
        protocol: CliProtocol,
        #[arg(long, value_enum, default_value_t = CliConflict::Rename)]
        conflict: CliConflict,
        #[arg(short = 'n', long, default_value_t = 8)]
        segments: u8,
        #[arg(long)]
        sha256: Option<String>,
        #[arg(long)]
        proxy: Option<String>,
        #[arg(long = "header")]
        headers: Vec<String>,
        #[arg(long, default_value_t = 0)]
        speed_limit_bps: u64,
        #[arg(long)]
        allow_plain_ftp: bool,
    },
    /// Inspect media file metadata using ffprobe.
    Probe { path: PathBuf },
    /// Safely migrate legacy Python v0.5 history.db and settings.json (read-only source).
    MigratePython {
        #[arg(long)]
        python_data_dir: PathBuf,
    },
    /// Create a consistent SQLite backup of history.db.
    Backup {
        #[arg(short, long)]
        dest: PathBuf,
    },
    /// Check GitHub for a newer KRB DOWNLOADER release (check-only; never auto-installs).
    CheckUpdate,
    /// Detect downloadable URLs in text (clipboard-monitor helper).
    DetectUrls {
        text: String,
        #[arg(long)]
        allow_plain_ftp: bool,
    },
    /// Show recent download history from the local SQLite database.
    History {
        #[arg(short, long, default_value_t = 50)]
        limit: usize,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();
    let data_dir = resolve_data_dir(None);
    let db_path = data_dir.join("history.db");

    match cli.command {
        Commands::Download {
            url,
            output,
            filename,
            protocol,
            conflict,
            segments,
            sha256,
            proxy,
            headers,
            speed_limit_bps,
            allow_plain_ftp,
        } => {
            let parsed = validate_download_url(&url, allow_plain_ftp)?;
            let scheme = parsed.scheme().to_ascii_lowercase();
            let resolved_protocol = match protocol {
                CliProtocol::Auto => match scheme.as_str() {
                    "ftp" => CliProtocol::Ftp,
                    "ftps" => CliProtocol::Ftps,
                    _ if parsed.path().ends_with(".m3u8") => CliProtocol::Hls,
                    _ => CliProtocol::Http,
                },
                other => other,
            };

            let mut parsed_headers = Vec::new();
            for h in &headers {
                parsed_headers.push(validate_custom_header(h)?);
            }

            let raw_name = filename.unwrap_or_else(|| {
                parsed
                    .path_segments()
                    .and_then(|mut s| s.next_back())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("download.bin")
                    .to_string()
            });
            let safe_name = safe_filename(&raw_name);
            let Some(resolved_path) = resolve_conflict_path(&output, &safe_name, conflict.into())?
            else {
                println!("Skipped (file exists): {safe_name}");
                return Ok(());
            };
            let target_name = resolved_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or(safe_name);

            match resolved_protocol {
                CliProtocol::Ftp | CliProtocol::Ftps => {
                    let path = download_ftp(&url, &output, &target_name, allow_plain_ftp).await?;
                    println!("Completed: {}", path.display());
                }
                CliProtocol::Hls => {
                    let client = build_http_client(&ClientOptions {
                        proxy_url: proxy,
                        custom_headers: parsed_headers,
                        ..Default::default()
                    })?;
                    let path = download_hls(
                        &client,
                        &parsed,
                        &output,
                        &target_name,
                        |done, total, _bytes| {
                            print!("\rSegments: {done}/{total}");
                        },
                    )
                    .await?;
                    println!("\nCompleted HLS: {}", path.display());
                }
                _ => {
                    let client = build_http_client(&ClientOptions {
                        proxy_url: proxy,
                        custom_headers: parsed_headers.clone(),
                        ..Default::default()
                    })?;
                    let opts = TransferOptions {
                        segments,
                        expected_sha256: sha256,
                        custom_headers: parsed_headers,
                        ..Default::default()
                    };
                    let limiter = TokenBucket::new(speed_limit_bps);
                    let (path, _probe) = download_http(
                        &client,
                        &parsed,
                        &output,
                        &target_name,
                        &opts,
                        limiter,
                        CancellationToken::new(),
                        |done, total| {
                            if let Some(t) = total {
                                let pct = (done as f64 / t.max(1) as f64) * 100.0;
                                print!("\rProgress: {pct:5.1}% ({done}/{t} bytes)");
                            } else {
                                print!("\rDownloaded: {done} bytes");
                            }
                        },
                    )
                    .await?;
                    println!("\nCompleted: {}", path.display());
                }
            }
        }
        Commands::Probe { path } => {
            let meta = probe_media(path).await?;
            println!("{}", serde_json::to_string_pretty(&meta)?);
        }
        Commands::MigratePython { python_data_dir } => {
            let db = Database::open(&db_path)?;
            let (settings, report) = migrate_python_data(&python_data_dir, &db)?;
            save_settings(data_dir.join("settings.json"), &settings)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Commands::Backup { dest } => {
            let db = Database::open(&db_path)?;
            db.backup_to(&dest)?;
            println!("Backup saved: {}", dest.display());
        }
        Commands::CheckUpdate => match krb_engine::update_check::check_for_update_current().await {
            Some(info) => println!("{}", serde_json::to_string_pretty(&info)?),
            None => println!("KRB DOWNLOADER is up to date (or update check unavailable)."),
        },
        Commands::DetectUrls {
            text,
            allow_plain_ftp,
        } => {
            for url in krb_core::clipboard::detect_download_urls(&text, allow_plain_ftp) {
                println!("{url}");
            }
        }
        Commands::History { limit } => {
            let db = Database::open(&db_path)?;
            let items = db.list_downloads(limit)?;
            println!("{}", serde_json::to_string_pretty(&items)?);
        }
    }
    Ok(())
}
