// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! URL, filename and header helpers shared by the engine and the UI.
use crate::{Error, Result};
use percent_encoding::percent_decode_str;
use std::path::{Path, PathBuf};
use url::Url;

const MAX_URL_LEN: usize = 8192;
const MAX_NAME_LEN: usize = 200;

/// Parse and validate a user supplied download URL (http/https only).
pub fn validate_url(raw: &str) -> Result<Url> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > MAX_URL_LEN || raw.chars().any(|c| c.is_control()) {
        return Err(Error::InvalidUrl(
            "empty, too long or contains control characters".into(),
        ));
    }
    let url = Url::parse(raw).map_err(|e| Error::InvalidUrl(e.to_string()))?;
    match url.scheme() {
        "http" | "https" => {}
        other => return Err(Error::InvalidUrl(format!("unsupported scheme {other}"))),
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(Error::InvalidUrl("missing host".into()));
    }
    Ok(url)
}

/// A URL safe to show or store: no user info, no query, no fragment.
pub fn redact_url(url: &Url) -> String {
    let mut clean = url.clone();
    let _ = clean.set_username("");
    let _ = clean.set_password(None);
    clean.set_query(None);
    clean.set_fragment(None);
    clean.to_string()
}

/// Whether the URL carries secrets (credentials or a signed query) and must not be stored.
pub fn url_has_secrets(url: &Url) -> bool {
    !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
}

/// Make a remote-supplied name safe for every desktop file system.
pub fn safe_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let mut out: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    out = out.trim().trim_end_matches(['.', ' ']).to_string();
    while out.starts_with('.') {
        out.remove(0);
    }
    let stem_upper = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem_upper.as_str()) {
        out.insert(0, '_');
    }
    if out.chars().count() > MAX_NAME_LEN {
        let ext = Path::new(&out)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_string();
        let keep = MAX_NAME_LEN.saturating_sub(ext.chars().count() + 1);
        let stem: String = out.chars().take(keep).collect();
        out = if ext.is_empty() || ext.chars().count() > 16 {
            out.chars().take(MAX_NAME_LEN).collect()
        } else {
            format!("{stem}.{ext}")
        };
    }
    if out.is_empty() {
        "download".into()
    } else {
        out
    }
}

/// Last path segment of the URL, percent-decoded and sanitised.
pub fn filename_from_url(url: &Url) -> String {
    let last = url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .unwrap_or("");
    let decoded = percent_decode_str(last).decode_utf8_lossy();
    safe_filename(&decoded)
}

/// Extract a filename from a Content-Disposition header (RFC 6266, incl. filename*).
pub fn filename_from_disposition(header: &str) -> Option<String> {
    let mut plain = None;
    for part in header.split(';').map(str::trim) {
        let lower = part.to_ascii_lowercase();
        if let Some(value) = lower.strip_prefix("filename*=").map(|_| &part[10..]) {
            // filename*=UTF-8''name%20here
            let value = value.trim().trim_matches('"');
            let encoded = value.split("''").nth(1).unwrap_or(value);
            let decoded = percent_decode_str(encoded).decode_utf8_lossy().to_string();
            if !decoded.trim().is_empty() {
                return Some(safe_filename(&decoded));
            }
        } else if lower.starts_with("filename=") {
            let value = part[9..].trim().trim_matches('"');
            if !value.is_empty() {
                plain = Some(safe_filename(value));
            }
        }
    }
    plain
}

/// Pick a non-existing path: `name.ext`, `name (1).ext`, `name (2).ext`, ...
/// Also avoids names whose `.krbpart` sidecar already belongs to another download.
pub fn resolve_conflict(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !taken(&candidate) {
        return candidate;
    }
    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let ext = path.extension().and_then(|s| s.to_str());
    for n in 1..10_000 {
        let name = match ext {
            Some(ext) => format!("{stem} ({n}).{ext}"),
            None => format!("{stem} ({n})"),
        };
        let candidate = dir.join(name);
        if !taken(&candidate) {
            return candidate;
        }
    }
    dir.join(format!(
        "{stem}-{}",
        chrono::Local::now().timestamp_millis()
    ))
}

fn taken(path: &Path) -> bool {
    path.exists() || part_path(path).exists()
}

/// Sidecar file holding the bytes while a download is in progress.
pub fn part_path(final_path: &Path) -> PathBuf {
    let mut s = final_path.as_os_str().to_owned();
    s.push(".krbpart");
    PathBuf::from(s)
}

/// Sidecar JSON holding the resumable segment state.
pub fn state_path(final_path: &Path) -> PathBuf {
    let mut s = final_path.as_os_str().to_owned();
    s.push(".krbstate.json");
    PathBuf::from(s)
}

/// Find http(s) links in free text (clipboard capture, pasted lists).
pub fn extract_urls(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for token in
        text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '`'))
    {
        let lower = token.to_ascii_lowercase();
        let start = lower.find("https://").or_else(|| lower.find("http://"));
        let Some(start) = start else { continue };
        let candidate = token[start..].trim_end_matches(['.', ',', ';', ')', ']', '}', '!', '?']);
        if let Ok(url) = validate_url(candidate) {
            let s = url.to_string();
            if !found.contains(&s) {
                found.push(s);
            }
        }
    }
    found
}

/// Heuristic used by clipboard capture: does the link look like a file download?
pub fn looks_like_download(url: &str) -> bool {
    let Ok(url) = validate_url(url) else {
        return false;
    };
    let name = filename_from_url(&url).to_ascii_lowercase();
    match name.rsplit_once('.') {
        Some((_, ext)) => {
            !matches!(ext, "html" | "htm" | "php" | "asp" | "aspx" | "jsp") && ext.len() <= 8
        }
        None => false,
    }
}

/// Validate a custom request header. Hop-by-hop and connection-level headers are refused.
pub fn validate_header(name: &str, value: &str) -> Result<()> {
    let n = name.trim();
    if n.is_empty()
        || !n
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_!#$%&'*+.^`|~".contains(&b))
    {
        return Err(Error::InvalidHeader(format!("bad name {n:?}")));
    }
    if value.chars().any(|c| c == '\r' || c == '\n' || c == '\0') || value.len() > 8192 {
        return Err(Error::InvalidHeader(format!("bad value for {n}")));
    }
    let lower = n.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "host"
            | "content-length"
            | "transfer-encoding"
            | "connection"
            | "range"
            | "te"
            | "upgrade"
            | "keep-alive"
    ) {
        return Err(Error::InvalidHeader(format!(
            "{n} is managed by the downloader"
        )));
    }
    Ok(())
}

/// Write `bytes` to `path` atomically (temp file + rename).
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".tmp{}", std::process::id()));
    let tmp = PathBuf::from(tmp);
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_validated() {
        assert!(validate_url("https://example.com/a.zip").is_ok());
        assert!(validate_url("  http://example.com/  ").is_ok());
        assert!(validate_url("ftp://example.com/a").is_err());
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("https://exa\nmple.com").is_err());
        assert!(validate_url("").is_err());
    }

    #[test]
    fn filenames_are_sanitised() {
        assert_eq!(safe_filename("../../etc/passwd"), "passwd");
        assert_eq!(safe_filename("..\\..\\boot.ini"), "boot.ini");
        assert_eq!(safe_filename("a<b>c:d.txt"), "a_b_c_d.txt");
        assert_eq!(safe_filename("CON.txt"), "_CON.txt");
        assert_eq!(safe_filename("..."), "download");
        assert_eq!(safe_filename(".hidden"), "hidden");
        let long = format!("{}.mp4", "x".repeat(400));
        let s = safe_filename(&long);
        assert!(s.ends_with(".mp4") && s.chars().count() <= 200);
    }

    #[test]
    fn disposition_parsing() {
        assert_eq!(
            filename_from_disposition("attachment; filename=\"report.pdf\"").as_deref(),
            Some("report.pdf")
        );
        assert_eq!(
            filename_from_disposition(
                "attachment; filename=x.bin; filename*=UTF-8''%E0%A4%A8%E0%A5%87.txt"
            )
            .as_deref(),
            Some("ने.txt")
        );
        assert_eq!(filename_from_disposition("inline").as_deref(), None);
        assert_eq!(
            filename_from_disposition("attachment; filename=\"../x.sh\"").as_deref(),
            Some("x.sh")
        );
    }

    #[test]
    fn url_names_and_redaction() {
        let u = validate_url("https://user:pw@example.com/dir/My%20File.zip?token=abc#x").unwrap();
        assert_eq!(filename_from_url(&u), "My File.zip");
        assert_eq!(redact_url(&u), "https://example.com/dir/My%20File.zip");
        assert!(url_has_secrets(&u));
        assert!(!url_has_secrets(
            &validate_url("https://example.com/a").unwrap()
        ));
    }

    #[test]
    fn conflicts_get_numbered() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), b"1").unwrap();
        std::fs::write(dir.path().join("a (1).txt.krbpart"), b"").unwrap();
        assert_eq!(
            resolve_conflict(dir.path(), "a.txt"),
            dir.path().join("a (2).txt")
        );
        assert_eq!(
            resolve_conflict(dir.path(), "b.txt"),
            dir.path().join("b.txt")
        );
    }

    #[test]
    fn extracting_urls() {
        let text = "see https://a.com/x.zip, and (http://b.org/y.iso) plus https://a.com/x.zip again ftp://no";
        assert_eq!(
            extract_urls(text),
            vec!["https://a.com/x.zip", "http://b.org/y.iso"]
        );
        assert!(looks_like_download("https://a.com/file.iso"));
        assert!(!looks_like_download("https://a.com/page.html"));
        assert!(!looks_like_download("https://a.com/"));
    }

    #[test]
    fn headers_validated() {
        assert!(validate_header("Referer", "https://a.com").is_ok());
        assert!(validate_header("X-Evil", "a\r\nInjected: 1").is_err());
        assert!(validate_header("Host", "a").is_err());
        assert!(validate_header("Bad Name", "a").is_err());
    }
}
