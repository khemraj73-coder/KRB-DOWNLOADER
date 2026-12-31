// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use std::path::Path;

/// Categorize a filename matching the Python v0.5 rules plus extended media formats.
pub fn categorise(filename: &str) -> &'static str {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some(
            "pdf" | "doc" | "docx" | "odt" | "txt" | "rtf" | "xls" | "xlsx" | "ppt" | "pptx"
            | "csv" | "md" | "epub",
        ) => "Documents",
        Some("jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "bmp" | "tiff" | "avif") => {
            "Images"
        }
        Some("mp4" | "mkv" | "mov" | "avi" | "webm" | "mpeg" | "mpg" | "ts" | "m4v" | "flv") => {
            "Video"
        }
        Some("mp3" | "wav" | "flac" | "m4a" | "ogg" | "opus" | "aac" | "wma") => "Audio",
        Some("zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" | "zst") => "Archives",
        Some("exe" | "msi" | "msix" | "dmg" | "pkg" | "deb" | "rpm" | "appimage" | "apk" | "aab") => {
            "Programs"
        }
        Some("srt" | "ass" | "ssa" | "vtt") => "Subtitles",
        _ => "Other",
    }
}

pub fn is_media_file(filename: &str) -> bool {
    matches!(categorise(filename), "Video" | "Audio")
}
