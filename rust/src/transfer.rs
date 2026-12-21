//! Shared, validated job descriptors for the unified transfer queue.
//!
//! The scheduler continues to own lifecycle, concurrency, pause, cancellation,
//! and persistence. Protocol adapters consume these descriptors from a job map.
//! Secrets are intentionally excluded: authenticated FTP credentials must be
//! resolved from the OS credential store by an adapter, never embedded in a URL
//! or serialized into queue history.

use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use url::Url;

/// Transfer backend selected for a queue item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    Http,
    Https,
    Ftp,
    Ftps,
    Hls,
    MediaConversion,
}

/// A validated source for a network transfer.
#[derive(Clone, PartialEq, Eq)]
pub struct RemoteSource {
    url: Url,
    kind: TransferKind,
}

impl std::fmt::Debug for RemoteSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RemoteSource")
            .field("kind", &self.kind)
            .field("url", &redacted_url(&self.url))
            .finish()
    }
}

impl RemoteSource {
    /// Parse a supported remote source. Credentials in URLs are always rejected.
    /// FTP remains explicitly identifiable so callers can require a user opt-in
    /// before selecting the unencrypted protocol.
    pub fn parse(raw: &str) -> Result<Self> {
        if raw.is_empty() || raw.len() > 8192 || raw.chars().any(char::is_control) {
            bail!("Transfer URL is empty, too long, or contains control characters");
        }
        let url = Url::parse(raw).context("Invalid transfer URL")?;
        let authority_has_userinfo = raw
            .split_once("://")
            .and_then(|(_, remainder)| remainder.split(['/', '?', '#']).next())
            .is_some_and(|authority| authority.contains('@'));
        if url.host_str().is_none()
            || authority_has_userinfo
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            bail!("Transfer URL must have a host and cannot contain credentials or a fragment");
        }
        let is_hls_playlist = url.path().to_ascii_lowercase().ends_with(".m3u8");
        let kind = match url.scheme() {
            "http" if is_hls_playlist => TransferKind::Hls,
            "https" if is_hls_playlist => TransferKind::Hls,
            "http" => TransferKind::Http,
            "https" => TransferKind::Https,
            "ftp" => TransferKind::Ftp,
            "ftps" => TransferKind::Ftps,
            _ => bail!("Supported transfer schemes are http, https, ftp, and ftps"),
        };
        if matches!(kind, TransferKind::Ftp | TransferKind::Ftps)
            && (url.query().is_some() || url.path().is_empty() || url.path().ends_with('/'))
        {
            bail!("FTP/FTPS source must identify one remote file without a query");
        }
        Ok(Self { url, kind })
    }

    pub fn kind(&self) -> TransferKind {
        self.kind
    }

    pub fn url(&self) -> &Url {
        &self.url
    }

    /// Safe label for UI/history. Query strings are removed because they often
    /// contain temporary access tokens; URL userinfo is already rejected.
    pub fn safe_label(&self) -> String {
        let mut safe = self.url.clone();
        safe.set_query(None);
        safe.to_string()
    }

    /// Plain FTP requires a separate explicit opt-in at execution time.
    pub fn requires_plaintext_opt_in(&self) -> bool {
        self.kind == TransferKind::Ftp
    }
}

fn redacted_url(url: &Url) -> String {
    let mut safe = url.clone();
    let _ = safe.set_username("");
    let _ = safe.set_password(None);
    safe.set_query(None);
    safe.set_fragment(None);
    safe.to_string()
}

/// A protocol-neutral descriptor held alongside the existing DownloadQueue.
///
/// Do not serialize credentials in this type. Persist only its opaque ID,
/// kind, safe source label, and destination; resolve any secrets separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferJob {
    pub id: String,
    pub kind: TransferKind,
    pub source: RemoteSource,
    pub destination: PathBuf,
}

impl TransferJob {
    pub fn new(
        id: impl Into<String>,
        source: RemoteSource,
        destination: impl Into<PathBuf>,
    ) -> Result<Self> {
        let id = id.into();
        let destination = destination.into();
        if id.trim().is_empty() {
            bail!("Transfer job ID cannot be empty");
        }
        if destination.as_os_str().is_empty() || destination.file_name().is_none() {
            bail!("Transfer destination must identify a file");
        }
        let kind = source.kind();
        Ok(Self {
            id,
            kind,
            source,
            destination,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_protocols_without_exposing_query_tokens() {
        let cases = [
            ("http://example.com/file.bin", TransferKind::Http),
            ("https://example.com/file.bin", TransferKind::Https),
            ("ftp://example.com/file.bin", TransferKind::Ftp),
            ("ftps://example.com/file.bin", TransferKind::Ftps),
        ];
        for (raw, expected) in cases {
            let source = RemoteSource::parse(raw).unwrap();
            assert_eq!(source.kind(), expected);
            assert_eq!(
                source.requires_plaintext_opt_in(),
                expected == TransferKind::Ftp
            );
        }

        let signed = RemoteSource::parse("https://example.com/video.m3u8?token=secret").unwrap();
        assert_eq!(signed.kind(), TransferKind::Hls);
        assert!(!signed.safe_label().contains("secret"));
        assert!(!format!("{signed:?}").contains("secret"));
    }

    #[test]
    fn rejects_embedded_credentials_and_unsupported_schemes() {
        assert!(RemoteSource::parse("ftp://user:password@example.com/file.zip").is_err());
        assert!(RemoteSource::parse("ftps://user@example.com/file.zip").is_err());
        assert!(RemoteSource::parse("https://@example.com/file.zip").is_err());
        assert!(RemoteSource::parse("file:///tmp/video.mp4").is_err());
        assert!(RemoteSource::parse("https://example.com/file#fragment").is_err());
    }

    #[test]
    fn rejects_ambiguous_ftp_targets_and_invalid_jobs() {
        assert!(RemoteSource::parse("ftp://example.com/folder/").is_err());
        assert!(RemoteSource::parse("ftps://example.com/file.zip?token=x").is_err());
        let source = RemoteSource::parse("https://example.com/file.zip").unwrap();
        assert!(TransferJob::new(" ", source.clone(), "/tmp/file.zip").is_err());
        assert!(TransferJob::new("job-1", source.clone(), "/").is_err());
        let job = TransferJob::new("job-1", source, "/tmp/file.zip").unwrap();
        assert_eq!(job.kind, TransferKind::Https);
        assert_eq!(job.id, "job-1");
    }
}
