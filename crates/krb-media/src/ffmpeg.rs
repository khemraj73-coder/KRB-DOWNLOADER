// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

//! Cancellable async FFmpeg runner with LGPL-safe defaults.
//! Uses explicit argument arrays (never shell string interpolation) to prevent command injection.

use krb_core::error::{KrbError, KrbResult};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionRequest {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub resolution: Option<String>,
    pub bitrate_kbps: Option<u32>,
    pub trim_start_secs: Option<f64>,
    pub trim_end_secs: Option<f64>,
    pub extract_audio_only: bool,
}

pub struct FfmpegJob;

impl FfmpegJob {
    /// Run a media conversion/trim/audio-extraction job safely with cancellation support.
    pub async fn run(req: &ConversionRequest, cancel: CancellationToken) -> KrbResult<PathBuf> {
        let mut cmd = Command::new("ffmpeg");
        cmd.arg("-y");
        if let Some(start) = req.trim_start_secs.filter(|v| *v >= 0.0) {
            cmd.args(["-ss", &format!("{start:.3}")]);
        }
        cmd.arg("-i").arg(&req.input_path);
        if let Some(end) = req.trim_end_secs.filter(|v| *v > 0.0) {
            cmd.args(["-to", &format!("{end:.3}")]);
        }

        if req.extract_audio_only {
            cmd.arg("-vn");
            let ac = req.audio_codec.as_deref().unwrap_or("aac");
            cmd.args(["-c:a", ac]);
        } else {
            // Default to LGPL-friendly mpeg4 if caller did not pick a codec.
            let vc = req.video_codec.as_deref().unwrap_or("mpeg4");
            cmd.args(["-c:v", vc]);
            let ac = req.audio_codec.as_deref().unwrap_or("aac");
            cmd.args(["-c:a", ac]);
            if let Some(res) = req.resolution.as_deref().filter(|s| !s.is_empty()) {
                cmd.args(["-s", res]);
            }
        }

        if let Some(kbps) = req.bitrate_kbps.filter(|&b| b > 0) {
            cmd.args(["-b:v", &format!("{kbps}k")]);
        }

        cmd.arg(&req.output_path);

        let mut child = cmd
            .spawn()
            .map_err(|e| KrbError::Media(format!("Failed to launch ffmpeg: {e}")))?;

        let status = tokio::select! {
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                return Err(KrbError::Cancelled);
            }
            res = child.wait() => {
                res.map_err(|e| KrbError::Media(format!("FFmpeg process error: {e}")))?
            }
        };

        if !status.success() {
            return Err(KrbError::Media(format!(
                "FFmpeg exited with status {:?}",
                status.code()
            )));
        }
        Ok(req.output_path.clone())
    }

    /// Extract a JPEG thumbnail at `timestamp_secs`.
    pub async fn extract_thumbnail(
        input_path: &PathBuf,
        output_path: &PathBuf,
        timestamp_secs: f64,
    ) -> KrbResult<PathBuf> {
        let output = Command::new("ffmpeg")
            .args(["-y", "-ss", &format!("{:.3}", timestamp_secs.max(0.0))])
            .arg("-i")
            .arg(input_path)
            .args(["-frames:v", "1", "-q:v", "3"])
            .arg(output_path)
            .output()
            .await
            .map_err(|e| KrbError::Media(format!("Failed to invoke ffmpeg thumbnail: {e}")))?;
        if !output.status.success() {
            return Err(KrbError::Media("Thumbnail extraction failed".into()));
        }
        Ok(output_path.clone())
    }
}
