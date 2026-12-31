// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

//! Finite, unencrypted HLS/M3U8 playlist parser and segment downloader.
//! Explicitly refuses encrypted/DRM (`#EXT-X-KEY` != NONE) and live playlists.

use krb_core::error::{KrbError, KrbResult};
use krb_core::security::{refuse_symlink, safe_join};
use reqwest::Client;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use url::Url;

#[derive(Debug, Clone)]
pub struct HlsPlaylist {
    pub segment_urls: Vec<Url>,
}

/// Parse an M3U8 media playlist strictly enforcing finite & unencrypted rules.
pub fn parse_m3u8(base_url: &Url, content: &str) -> KrbResult<HlsPlaylist> {
    if !content.trim_start().starts_with("#EXTM3U") {
        return Err(KrbError::InvalidUrl(
            "Playlist does not start with #EXTM3U".into(),
        ));
    }
    let mut has_endlist = false;
    let mut segment_urls = Vec::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXT-X-KEY") && !line.contains("METHOD=NONE") {
            return Err(KrbError::SecurityViolation(
                "Encrypted/DRM HLS streams are refused by KRB-DOWNLOADER policy".into(),
            ));
        }
        if line.starts_with("#EXT-X-STREAM-INF") {
            return Err(KrbError::Unsupported(
                "Master HLS playlists require selecting a concrete media playlist URL".into(),
            ));
        }
        if line == "#EXT-X-ENDLIST" {
            has_endlist = true;
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let seg_url = base_url
            .join(line)
            .map_err(|e| KrbError::InvalidUrl(format!("Invalid HLS segment URL: {e}")))?;
        if !matches!(seg_url.scheme(), "http" | "https") {
            return Err(KrbError::SecurityViolation(
                "HLS segment URL must use HTTP or HTTPS".into(),
            ));
        }
        segment_urls.push(seg_url);
    }

    if !has_endlist {
        return Err(KrbError::Unsupported(
            "Live HLS streams (without #EXT-X-ENDLIST) are not supported".into(),
        ));
    }
    if segment_urls.is_empty() {
        return Err(KrbError::InvalidUrl(
            "HLS playlist contains no segments".into(),
        ));
    }
    Ok(HlsPlaylist { segment_urls })
}

/// Download all segments of a finite, unencrypted HLS playlist sequentially into a `.ts` file.
/// `on_segment(done_segments, total_segments, downloaded_bytes)`.
pub async fn download_hls<F>(
    client: &Client,
    playlist_url: &Url,
    dest_dir: &Path,
    filename: &str,
    on_segment: F,
) -> KrbResult<PathBuf>
where
    F: Fn(usize, usize, u64) + Send + Sync,
{
    download_hls_cancellable(
        client,
        playlist_url,
        dest_dir,
        filename,
        CancellationToken::new(),
        on_segment,
    )
    .await
}

pub async fn download_hls_cancellable<F>(
    client: &Client,
    playlist_url: &Url,
    dest_dir: &Path,
    filename: &str,
    cancel: CancellationToken,
    on_segment: F,
) -> KrbResult<PathBuf>
where
    F: Fn(usize, usize, u64) + Send + Sync,
{
    let text = client
        .get(playlist_url.clone())
        .send()
        .await
        .map_err(|e| KrbError::Network(e.to_string()))?
        .error_for_status()
        .map_err(|e| KrbError::Network(e.to_string()))?
        .text()
        .await
        .map_err(|e| KrbError::Network(e.to_string()))?;

    let playlist = parse_m3u8(playlist_url, &text)?;
    let total = playlist.segment_urls.len();

    tokio::fs::create_dir_all(dest_dir).await?;
    let final_path = safe_join(dest_dir, filename)?;
    let part_path = final_path.with_extension("ts.krbpart");
    refuse_symlink(&final_path)?;
    refuse_symlink(&part_path)?;

    let mut out = tokio::fs::File::create(&part_path).await?;
    let mut downloaded: u64 = 0;
    for (idx, seg_url) in playlist.segment_urls.iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(KrbError::Cancelled);
        }
        let bytes = client
            .get(seg_url.clone())
            .send()
            .await
            .map_err(|e| KrbError::Network(e.to_string()))?
            .error_for_status()
            .map_err(|e| KrbError::Network(e.to_string()))?
            .bytes()
            .await
            .map_err(|e| KrbError::Network(e.to_string()))?;
        out.write_all(&bytes).await?;
        downloaded += bytes.len() as u64;
        on_segment(idx + 1, total, downloaded);
    }
    out.flush().await?;
    out.sync_all().await?;
    tokio::fs::rename(&part_path, &final_path).await?;
    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_finite_unencrypted_playlist() {
        let base = Url::parse("https://example.org/v/list.m3u8").unwrap();
        let pl = parse_m3u8(
            &base,
            "#EXTM3U\n#EXTINF:4,\nseg1.ts\n#EXTINF:4,\nseg2.ts\n#EXT-X-ENDLIST\n",
        )
        .unwrap();
        assert_eq!(pl.segment_urls.len(), 2);
        assert_eq!(pl.segment_urls[0].as_str(), "https://example.org/v/seg1.ts");
    }

    #[test]
    fn refuses_live_and_encrypted_playlists() {
        let base = Url::parse("https://example.org/v/list.m3u8").unwrap();
        assert!(parse_m3u8(&base, "#EXTM3U\nseg1.ts\n").is_err());
        assert!(parse_m3u8(
            &base,
            "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\nseg1.ts\n#EXT-X-ENDLIST\n"
        )
        .is_err());
    }
}
