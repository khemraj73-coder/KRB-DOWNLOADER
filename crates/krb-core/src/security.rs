// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

use crate::error::{KrbError, KrbResult};
use crate::model::ConflictPolicy;
use std::path::{Component, Path, PathBuf};
use url::Url;

const MAX_URL_LEN: usize = 8192;
const RESERVED_HEADERS: &[&str] = &[
    "host",
    "range",
    "if-range",
    "content-length",
    "transfer-encoding",
];
const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Validate a download URL against allowed schemes and control characters.
pub fn validate_download_url(raw: &str, allow_plain_ftp: bool) -> KrbResult<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_URL_LEN {
        return Err(KrbError::InvalidUrl(
            "URL is empty or exceeds 8192 characters".into(),
        ));
    }
    if trimmed
        .chars()
        .any(|c| (c as u32) < 32 || (c as u32) == 127)
    {
        return Err(KrbError::SecurityViolation(
            "URL contains control characters".into(),
        ));
    }
    let parsed = Url::parse(trimmed).map_err(|e| KrbError::InvalidUrl(e.to_string()))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(KrbError::SecurityViolation(
            "Embedded credentials in URLs are not allowed".into(),
        ));
    }
    let scheme = parsed.scheme().to_ascii_lowercase();
    match scheme.as_str() {
        "http" | "https" | "ftps" => {}
        "ftp" if allow_plain_ftp => {}
        "ftp" => {
            return Err(KrbError::SecurityViolation(
                "Plain FTP is disabled by default; enable explicit opt-in".into(),
            ))
        }
        other => {
            return Err(KrbError::Unsupported(format!(
                "Unsupported URL scheme: {other}"
            )));
        }
    }
    if parsed.host_str().is_none() {
        return Err(KrbError::InvalidUrl("URL must include a hostname".into()));
    }
    Ok(parsed)
}

/// Validate a single custom HTTP header (`Name: Value`), rejecting reserved headers & CRLF.
pub fn validate_custom_header(raw: &str) -> KrbResult<(String, String)> {
    let (name_raw, val_raw) = raw
        .split_once(':')
        .ok_or_else(|| KrbError::InvalidUrl("Header must be formatted as 'Name: Value'".into()))?;
    let name = name_raw.trim();
    let val = val_raw.trim();
    if name.is_empty()
        || RESERVED_HEADERS.contains(&name.to_ascii_lowercase().as_str())
        || val.contains('\r')
        || val.contains('\n')
        || name.contains('\r')
        || name.contains('\n')
    {
        return Err(KrbError::SecurityViolation(format!(
            "Invalid or reserved HTTP header: '{name}'"
        )));
    }
    Ok((name.to_string(), val.to_string()))
}

/// Validate exact Chrome/Edge (`chrome-extension://`) or Firefox (`moz-extension://`) origin.
pub fn validate_extension_origin(origin: &str) -> KrbResult<String> {
    let trimmed = origin.trim().trim_end_matches('/');
    let valid_chrome = trimmed.starts_with("chrome-extension://")
        && trimmed.len() > "chrome-extension://".len()
        && !trimmed["chrome-extension://".len()..].contains('/');
    let valid_moz = trimmed.starts_with("moz-extension://")
        && trimmed.len() > "moz-extension://".len()
        && !trimmed["moz-extension://".len()..].contains('/');
    if valid_chrome || valid_moz {
        Ok(trimmed.to_string())
    } else {
        Err(KrbError::InvalidUrl(
            "Enter an exact Chrome or Firefox extension origin".into(),
        ))
    }
}

/// Validate a proxy URL (rejects embedded credentials).
pub fn validate_proxy_url(raw: &str) -> KrbResult<Url> {
    let parsed = Url::parse(raw.trim()).map_err(|e| KrbError::InvalidUrl(e.to_string()))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(KrbError::SecurityViolation(
            "Proxy URLs containing embedded credentials are rejected".into(),
        ));
    }
    match parsed.scheme().to_ascii_lowercase().as_str() {
        "http" | "https" | "socks5" | "socks5h" => Ok(parsed),
        other => Err(KrbError::Unsupported(format!(
            "Unsupported proxy scheme: {other}"
        ))),
    }
}

/// Returns true if a URL is safe to store in persistent SQLite history.
pub fn is_history_safe_url(raw: &str) -> bool {
    if raw.len() > MAX_URL_LEN || raw.contains('?') || raw.contains('#') {
        return false;
    }
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    let scheme = parsed.scheme().to_ascii_lowercase();
    // ftp/ftps included so queued FTP jobs survive restart restore; plain
    // FTP still requires explicit opt-in at enqueue time, and credential-
    // or query-bearing URLs are never persisted regardless of scheme.
    matches!(scheme.as_str(), "http" | "https" | "ftp" | "ftps")
        && parsed.host_str().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.query().is_none()
        && parsed.fragment().is_none()
}

/// Produce a redacted origin+path representation for logs/UI.
pub fn redact_url(raw: &str) -> String {
    let Ok(mut parsed) = Url::parse(raw) else {
        return "<invalid-url>".into();
    };
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    parsed.set_query(None);
    parsed.set_fragment(None);
    parsed.to_string()
}

/// Sanitize a filename to prevent path traversal, invalid characters, and Windows reserved names.
pub fn safe_filename(input: &str) -> String {
    let base = input
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("download.bin")
        .trim();
    let mut cleaned: String = base
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 32
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    cleaned = cleaned.trim_matches(['.', ' ']).to_string();
    if cleaned.is_empty() {
        cleaned = "download.bin".into();
    }
    if cleaned.len() > 180 {
        let mut end = 180;
        while !cleaned.is_char_boundary(end) {
            end -= 1;
        }
        cleaned.truncate(end);
    }
    let stem = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    if WINDOWS_RESERVED.contains(&stem.as_str()) {
        cleaned = format!("_{cleaned}");
    }
    cleaned
}

/// Ensure a resolved path stays strictly inside `base_dir` (no `..` escape).
pub fn safe_join(base_dir: &Path, filename: &str) -> KrbResult<PathBuf> {
    let clean = safe_filename(filename);
    let candidate = Path::new(&clean);
    if candidate
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(KrbError::SecurityViolation(
            "Filename attempts path traversal".into(),
        ));
    }
    Ok(base_dir.join(candidate))
}

/// Resolve destination path according to `ConflictPolicy` (`rename`, `overwrite`, or `skip`).
/// Returns `Ok(None)` when policy is `Skip` and destination already exists.
pub fn resolve_conflict_path(
    dest_dir: &Path,
    filename: &str,
    policy: ConflictPolicy,
) -> KrbResult<Option<PathBuf>> {
    let initial = safe_join(dest_dir, filename)?;
    if !initial.exists() {
        return Ok(Some(initial));
    }
    match policy {
        ConflictPolicy::Overwrite => Ok(Some(initial)),
        ConflictPolicy::Skip => Ok(None),
        ConflictPolicy::Rename => {
            let stem = initial
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "download".into());
            let ext = initial
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            for n in 1..=10_000 {
                let candidate = dest_dir.join(format!("{stem} ({n}){ext}"));
                if !candidate.exists() {
                    return Ok(Some(candidate));
                }
            }
            Err(KrbError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "Could not find unique filename after 10000 attempts",
            )))
        }
    }
}

/// Refuse symlinks on partial or destination file writes.
pub fn refuse_symlink(path: &Path) -> KrbResult<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(KrbError::SecurityViolation(format!(
            "Refusing to write through symlink: {}",
            path.display()
        ))),
        Ok(meta) if meta.is_dir() => Err(KrbError::SecurityViolation(format!(
            "Destination path is a directory: {}",
            path.display()
        ))),
        _ => Ok(()),
    }
}

/// Returns true if two URLs share identical scheme, host, and effective port.
pub fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme().eq_ignore_ascii_case(b.scheme())
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_embedded_credentials_and_plain_ftp_by_default() {
        assert!(validate_download_url("https://example.org/file.zip", false).is_ok());
        assert!(validate_download_url("https://user:pass@example.org/file.zip", false).is_err());
        assert!(validate_download_url("ftp://files.example.org/file.zip", false).is_err());
        assert!(validate_download_url("ftp://files.example.org/file.zip", true).is_ok());
    }

    #[test]
    fn blocks_reserved_headers_and_crlf() {
        assert!(validate_custom_header("X-Custom: ok").is_ok());
        assert!(validate_custom_header("Host: evil.com").is_err());
        assert!(validate_custom_header("Range: bytes=0-1").is_err());
        assert!(validate_custom_header("X-Bad: a\r\nb").is_err());
    }

    #[test]
    fn sanitizes_windows_reserved_and_traversal() {
        assert_eq!(safe_filename("../../secret?.txt"), "secret_.txt");
        assert_eq!(safe_filename("CON.txt"), "_CON.txt");
        assert_eq!(safe_filename("   "), "download.bin");
    }

    #[test]
    fn validates_exact_extension_origins() {
        assert!(validate_extension_origin("chrome-extension://abcdefghijklmnop").is_ok());
        assert!(validate_extension_origin("moz-extension://1234-5678").is_ok());
        assert!(validate_extension_origin("https://evil.example").is_err());
    }
}
