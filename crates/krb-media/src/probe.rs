// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use krb_core::error::{KrbError, KrbResult};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaMetadata {
    pub path: String,
    pub format_name: Option<String>,
    pub duration_seconds: Option<f64>,
    pub size_bytes: u64,
    pub bit_rate: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_tracks: usize,
    pub subtitle_tracks: usize,
}

/// Inspect a media file using `ffprobe -of json`. Never executes the file itself.
pub async fn probe_media(path: impl AsRef<Path>) -> KrbResult<MediaMetadata> {
    let target = path.as_ref();
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(target)
        .output()
        .await
        .map_err(|e| KrbError::Media(format!("Failed to invoke ffprobe: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(KrbError::Media(format!("ffprobe failed: {stderr}")));
    }

    let val: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let format = &val["format"];
    let duration_seconds = format["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok());
    let size_bytes = format["size"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let bit_rate = format["bit_rate"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok());
    let format_name = format["format_name"].as_str().map(|s| s.to_string());

    let mut width = None;
    let mut height = None;
    let mut video_codec = None;
    let mut audio_codec = None;
    let mut audio_tracks = 0usize;
    let mut subtitle_tracks = 0usize;

    if let Some(streams) = val["streams"].as_array() {
        for s in streams {
            match s["codec_type"].as_str() {
                Some("video") if video_codec.is_none() => {
                    video_codec = s["codec_name"].as_str().map(|v| v.to_string());
                    width = s["width"].as_u64().map(|v| v as u32);
                    height = s["height"].as_u64().map(|v| v as u32);
                }
                Some("audio") => {
                    audio_tracks += 1;
                    if audio_codec.is_none() {
                        audio_codec = s["codec_name"].as_str().map(|v| v.to_string());
                    }
                }
                Some("subtitle") => subtitle_tracks += 1,
                _ => {}
            }
        }
    }

    Ok(MediaMetadata {
        path: target.to_string_lossy().to_string(),
        format_name,
        duration_seconds,
        size_bytes,
        bit_rate,
        width,
        height,
        video_codec,
        audio_codec,
        audio_tracks,
        subtitle_tracks,
    })
}
