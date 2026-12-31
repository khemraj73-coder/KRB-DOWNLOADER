// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitleCue {
    pub index: usize,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

fn parse_srt_timestamp(ts: &str) -> Option<i64> {
    let clean = ts.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    let sec_parts: Vec<&str> = parts[2].split('.').collect();
    let s: i64 = sec_parts[0].parse().ok()?;
    let ms: i64 = sec_parts
        .get(1)
        .and_then(|x| x.parse::<i64>().ok())
        .unwrap_or(0);
    Some(((h * 3600) + (m * 60) + s) * 1000 + ms)
}

/// Parse an SRT subtitle file into structured cues.
pub fn parse_srt(content: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    for block in content.replace("\r\n", "\n").split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        if lines.len() < 3 {
            continue;
        }
        let idx = lines[0].trim().parse::<usize>().unwrap_or(cues.len() + 1);
        let Some((start_s, end_s)) = lines[1].split_once("-->") else {
            continue;
        };
        if let (Some(start_ms), Some(end_ms)) = (parse_srt_timestamp(start_s), parse_srt_timestamp(end_s)) {
            cues.push(SubtitleCue {
                index: idx,
                start_ms,
                end_ms,
                text: lines[2..].join("\n"),
            });
        }
    }
    cues
}

/// Apply a positive or negative synchronization delay (in milliseconds) to subtitle cues.
pub fn shift_subtitle_delay(cues: &mut [SubtitleCue], delay_ms: i64) {
    for cue in cues.iter_mut() {
        cue.start_ms = (cue.start_ms + delay_ms).max(0);
        cue.end_ms = (cue.end_ms + delay_ms).max(cue.start_ms);
    }
}
