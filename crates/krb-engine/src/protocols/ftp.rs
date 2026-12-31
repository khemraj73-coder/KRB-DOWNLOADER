// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

//! FTP (explicit opt-in only) and verified FTPS downloads powered by pure-Rust `suppaftp` + `rustls`.

use krb_core::error::{KrbError, KrbResult};
use krb_core::security::{refuse_symlink, safe_join, validate_download_url};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

pub async fn download_ftp(
    raw_url: &str,
    dest_dir: &Path,
    filename: &str,
    allow_plain_ftp: bool,
) -> KrbResult<PathBuf> {
    let url = validate_download_url(raw_url, allow_plain_ftp)?;
    let is_ftps = url.scheme().eq_ignore_ascii_case("ftps");
    let host = url
        .host_str()
        .ok_or_else(|| KrbError::InvalidUrl("FTP URL missing host".into()))?;
    let port = url.port().unwrap_or(21);
    let remote_path = url.path();
    if remote_path.is_empty() || remote_path == "/" {
        return Err(KrbError::InvalidUrl("FTP URL must point to a file".into()));
    }

    tokio::fs::create_dir_all(dest_dir).await?;
    let final_path = safe_join(dest_dir, filename)?;
    let part_path = final_path.with_extension("krbpart");
    refuse_symlink(&final_path)?;
    refuse_symlink(&part_path)?;

    let addr = format!("{host}:{port}");
    let mut ftp = suppaftp::AsyncFtpStream::connect(&addr)
        .await
        .map_err(|e| KrbError::Network(format!("FTP connect failed: {e}")))?;

    if is_ftps {
        let root_store = suppaftp::async_rustls_ring::rustls::RootCertStore::empty();
        let tls_cfg = suppaftp::async_rustls_ring::rustls::ClientConfig::builder()
            .with_root_certificates(root_store)
            .with_no_client_auth();
        let connector = suppaftp::AsyncRustlsConnector::from(std::sync::Arc::new(tls_cfg));
        ftp = ftp
            .into_secure(connector, host)
            .await
            .map_err(|e| KrbError::SecurityViolation(format!("FTPS TLS negotiation failed: {e}")))?;
    }

    ftp.login("anonymous", "krb-downloader@local")
        .await
        .map_err(|e| KrbError::Network(format!("FTP login failed: {e}")))?;
    ftp.transfer_type(suppaftp::types::FileType::Binary)
        .await
        .map_err(|e| KrbError::Network(format!("FTP binary mode failed: {e}")))?;

    let bytes = ftp
        .retr_as_buffer(remote_path)
        .await
        .map_err(|e| KrbError::Network(format!("FTP retrieve failed: {e}")))?;
    let mut file = tokio::fs::File::create(&part_path).await?;
    file.write_all(&bytes.into_inner()).await?;
    file.sync_all().await?;
    let _ = ftp.quit().await;

    tokio::fs::rename(&part_path, &final_path).await?;
    Ok(final_path)
}
