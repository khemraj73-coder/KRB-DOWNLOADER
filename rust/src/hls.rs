//! Finite, unencrypted HLS media-playlist downloader.
//!
//! Deliberately rejects live/master/encrypted/low-latency playlists. This mirrors
//! the supported safe subset of the Python edition; it does not bypass DRM or
//! fetch media from websites that do not expose a direct playlist URL.
use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use reqwest::{Client, redirect::Policy};
use std::path::{Path, PathBuf};
use tokio::{fs, io::AsyncWriteExt};
use url::Url;

const MAX_PLAYLIST_BYTES: usize = 5 * 1024 * 1024;
const MAX_SEGMENTS: usize = 10_000;
const MAX_OUTPUT_BYTES: u64 = 20 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsDownloadReport {
    pub destination: PathBuf,
    pub segments: usize,
    pub bytes_written: u64,
}

fn checked_http_url(raw: &str, https_parent: bool) -> Result<Url> {
    if raw.len() > 8192 || raw.chars().any(|c| c.is_control()) {
        bail!("HLS URL is invalid or too long");
    }
    let parsed = Url::parse(raw).context("Invalid HLS URL")?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.fragment().is_some()
    {
        bail!("HLS URLs must be credential-free HTTP or HTTPS URLs");
    }
    if https_parent && parsed.scheme() != "https" {
        bail!("HTTPS playlists cannot reference insecure HTTP segments");
    }
    Ok(parsed)
}

/// Parse a finite, unencrypted HLS media playlist into absolute segment URLs.
pub fn parse_media_playlist(text: &str, final_playlist_url: &str) -> Result<Vec<Url>> {
    let base = checked_http_url(final_playlist_url, false)?;
    let normalized = text.strip_prefix("\u{feff}").unwrap_or(text);
    let mut lines = normalized
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    if lines.next() != Some("#EXTM3U") {
        bail!("The response is not an HLS media playlist");
    }

    let mut segments = Vec::new();
    let mut has_end_list = false;
    for line in lines {
        if line == "#EXT-X-ENDLIST" {
            has_end_list = true;
            continue;
        }
        if line.starts_with("#EXT-X-STREAM-INF")
            || line.starts_with("#EXT-X-I-FRAME-STREAM-INF")
            || line.starts_with("#EXT-X-MEDIA:")
        {
            bail!("HLS master playlists are not supported; provide a media playlist URL");
        }
        if line.starts_with("#EXT-X-KEY:") {
            let method = line.split_once(':').and_then(|(_, attrs)| {
                attrs.split(',').find_map(|part| {
                    let (key, value) = part.trim().split_once('=')?;
                    key.eq_ignore_ascii_case("METHOD")
                        .then(|| value.trim().trim_matches('"').to_ascii_uppercase())
                })
            });
            if method.as_deref() != Some("NONE") {
                bail!("Encrypted HLS playlists are not supported");
            }
            continue;
        }
        if line.starts_with("#EXT-X-SESSION-KEY") {
            bail!("Encrypted HLS playlists are not supported");
        }
        if line.starts_with("#EXT-X-BYTERANGE")
            || line.starts_with("#EXT-X-PART")
            || line.starts_with("#EXT-X-PRELOAD-HINT")
            || line.starts_with("#EXT-X-SERVER-CONTROL")
            || line.starts_with("#EXT-X-SKIP")
            || line.starts_with("#EXT-X-RENDITION-REPORT")
            || line.starts_with("#EXT-X-PART-INF")
            || line.starts_with("#EXT-X-DEFINE")
            || line.starts_with("#EXT-X-MAP:")
        {
            bail!("HLS byte-range and low-latency playlist features are not supported");
        }
        if line.starts_with('#') {
            continue;
        }
        let joined = base.join(line).context("Invalid HLS segment reference")?;
        let segment = checked_http_url(joined.as_str(), base.scheme() == "https")?;
        segments.push(segment);
        if segments.len() > MAX_SEGMENTS {
            bail!("HLS playlist exceeds the {MAX_SEGMENTS}-segment safety limit");
        }
    }
    if !has_end_list {
        bail!(
            "Live HLS playlists are not supported; a finite playlist must include #EXT-X-ENDLIST"
        );
    }
    if segments.is_empty() {
        bail!("HLS playlist contains no media segments");
    }
    Ok(segments)
}

fn hls_client(timeout_seconds: u64) -> Result<Client> {
    Ok(Client::builder()
        .timeout(std::time::Duration::from_secs(
            timeout_seconds.clamp(1, 600),
        ))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().iter().any(|u| u.scheme() == "https")
                && attempt.url().scheme() != "https"
            {
                attempt.error("HTTPS-to-HTTP redirect blocked")
            } else if attempt.previous().len() >= 10 {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .user_agent(concat!("KRB-DOWNLOADER/", env!("CARGO_PKG_VERSION")))
        .build()?)
}

/// Download a finite media playlist sequentially into one concatenated output file.
/// Existing destinations are never overwritten; failed transfers remove their
/// temporary output so users do not mistake a partial file for a completed video.
pub async fn download_hls(
    playlist_url: &str,
    destination: &Path,
    timeout_seconds: u64,
) -> Result<HlsDownloadReport> {
    checked_http_url(playlist_url, false)?;
    if fs::try_exists(destination).await? {
        bail!("HLS destination already exists: {}", destination.display());
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.is_dir() {
        bail!(
            "HLS destination directory does not exist: {}",
            parent.display()
        );
    }

    let client = hls_client(timeout_seconds)?;
    let playlist_response = client
        .get(playlist_url)
        .send()
        .await
        .context("HLS playlist request failed")?
        .error_for_status()
        .context("HLS playlist returned an HTTP error")?;
    let final_url = playlist_response.url().clone();
    let mut playlist_stream = playlist_response.bytes_stream();
    let mut raw = Vec::new();
    while let Some(chunk) = playlist_stream.next().await {
        let chunk = chunk.context("Could not read HLS playlist")?;
        if raw.len().saturating_add(chunk.len()) > MAX_PLAYLIST_BYTES {
            bail!("HLS playlist exceeds the 5 MiB safety limit");
        }
        raw.extend_from_slice(&chunk);
    }
    let text = std::str::from_utf8(&raw).context("HLS playlist must be UTF-8")?;
    let segments = parse_media_playlist(text, final_url.as_str())?;

    let mut temporary = destination.as_os_str().to_os_string();
    temporary.push(".krb-hls-part");
    let temporary = PathBuf::from(temporary);
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .await
        .with_context(|| {
            format!(
                "Could not create temporary HLS output: {}",
                temporary.display()
            )
        })?;
    let mut bytes_written = 0_u64;

    let transfer = async {
        for (index, segment) in segments.iter().enumerate() {
            let response = client
                .get(segment.clone())
                .send()
                .await
                .with_context(|| format!("HLS segment {} request failed", index + 1))?
                .error_for_status()
                .with_context(|| format!("HLS segment {} returned an HTTP error", index + 1))?;
            let mut stream = response.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.context("HLS segment stream failed")?;
                bytes_written = bytes_written
                    .checked_add(chunk.len() as u64)
                    .context("HLS output size overflow")?;
                if bytes_written > MAX_OUTPUT_BYTES {
                    bail!("HLS output exceeds the 20 GiB safety limit");
                }
                output
                    .write_all(&chunk)
                    .await
                    .context("Could not write HLS output")?;
            }
        }
        output.flush().await?;
        output.sync_all().await?;
        Result::<()>::Ok(())
    }
    .await;

    drop(output);
    if let Err(error) = transfer {
        let _ = fs::remove_file(&temporary).await;
        return Err(error);
    }
    // hard_link fails if another process created the destination after our
    // initial existence check; unlike rename it never overwrites that file.
    if let Err(error) = fs::hard_link(&temporary, destination).await {
        let _ = fs::remove_file(&temporary).await;
        return Err(error)
            .context("Could not safely finalize HLS output without overwriting an existing file");
    }
    let _ = fs::remove_file(&temporary).await;

    Ok(HlsDownloadReport {
        destination: destination.to_path_buf(),
        segments: segments.len(),
        bytes_written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const BASE: &str = "https://media.example.test/path/list.m3u8";
    static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(0);

    fn test_destination(label: &str) -> (PathBuf, PathBuf) {
        let id = NEXT_TEST_ID.fetch_add(1, Ordering::Relaxed);
        let directory =
            std::env::temp_dir().join(format!("krb-hls-{label}-{}-{id}", std::process::id()));
        (directory.join("video.ts"), directory)
    }

    async fn serve_responses(responses: Vec<(&'static str, String)>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for (expected_path, response) in responses {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                loop {
                    let mut chunk = [0_u8; 1024];
                    let count = stream.read(&mut chunk).await.unwrap();
                    assert!(count > 0, "client closed before sending HTTP headers");
                    request.extend_from_slice(&chunk[..count]);
                    assert!(
                        request.len() <= 16 * 1024,
                        "HTTP request headers are too large"
                    );
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                let request = String::from_utf8_lossy(&request);
                assert!(request.starts_with(&format!("GET {expected_path} HTTP/1.")));
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.shutdown().await.unwrap();
            }
        });
        format!("http://{address}")
    }

    fn http_response(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\nContent-Type: application/octet-stream\r\n\r\n{body}",
            body.len()
        )
    }

    #[tokio::test]
    async fn downloads_playlist_and_segments_from_local_http_server() {
        let playlist = "#EXTM3U\n#EXTINF:5,\none.ts\n#EXTINF:5,\ntwo.ts\n#EXT-X-ENDLIST\n";
        let base = serve_responses(vec![
            ("/list.m3u8", http_response("200 OK", playlist)),
            ("/one.ts", http_response("200 OK", "first-")),
            ("/two.ts", http_response("200 OK", "second")),
        ])
        .await;
        let (destination, directory) = test_destination("success");
        fs::create_dir_all(&directory).await.unwrap();

        let report = download_hls(&format!("{base}/list.m3u8"), &destination, 5)
            .await
            .unwrap();

        assert_eq!(report.segments, 2);
        assert_eq!(report.bytes_written, 12);
        assert_eq!(fs::read(&destination).await.unwrap(), b"first-second");
        fs::remove_dir_all(directory).await.unwrap();
    }

    #[tokio::test]
    async fn failed_segment_does_not_publish_partial_output() {
        let playlist = "#EXTM3U\n#EXTINF:5,\none.ts\n#EXTINF:5,\ntwo.ts\n#EXT-X-ENDLIST\n";
        let base = serve_responses(vec![
            ("/list.m3u8", http_response("200 OK", playlist)),
            ("/one.ts", http_response("200 OK", "partial")),
            ("/two.ts", http_response("404 Not Found", "missing")),
        ])
        .await;
        let (destination, directory) = test_destination("failure");
        fs::create_dir_all(&directory).await.unwrap();

        assert!(
            download_hls(&format!("{base}/list.m3u8"), &destination, 5)
                .await
                .is_err()
        );
        assert!(!fs::try_exists(&destination).await.unwrap());
        let mut entries = fs::read_dir(&directory).await.unwrap();
        assert!(entries.next_entry().await.unwrap().is_none());
        fs::remove_dir_all(directory).await.unwrap();
    }

    #[test]
    fn parses_finite_media_playlist_and_resolves_relative_segments() {
        let playlist = "#EXTM3U\n#EXT-X-VERSION:3\n#EXTINF:5.0,\na.ts\n#EXTINF:4.0,\nparts/b.ts\n#EXT-X-ENDLIST\n";
        let urls = parse_media_playlist(playlist, BASE).unwrap();
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0].as_str(), "https://media.example.test/path/a.ts");
        assert_eq!(
            urls[1].as_str(),
            "https://media.example.test/path/parts/b.ts"
        );
    }

    #[test]
    fn rejects_live_master_encrypted_and_insecure_playlists() {
        assert!(parse_media_playlist("#EXTM3U\n#EXTINF:5,\na.ts\n", BASE).is_err());
        assert!(
            parse_media_playlist(
                "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000\nvariant.m3u8\n#EXT-X-ENDLIST",
                BASE
            )
            .is_err()
        );
        assert!(
            parse_media_playlist(
                "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"key\"\na.ts\n#EXT-X-ENDLIST",
                BASE
            )
            .is_err()
        );
        assert!(
            parse_media_playlist(
                "#EXTM3U\nhttp://media.example.test/a.ts\n#EXT-X-ENDLIST",
                BASE
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_credentials_fragments_and_empty_playlists() {
        assert!(
            parse_media_playlist(
                "#EXTM3U\na.ts\n#EXT-X-ENDLIST",
                "https://user:pass@example.test/list.m3u8"
            )
            .is_err()
        );
        assert!(parse_media_playlist("#EXTM3U\n#EXT-X-ENDLIST", BASE).is_err());
        assert!(parse_media_playlist("#EXTM3U\na.ts#fragment\n#EXT-X-ENDLIST", BASE).is_err());
    }

    #[test]
    fn accepts_utf8_bom_and_rejects_initialization_maps() {
        let playlist = "\u{feff}#EXTM3U\n#EXTINF:5,\na.ts\n#EXT-X-ENDLIST";
        assert_eq!(parse_media_playlist(playlist, BASE).unwrap().len(), 1);
        assert!(
            parse_media_playlist(
                "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\nseg.m4s\n#EXT-X-ENDLIST",
                BASE
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_byte_ranges_and_low_latency_extensions() {
        assert!(
            parse_media_playlist(
                "#EXTM3U\n#EXT-X-BYTERANGE:100@0\na.ts\n#EXT-X-ENDLIST",
                BASE
            )
            .is_err()
        );
        assert!(
            parse_media_playlist(
                "#EXTM3U\n#EXT-X-PART:DURATION=1,URI=\"part.m4s\"\n#EXT-X-ENDLIST",
                BASE
            )
            .is_err()
        );
    }
}
