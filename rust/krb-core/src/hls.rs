// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Plain, unencrypted, finite HLS media playlists (same rules as v0.x).
//! Encrypted/DRM, live and master playlists are refused. Segments are appended
//! to `<name>.ts.krbpart`; progress (segment index + byte length) is saved so a
//! paused or interrupted download resumes after the last complete segment.
use crate::checksum::hex;
use crate::engine::{Control, Event, EventSink, Outcome, Signal};
use crate::limiter::SpeedLimiter;
use crate::retry::Backoff;
use crate::util::{
    atomic_write, part_path, resolve_conflict, safe_filename, state_path, validate_url,
};
use crate::{Error, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use url::Url;

pub const MAX_SEGMENTS: usize = 10_000;
const MAX_PLAYLIST: usize = 5 * 1024 * 1024;

pub fn is_hls_url(url: &Url) -> bool {
    url.path().to_ascii_lowercase().ends_with(".m3u8")
}

fn hls_err(msg: &str) -> Error {
    Error::Other(msg.to_string())
}

/// Parse a media playlist into absolute segment URLs.
pub fn parse_playlist(text: &str, base: &Url) -> Result<Vec<Url>> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.first() != Some(&"#EXTM3U") {
        return Err(hls_err("This is not a valid HLS playlist."));
    }
    if lines
        .iter()
        .any(|l| l.starts_with("#EXT-X-STREAM-INF") || l.starts_with("#EXT-X-I-FRAME-STREAM-INF"))
    {
        return Err(hls_err(
            "Master playlists are not supported; use a direct media playlist.",
        ));
    }
    for l in &lines {
        if let Some(attrs) = l.strip_prefix("#EXT-X-KEY:") {
            let method = attrs.split(',').find_map(|p| {
                p.trim()
                    .strip_prefix("METHOD=")
                    .map(|m| m.trim_matches('"').to_ascii_uppercase())
            });
            if method.as_deref() != Some("NONE") {
                return Err(hls_err("Encrypted or DRM-protected HLS is not supported."));
            }
        }
        if l.starts_with("#EXT-X-SESSION-KEY") {
            return Err(hls_err("Encrypted or DRM-protected HLS is not supported."));
        }
        const UNSUPPORTED: [&str; 9] = [
            "#EXT-X-BYTERANGE",
            "#EXT-X-PART",
            "#EXT-X-PRELOAD-HINT",
            "#EXT-X-SERVER-CONTROL",
            "#EXT-X-RENDITION-REPORT",
            "#EXT-X-MEDIA:",
            "#EXT-X-SKIP",
            "#EXT-X-DEFINE",
            "#EXT-X-MAP:",
        ];
        if UNSUPPORTED.iter().any(|u| l.starts_with(u)) {
            return Err(hls_err("This HLS playlist uses an unsupported feature."));
        }
    }
    if !lines.contains(&"#EXT-X-ENDLIST") {
        return Err(hls_err("Live HLS playlists are not supported."));
    }
    let mut urls = Vec::new();
    for l in lines.iter().skip(1).filter(|l| !l.starts_with('#')) {
        let u = base
            .join(l)
            .map_err(|_| hls_err("HLS segment URL is invalid."))?;
        let u = validate_url(u.as_str())
            .map_err(|_| hls_err("HLS segments must use HTTP or HTTPS URLs."))?;
        if !u.username().is_empty() || u.password().is_some() || u.fragment().is_some() {
            return Err(hls_err(
                "HLS segments must use credential-free HTTP or HTTPS URLs.",
            ));
        }
        if base.scheme() == "https" && u.scheme() != "https" {
            return Err(hls_err(
                "HTTPS playlists cannot reference insecure HTTP segments.",
            ));
        }
        urls.push(u);
        if urls.len() > MAX_SEGMENTS {
            return Err(hls_err(
                "HLS playlists are limited to 10000 media segments.",
            ));
        }
    }
    if urls.is_empty() {
        return Err(hls_err("The HLS playlist contains no media segments."));
    }
    Ok(urls)
}

#[derive(Serialize, Deserialize)]
struct HlsState {
    kind: String,
    playlist_sha256: String,
    segments: usize,
    done: usize,
    bytes: u64,
}

pub struct HlsRequest {
    pub url: Url,
    pub dir: PathBuf,
    pub filename: Option<String>,
    pub final_path: Option<PathBuf>,
    pub headers: reqwest::header::HeaderMap,
}

async fn fetch(
    client: &reqwest::Client,
    url: &Url,
    headers: &reqwest::header::HeaderMap,
) -> Result<reqwest::Response> {
    let r = client
        .get(url.clone())
        .headers(headers.clone())
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(Error::Status(r.status().as_u16()));
    }
    Ok(r)
}

pub async fn download(
    client: &reqwest::Client,
    limiter: &Arc<SpeedLimiter>,
    backoff: Backoff,
    req: HlsRequest,
    control: Control,
    sink: EventSink,
) -> Result<Outcome> {
    let resp = fetch(client, &req.url, &req.headers).await?;
    let final_url = resp.url().clone();
    let mut raw = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        raw.extend_from_slice(&chunk?);
        if raw.len() > MAX_PLAYLIST {
            return Err(hls_err("HLS playlist exceeds the 5 MiB safety limit."));
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let urls = parse_playlist(text.trim_start_matches('\u{feff}'), &final_url)?;
    let playlist_sha256 = hex(&Sha256::digest(&raw));

    let final_path = match req.final_path {
        Some(p) => p,
        None => {
            tokio::fs::create_dir_all(&req.dir).await?;
            let stem = Path::new(final_url.path())
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("video");
            let name = req
                .filename
                .as_deref()
                .map(safe_filename)
                .unwrap_or_else(|| safe_filename(&format!("{stem}.ts")));
            resolve_conflict(&req.dir, &name)
        }
    };
    let part = part_path(&final_path);
    let state_file = state_path(&final_path);
    crate::engine::ensure_regular_or_missing(&part)?;
    crate::engine::ensure_regular_or_missing(&state_file)?;
    let saved: Option<HlsState> = tokio::fs::read(&state_file)
        .await
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let part_len = tokio::fs::metadata(&part).await.map(|m| m.len()).ok();
    let mut st = match saved {
        Some(s)
            if s.kind == "hls"
                && s.playlist_sha256 == playlist_sha256
                && s.segments == urls.len()
                && part_len.is_some_and(|l| l >= s.bytes) =>
        {
            s
        }
        _ => HlsState {
            kind: "hls".into(),
            playlist_sha256,
            segments: urls.len(),
            done: 0,
            bytes: 0,
        },
    };
    let file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&part)
        .await?;
    file.set_len(st.bytes).await?; // drop any half-written segment
    drop(file);
    let filename = final_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("video.ts")
        .to_string();
    sink(Event::Meta {
        final_path: final_path.clone(),
        filename,
        total: None,
        resumable: true,
        connections: 1,
    });
    sink(Event::Progress {
        downloaded: st.bytes,
        total: None,
    });
    let mut out = tokio::fs::OpenOptions::new()
        .append(true)
        .open(&part)
        .await?;
    let mut rx = control.subscribe_signal();

    while st.done < urls.len() {
        if control.signal() != Signal::Run {
            break;
        }
        let mut attempt = 0;
        let seg = loop {
            match fetch_segment(client, limiter, &urls[st.done], &req.headers, &mut rx).await {
                Ok(Some(bytes)) => break Some(bytes),
                Ok(None) => break None, // paused/cancelled mid-segment
                Err(e) if e.is_transient() && attempt < backoff.retries => {
                    attempt += 1;
                    sink(Event::Retry {
                        attempt,
                        error: e.to_string(),
                    });
                    tokio::time::sleep(backoff.delay(attempt)).await;
                }
                Err(e) => {
                    atomic_write(&state_file, &serde_json::to_vec(&st)?)?;
                    return Err(e);
                }
            }
        };
        let Some(bytes) = seg else { break };
        out.write_all(&bytes).await?;
        out.flush().await?;
        st.done += 1;
        st.bytes += bytes.len() as u64;
        atomic_write(&state_file, &serde_json::to_vec(&st)?)?;
        sink(Event::Progress {
            downloaded: st.bytes,
            total: None,
        });
    }
    out.sync_all().await?;
    drop(out);
    match control.signal() {
        Signal::Cancel => {
            let _ = tokio::fs::remove_file(&part).await;
            let _ = tokio::fs::remove_file(&state_file).await;
            return Ok(Outcome::Cancelled);
        }
        Signal::Pause => return Ok(Outcome::Paused),
        Signal::Run => {}
    }
    sink(Event::Verifying);
    let sha256 = crate::checksum::sha256_file(&part).await?;
    tokio::fs::rename(&part, &final_path).await?;
    let _ = tokio::fs::remove_file(&state_file).await;
    sink(Event::Progress {
        downloaded: st.bytes,
        total: Some(st.bytes),
    });
    Ok(Outcome::Completed {
        path: final_path,
        bytes: st.bytes,
        sha256,
    })
}

async fn fetch_segment(
    client: &reqwest::Client,
    limiter: &Arc<SpeedLimiter>,
    url: &Url,
    headers: &reqwest::header::HeaderMap,
    rx: &mut tokio::sync::watch::Receiver<Signal>,
) -> Result<Option<Vec<u8>>> {
    let resp = tokio::select! {
        r = fetch(client, url, headers) => r?,
        _ = rx.changed() => return Ok(None),
    };
    let mut buf = Vec::new();
    let mut stream = resp.bytes_stream();
    loop {
        let next = tokio::select! {
            n = stream.next() => n,
            _ = rx.changed() => return Ok(None),
        };
        match next {
            Some(chunk) => {
                let chunk = chunk?;
                limiter.acquire(chunk.len()).await;
                buf.extend_from_slice(&chunk);
            }
            None => return Ok(Some(buf)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> Url {
        Url::parse("https://cdn.example/v/index.m3u8").unwrap()
    }
    #[test]
    fn parses_plain_vod() {
        let t = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\na.ts\n#EXTINF:4,\n/abs/b.ts\n#EXT-X-ENDLIST\n";
        let u = parse_playlist(t, &base()).unwrap();
        assert_eq!(u[0].as_str(), "https://cdn.example/v/a.ts");
        assert_eq!(u[1].as_str(), "https://cdn.example/abs/b.ts");
        assert!(
            parse_playlist(&t.replace("#EXT-X-ENDLIST\n", ""), &base()).is_err(),
            "live"
        );
        assert!(parse_playlist(
            &t.replace(
                "#EXTM3U\n",
                "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n"
            ),
            &base()
        )
        .is_err());
        assert!(parse_playlist(
            &t.replace("#EXTM3U\n", "#EXTM3U\n#EXT-X-KEY:METHOD=NONE\n"),
            &base()
        )
        .is_ok());
        assert!(parse_playlist(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nlow.m3u8\n",
            &base()
        )
        .is_err());
        assert!(
            parse_playlist(&t.replace("a.ts", "http://cdn.example/a.ts"), &base()).is_err(),
            "https→http downgrade"
        );
        assert!(parse_playlist("nope", &base()).is_err());
        assert!(is_hls_url(&base()));
    }
}
