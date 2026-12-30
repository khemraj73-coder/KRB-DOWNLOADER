// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Deterministic file categories (same rules as the Python v0.x app); user rules win.
use std::collections::BTreeMap;

pub const OTHER: &str = "Other";

pub fn default_rules() -> Vec<(String, Vec<String>)> {
    let rules: [(&str, &[&str]); 6] = [
        (
            "Documents",
            &[
                "pdf", "doc", "docx", "odt", "txt", "rtf", "xls", "xlsx", "ppt", "pptx", "csv",
                "epub",
            ],
        ),
        (
            "Images",
            &[
                "jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "tiff", "heic", "avif",
            ],
        ),
        ("Video", &["mp4", "mkv", "mov", "avi", "webm", "m4v", "ts"]),
        (
            "Audio",
            &["mp3", "wav", "flac", "m4a", "ogg", "opus", "aac"],
        ),
        (
            "Archives",
            &["zip", "7z", "rar", "tar", "gz", "bz2", "xz", "zst", "iso"],
        ),
        (
            "Programs",
            &[
                "exe", "msi", "msix", "dmg", "deb", "rpm", "apk", "appimage", "pkg",
            ],
        ),
    ];
    rules
        .iter()
        .map(|(c, e)| (c.to_string(), e.iter().map(|s| s.to_string()).collect()))
        .collect()
}

/// Categorise by extension. `user_rules` (category -> extensions) are checked first.
pub fn categorise(filename: &str, user_rules: &BTreeMap<String, Vec<String>>) -> String {
    let ext = match filename.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
        _ => return OTHER.into(),
    };
    let norm = |e: &String| e.trim_start_matches('.').to_ascii_lowercase();
    for (cat, exts) in user_rules {
        if exts.iter().any(|e| norm(e) == ext) {
            return cat.clone();
        }
    }
    for (cat, exts) in default_rules() {
        if exts.contains(&ext) {
            return cat;
        }
    }
    OTHER.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn categories() {
        let none = BTreeMap::new();
        assert_eq!(categorise("a.PDF", &none), "Documents");
        assert_eq!(categorise("movie.mkv", &none), "Video");
        assert_eq!(categorise("noext", &none), "Other");
        assert_eq!(categorise(".bashrc", &none), "Other");
        let mut user = BTreeMap::new();
        user.insert("Books".to_string(), vec![".pdf".to_string()]);
        assert_eq!(categorise("a.pdf", &user), "Books");
    }
}
