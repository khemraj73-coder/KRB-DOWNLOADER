use anyhow::{Context, Result, bail};
use reqwest::{
    RequestBuilder, StatusCode,
    header::{CONTENT_LENGTH, CONTENT_RANGE, ETAG, IF_RANGE, LAST_MODIFIED, RANGE},
};
use sha2::{Digest, Sha256};

/// Server identity and byte offset captured for a partial download.
///
/// Persist this alongside the temporary file before enabling automatic resume.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResumeMetadata {
    pub url_fingerprint: String,
    pub offset: u64,
    pub total_bytes: Option<u64>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

impl ResumeMetadata {
    pub fn new(
        url: impl Into<String>,
        offset: u64,
        total_bytes: Option<u64>,
        etag: Option<String>,
        last_modified: Option<String>,
    ) -> Result<Self> {
        let url = url.into();
        validate_resume_url(&url)?;
        let url_fingerprint = fingerprint_url(&url);
        if offset == 0 {
            bail!("A resume offset must be greater than zero");
        }
        if total_bytes.is_some_and(|total| offset >= total) {
            bail!("Resume offset must be smaller than the known resource length");
        }
        if etag.is_none() && last_modified.is_none() {
            bail!("Safe resume requires an ETag or Last-Modified validator");
        }
        if let Some(value) = &etag {
            validate_strong_etag(value)?;
        }
        Ok(Self {
            url_fingerprint,
            offset,
            total_bytes,
            etag,
            last_modified,
        })
    }

    /// Serialize metadata for a sidecar file. The caller should write it atomically.
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self).context("Could not serialize resume metadata")
    }

    /// Load and validate metadata from a sidecar JSON document.
    pub fn from_json(json: &str) -> Result<Self> {
        let metadata: Self =
            serde_json::from_str(json).context("Invalid resume metadata document")?;
        let mut validated = Self::new(
            "https://resume-metadata.invalid/placeholder",
            metadata.offset,
            metadata.total_bytes,
            metadata.etag,
            metadata.last_modified,
        )?;
        if metadata.url_fingerprint.len() != 64
            || !metadata
                .url_fingerprint
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
        {
            bail!("Invalid resume URL fingerprint");
        }
        validated.url_fingerprint = metadata.url_fingerprint;
        Ok(validated)
    }

    /// Compare the requested URL without storing its query string or credentials in metadata.
    pub fn matches_url(&self, url: &str) -> Result<bool> {
        validate_resume_url(url)?;
        Ok(self.url_fingerprint == fingerprint_url(url))
    }

    /// Ensure the partial file length exactly matches the persisted byte offset.
    pub fn validate_partial_length(&self, actual_length: u64) -> Result<()> {
        if actual_length != self.offset {
            bail!(
                "Partial file length ({actual_length}) does not match saved offset ({})",
                self.offset
            );
        }
        Ok(())
    }
}

fn fingerprint_url(raw: &str) -> String {
    let digest = Sha256::digest(raw.as_bytes());
    format!("{digest:x}")
}

fn validate_resume_url(raw: &str) -> Result<()> {
    let parsed = url::Url::parse(raw).context("Invalid resume URL")?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        bail!("Resume URL must be HTTP(S) and must not contain embedded credentials");
    }
    Ok(())
}

/// If-Range requires a strong entity tag; weak ETags cannot safely identify bytes.
fn validate_strong_etag(value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    let valid_opaque_tag = bytes.len() >= 2
        && bytes.first() == Some(&b'"')
        && bytes.last() == Some(&b'"')
        && bytes[1..bytes.len() - 1]
            .iter()
            .all(|byte| *byte == 0x21 || (0x23..=0x7e).contains(byte) || *byte >= 0x80);

    if value.starts_with("W/") || !valid_opaque_tag {
        bail!("Resume ETag must be a valid strong entity tag");
    }
    Ok(())
}

/// Add a byte range and the strongest available HTTP validator to a request.
pub fn apply_resume_headers(
    request: RequestBuilder,
    metadata: &ResumeMetadata,
) -> Result<RequestBuilder> {
    let range = format!("bytes={}-", metadata.offset);
    let mut request = request.header(RANGE, range);

    if let Some(etag) = &metadata.etag {
        request = request.header(IF_RANGE, etag);
    } else if let Some(last_modified) = &metadata.last_modified {
        request = request.header(IF_RANGE, last_modified);
    }

    Ok(request)
}

/// Validate a server's partial response before any bytes are appended.
pub fn validate_resume_response(
    status: StatusCode,
    headers: &reqwest::header::HeaderMap,
    metadata: &ResumeMetadata,
) -> Result<u64> {
    if status != StatusCode::PARTIAL_CONTENT {
        bail!("Server did not honor the resume request (HTTP {status}); refusing to append");
    }

    let content_range = headers
        .get(CONTENT_RANGE)
        .context("Partial response is missing Content-Range")?
        .to_str()
        .context("Content-Range is not valid ASCII")?;
    let (start, end, total) = parse_content_range(content_range)?;

    if start != metadata.offset {
        bail!("Server returned a different range start than requested");
    }
    if end < start || end >= total {
        bail!("Server returned an invalid Content-Range interval");
    }
    if end != total - 1 {
        bail!("Server returned an incomplete range for an open-ended resume request");
    }
    if metadata
        .total_bytes
        .is_some_and(|expected| expected != total)
    {
        bail!("Remote file size changed since the partial download");
    }

    if let Some(expected_etag) = &metadata.etag {
        let actual = headers
            .get(ETAG)
            .context("Resumed response omitted the saved ETag validator")?
            .to_str()
            .context("ETag is not valid ASCII")?;
        if actual != expected_etag {
            bail!("Remote ETag changed; refusing to combine different file versions");
        }
    } else if let Some(expected_modified) = &metadata.last_modified {
        let actual = headers
            .get(LAST_MODIFIED)
            .context("Resumed response omitted the saved Last-Modified validator")?
            .to_str()
            .context("Last-Modified is not valid ASCII")?;
        if actual != expected_modified {
            bail!("Remote Last-Modified changed; refusing to combine different file versions");
        }
    }

    if let Some(length) = headers.get(CONTENT_LENGTH) {
        let length = length
            .to_str()
            .context("Content-Length is not valid ASCII")?
            .parse::<u64>()
            .context("Content-Length is not a valid integer")?;
        if length != end - start + 1 {
            bail!("Content-Length does not match the returned byte range");
        }
    }

    Ok(total)
}

fn parse_content_range(value: &str) -> Result<(u64, u64, u64)> {
    let value = value
        .strip_prefix("bytes ")
        .context("Unsupported Content-Range unit")?;
    let (range, total) = value
        .split_once('/')
        .context("Malformed Content-Range: missing total")?;
    let (start, end) = range
        .split_once('-')
        .context("Malformed Content-Range: missing interval")?;
    let start = start.parse().context("Invalid Content-Range start")?;
    let end = end.parse().context("Invalid Content-Range end")?;
    let total = total.parse().context("Invalid Content-Range total")?;
    if total == 0 {
        bail!("Content-Range total must be non-zero");
    }
    Ok((start, end, total))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderMap, HeaderValue};

    fn metadata() -> ResumeMetadata {
        ResumeMetadata::new(
            "https://example.test/archive.zip",
            100,
            Some(500),
            Some("\"v1-tag\"".to_owned()),
            None,
        )
        .unwrap()
    }

    fn headers(range: &str, etag: &str, length: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_RANGE, HeaderValue::from_str(range).unwrap());
        headers.insert(ETAG, HeaderValue::from_str(etag).unwrap());
        headers.insert(CONTENT_LENGTH, HeaderValue::from_str(length).unwrap());
        headers
    }

    #[test]
    fn metadata_round_trips_and_rejects_tampering() {
        let original = metadata();
        let json = original.to_json().unwrap();
        assert_eq!(ResumeMetadata::from_json(&json).unwrap(), original);
        assert!(!json.contains("archive.zip"));
        assert!(
            original
                .matches_url("https://example.test/archive.zip")
                .unwrap()
        );
        assert!(
            !original
                .matches_url("https://example.test/other.zip")
                .unwrap()
        );
        let tampered = json.replace(&original.url_fingerprint, "not-a-valid-fingerprint");
        assert!(ResumeMetadata::from_json(&tampered).is_err());
        assert!(ResumeMetadata::from_json(r#"{"offset": 5}"#).is_err());
    }

    #[test]
    fn rejects_weak_or_malformed_etags() {
        assert!(
            ResumeMetadata::new(
                "https://example.test/file",
                10,
                Some(20),
                Some("W/\"weak\"".to_owned()),
                None,
            )
            .is_err()
        );
        assert!(
            ResumeMetadata::new(
                "https://example.test/file",
                10,
                Some(20),
                Some("unquoted".to_owned()),
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn accepts_empty_opaque_etag_but_rejects_embedded_quotes_and_controls() {
        assert!(
            ResumeMetadata::new(
                "https://example.test/file",
                10,
                Some(20),
                Some("\"\"".to_owned()),
                None,
            )
            .is_ok()
        );
        for invalid in ["\"bad\"quote\"", "\"line\nbreak\"", "\"del\x7f\""] {
            assert!(
                ResumeMetadata::new(
                    "https://example.test/file",
                    10,
                    Some(20),
                    Some(invalid.to_owned()),
                    None,
                )
                .is_err(),
                "accepted invalid ETag: {invalid:?}"
            );
        }
    }

    #[test]
    fn rejects_resume_urls_with_credentials_or_unsupported_schemes() {
        assert!(
            ResumeMetadata::new(
                "https://user:secret@example.test/file",
                10,
                Some(20),
                Some("\"strong\"".to_owned()),
                None,
            )
            .is_err()
        );
        assert!(
            ResumeMetadata::new(
                "ftp://example.test/file",
                10,
                Some(20),
                Some("\"strong\"".to_owned()),
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn validates_partial_file_length() {
        let saved = metadata();
        assert!(saved.validate_partial_length(100).is_ok());
        assert!(saved.validate_partial_length(99).is_err());
        assert!(saved.validate_partial_length(101).is_err());
    }

    #[test]
    fn parses_valid_content_range() {
        assert_eq!(
            parse_content_range("bytes 100-499/500").unwrap(),
            (100, 499, 500)
        );
    }

    #[test]
    fn builds_range_and_if_range_headers_from_saved_metadata() {
        let saved = metadata();
        let request = reqwest::Client::new().get("https://example.test/archive.zip");
        let request = apply_resume_headers(request, &saved)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(request.headers().get(RANGE).unwrap(), "bytes=100-");
        assert_eq!(request.headers().get(IF_RANGE).unwrap(), "\"v1-tag\"");
    }

    #[test]
    fn uses_last_modified_as_if_range_fallback() {
        let saved = ResumeMetadata::new(
            "https://example.test/archive.zip",
            100,
            Some(500),
            None,
            Some("Wed, 21 Oct 2015 07:28:00 GMT".to_owned()),
        )
        .unwrap();
        let request = reqwest::Client::new().get("https://example.test/archive.zip");
        let request = apply_resume_headers(request, &saved)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(request.headers().get(RANGE).unwrap(), "bytes=100-");
        assert_eq!(
            request.headers().get(IF_RANGE).unwrap(),
            "Wed, 21 Oct 2015 07:28:00 GMT"
        );
    }

    #[test]
    fn accepts_matching_partial_response() {
        assert_eq!(
            validate_resume_response(
                StatusCode::PARTIAL_CONTENT,
                &headers("bytes 100-499/500", "\"v1-tag\"", "400"),
                &metadata(),
            )
            .unwrap(),
            500
        );
    }

    #[test]
    fn rejects_full_response_instead_of_appending() {
        assert!(
            validate_resume_response(
                StatusCode::OK,
                &headers("bytes 100-499/500", "\"v1-tag\"", "400"),
                &metadata(),
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_wrong_range_start() {
        assert!(
            validate_resume_response(
                StatusCode::PARTIAL_CONTENT,
                &headers("bytes 99-499/500", "\"v1-tag\"", "401"),
                &metadata(),
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_changed_etag_and_size() {
        assert!(
            validate_resume_response(
                StatusCode::PARTIAL_CONTENT,
                &headers("bytes 100-499/500", "\"v2-tag\"", "400"),
                &metadata(),
            )
            .is_err()
        );

        let mut changed_size = headers("bytes 100-599/600", "\"v1-tag\"", "500");
        changed_size.insert(CONTENT_RANGE, HeaderValue::from_static("bytes 100-599/600"));
        assert!(
            validate_resume_response(StatusCode::PARTIAL_CONTENT, &changed_size, &metadata(),)
                .is_err()
        );
    }

    #[test]
    fn rejects_offset_at_or_beyond_known_resource_length() {
        assert!(
            ResumeMetadata::new(
                "https://example.test/file",
                20,
                Some(20),
                Some("\"tag\"".to_owned()),
                None,
            )
            .is_err()
        );
        assert!(
            ResumeMetadata::new(
                "https://example.test/file",
                21,
                Some(20),
                Some("\"tag\"".to_owned()),
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn uses_last_modified_when_no_strong_etag_is_available() {
        let saved = ResumeMetadata::new(
            "https://example.test/archive.zip",
            100,
            Some(500),
            None,
            Some("Wed, 21 Oct 2015 07:28:00 GMT".to_owned()),
        )
        .unwrap();
        let headers = {
            let mut headers = HeaderMap::new();
            headers.insert(CONTENT_RANGE, HeaderValue::from_static("bytes 100-499/500"));
            headers.insert(
                LAST_MODIFIED,
                HeaderValue::from_static("Wed, 21 Oct 2015 07:28:00 GMT"),
            );
            headers.insert(CONTENT_LENGTH, HeaderValue::from_static("400"));
            headers
        };
        assert_eq!(
            validate_resume_response(StatusCode::PARTIAL_CONTENT, &headers, &saved).unwrap(),
            500
        );
    }

    #[test]
    fn rejects_missing_or_changed_last_modified_validator() {
        let saved = ResumeMetadata::new(
            "https://example.test/archive.zip",
            100,
            Some(500),
            None,
            Some("Wed, 21 Oct 2015 07:28:00 GMT".to_owned()),
        )
        .unwrap();
        let mut missing = headers("bytes 100-499/500", "\"v1-tag\"", "400");
        missing.remove(ETAG);
        assert!(validate_resume_response(StatusCode::PARTIAL_CONTENT, &missing, &saved).is_err());

        let mut changed = headers("bytes 100-499/500", "\"v1-tag\"", "400");
        changed.remove(ETAG);
        changed.insert(
            LAST_MODIFIED,
            HeaderValue::from_static("Thu, 22 Oct 2015 07:28:00 GMT"),
        );
        assert!(validate_resume_response(StatusCode::PARTIAL_CONTENT, &changed, &saved).is_err());
    }

    #[test]
    fn rejects_malformed_content_ranges() {
        for value in [
            "items 100-499/500",
            "bytes 100/500",
            "bytes x-499/500",
            "bytes 100-499/*",
            "bytes 100-499/0",
            "bytes 100-499/500/extra",
        ] {
            assert!(parse_content_range(value).is_err(), "accepted {value}");
        }
    }

    #[test]
    fn rejects_missing_content_range_and_wrong_content_length() {
        let saved = metadata();
        let mut missing = headers("bytes 100-499/500", "\"v1-tag\"", "400");
        missing.remove(CONTENT_RANGE);
        assert!(validate_resume_response(StatusCode::PARTIAL_CONTENT, &missing, &saved,).is_err());

        let wrong_length = headers("bytes 100-499/500", "\"v1-tag\"", "399");
        assert!(
            validate_resume_response(StatusCode::PARTIAL_CONTENT, &wrong_length, &saved,).is_err()
        );
    }

    #[test]
    fn accepts_a_valid_partial_segment_response() {
        let saved = metadata();
        let partial = headers("bytes 100-399/500", "\"v1-tag\"", "300");
        assert!(validate_resume_response(StatusCode::PARTIAL_CONTENT, &partial, &saved,).is_ok());
    }
 
    #[test]
    fn rejects_incomplete_open_ended_resume_segments() {
        let saved = metadata();
        let partial = headers("bytes 100-399/500", "\"v1-tag\"", "300");
        assert!(
            validate_resume_response(StatusCode::PARTIAL_CONTENT, &partial, &saved).is_err()
        );
    }

    #[test]
    fn refuses_metadata_without_validator_or_valid_offset() {
        assert!(ResumeMetadata::new("https://example.test/file", 10, None, None, None).is_err());
        assert!(
            ResumeMetadata::new(
                "https://example.test/file",
                0,
                None,
                Some("\"tag\"".to_owned()),
                None,
            )
            .is_err()
        );
    }
}
