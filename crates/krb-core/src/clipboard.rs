// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

//! Clipboard URL detection helper (Python clipboard-monitor parity, pure part).
//!
//! Extracts candidate download URLs from arbitrary clipboard text. Reading
//! the OS clipboard itself is platform/UI work (the desktop shell owns it);
//! this helper is the testable detection step: find URLs, strip surrounding
//! prose punctuation, validate them with the same rules as manual enqueue,
//! and de-duplicate while preserving order.

use crate::security::validate_download_url;

const SCHEMES: [&str; 4] = ["https://", "http://", "ftps://", "ftp://"];
const MAX_CLIPBOARD_CHARS: usize = 64 * 1024;
const MAX_URLS: usize = 32;

/// Trim prose punctuation that commonly wraps a pasted URL, e.g.
/// `(see https://example.org/a.zip).` -> `https://example.org/a.zip`.
fn trim_candidate(raw: &str) -> &str {
    let mut s = raw.trim();
    loop {
        let before = s;
        s = s.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '"', '>', '»']);
        // Drop a closing bracket only when it is unbalanced in the candidate.
        for (open, close) in [('(', ')'), ('[', ']'), ('{', '}')] {
            if s.ends_with(close) && s.matches(close).count() > s.matches(open).count() {
                s = &s[..s.len() - close.len_utf8()];
            }
        }
        if s == before {
            return s;
        }
    }
}

/// Detect validated, de-duplicated download URLs in clipboard text.
///
/// Plain `ftp://` URLs are only returned when `allow_plain_ftp` is true,
/// matching enqueue policy. URLs with embedded credentials are rejected by
/// the shared validator and never returned.
pub fn detect_download_urls(text: &str, allow_plain_ftp: bool) -> Vec<String> {
    let bounded: String = text.chars().take(MAX_CLIPBOARD_CHARS).collect();
    let lower = bounded.to_ascii_lowercase();
    let mut found: Vec<String> = Vec::new();
    let mut search_from = 0usize;
    while search_from < lower.len() && found.len() < MAX_URLS {
        // Earliest next scheme occurrence at or after search_from.
        let mut best: Option<usize> = None;
        for scheme in SCHEMES {
            if let Some(pos) = lower[search_from..].find(scheme) {
                let abs = search_from + pos;
                best = Some(best.map_or(abs, |b: usize| b.min(abs)));
            }
        }
        let Some(start) = best else { break };
        // Candidate runs until whitespace or a quote/angle delimiter.
        let rest = &bounded[start..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`'))
            .unwrap_or(rest.len());
        let candidate = trim_candidate(&rest[..end]);
        search_from = start + end.max(1);
        if candidate.is_empty() {
            continue;
        }
        if let Ok(parsed) = validate_download_url(candidate, allow_plain_ftp) {
            let url = parsed.to_string();
            if !found.contains(&url) {
                found.push(url);
            }
        }
    }
    found
}

/// Convenience for the common single-URL clipboard prompt.
pub fn first_download_url(text: &str, allow_plain_ftp: bool) -> Option<String> {
    detect_download_urls(text, allow_plain_ftp)
        .into_iter()
        .next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_url_from_prose_and_strips_punctuation() {
        let text = "Download this (https://example.org/files/app.zip). Thanks!";
        assert_eq!(
            detect_download_urls(text, false),
            vec!["https://example.org/files/app.zip".to_string()]
        );
    }

    #[test]
    fn dedupes_preserves_order_and_handles_multiple() {
        let text =
            "https://a.example/1.bin then http://b.example/2.bin and https://a.example/1.bin again";
        assert_eq!(
            detect_download_urls(text, false),
            vec![
                "https://a.example/1.bin".to_string(),
                "http://b.example/2.bin".to_string()
            ]
        );
    }

    #[test]
    fn plain_ftp_requires_opt_in_ftps_always_ok() {
        let text = "ftp://files.example/a.zip ftps://files.example/b.zip";
        assert_eq!(
            detect_download_urls(text, false),
            vec!["ftps://files.example/b.zip".to_string()]
        );
        assert_eq!(detect_download_urls(text, true).len(), 2);
    }

    #[test]
    fn rejects_credentials_and_non_urls() {
        assert!(detect_download_urls("no links here, just text", false).is_empty());
        assert!(detect_download_urls("https://user:pass@example.org/a.zip", false).is_empty());
        assert!(detect_download_urls("javascript://example.org/a", false).is_empty());
        assert_eq!(
            first_download_url("  https://example.org/x.m3u8  ", false).as_deref(),
            Some("https://example.org/x.m3u8")
        );
    }

    #[test]
    fn keeps_balanced_parentheses_in_path() {
        let text = "https://example.org/file(1).zip";
        assert_eq!(
            detect_download_urls(text, false),
            vec!["https://example.org/file(1).zip".to_string()]
        );
    }
}
