// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

//! FTP (explicit opt-in only) and FTPS with WebPKI-verified certificates,
//! streamed to disk in bounded memory via pure-Rust `suppaftp` + `rustls`.

use krb_core::error::{KrbError, KrbResult};
use krb_core::security::{refuse_symlink, safe_join, validate_download_url};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

macro_rules! fetch_impl {
    ($name:ident, $ty:ty) => {
        async fn $name(
            mut ftp: $ty,
            remote_path: &str,
            part_path: &Path,
            cancel: CancellationToken,
        ) -> KrbResult<()> {
            ftp.login("anonymous", "krb-downloader@local")
                .await
                .map_err(|e| KrbError::Network(format!("FTP login failed: {e}")))?;
            ftp.transfer_type(suppaftp::types::FileType::Binary)
                .await
                .map_err(|e| KrbError::Network(format!("FTP binary mode failed: {e}")))?;
            let part = part_path.to_path_buf();
            let cancel_cb = cancel.clone();
            ftp.retr(remote_path, move |mut stream| {
                let part = part.clone();
                let cancel_cb = cancel_cb.clone();
                Box::pin(async move {
                    let mut file = tokio::fs::File::create(&part)
                        .await
                        .map_err(suppaftp::FtpError::ConnectionError)?;
                    use futures_lite::AsyncReadExt as _;
                    use tokio::io::AsyncWriteExt as _;
                    let mut buf = [0u8; 65536];
                    loop {
                        if cancel_cb.is_cancelled() {
                            return Err(suppaftp::FtpError::ConnectionError(std::io::Error::new(
                                std::io::ErrorKind::Interrupted,
                                "cancelled",
                            )));
                        }
                        let n = stream
                            .read(&mut buf)
                            .await
                            .map_err(suppaftp::FtpError::ConnectionError)?;
                        if n == 0 {
                            break;
                        }
                        file.write_all(&buf[..n])
                            .await
                            .map_err(suppaftp::FtpError::ConnectionError)?;
                    }
                    file.sync_all()
                        .await
                        .map_err(suppaftp::FtpError::ConnectionError)?;
                    Ok(((), stream))
                })
            })
            .await
            .map_err(|e| {
                if cancel.is_cancelled() {
                    KrbError::Cancelled
                } else {
                    KrbError::Network(format!("FTP retrieve failed: {e}"))
                }
            })?;
            let _ = ftp.quit().await;
            Ok(())
        }
    };
}
fetch_impl!(fetch_plain, suppaftp::AsyncFtpStream);
fetch_impl!(fetch_secure, suppaftp::AsyncRustlsFtpStream);

pub async fn download_ftp(
    raw_url: &str,
    dest_dir: &Path,
    filename: &str,
    allow_plain_ftp: bool,
) -> KrbResult<PathBuf> {
    download_ftp_cancellable(
        raw_url,
        dest_dir,
        filename,
        allow_plain_ftp,
        CancellationToken::new(),
    )
    .await
}

/// FTP/FTPS download with cooperative cancellation (checked per read chunk;
/// a paused transfer keeps its `.krbpart` file, it is not deleted).
pub async fn download_ftp_cancellable(
    raw_url: &str,
    dest_dir: &Path,
    filename: &str,
    allow_plain_ftp: bool,
    cancel: CancellationToken,
) -> KrbResult<PathBuf> {
    let url = validate_download_url(raw_url, allow_plain_ftp)?;
    let is_ftps = url.scheme().eq_ignore_ascii_case("ftps");
    let host = url
        .host_str()
        .ok_or_else(|| KrbError::InvalidUrl("FTP URL missing host".into()))?;
    let port = url.port().unwrap_or(21);
    let remote_path = url.path().to_string();
    if remote_path.is_empty() || remote_path == "/" {
        return Err(KrbError::InvalidUrl("FTP URL must point to a file".into()));
    }
    tokio::fs::create_dir_all(dest_dir).await?;
    let final_path = safe_join(dest_dir, filename)?;
    let part_path = final_path.with_extension("krbpart");
    refuse_symlink(&final_path)?;
    refuse_symlink(&part_path)?;
    let addr = format!("{host}:{port}");
    if is_ftps {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let tls_cfg = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let connector = suppaftp::AsyncRustlsConnector::from(futures_rustls::TlsConnector::from(
            Arc::new(tls_cfg),
        ));
        let ftp = suppaftp::AsyncRustlsFtpStream::connect(&addr)
            .await
            .map_err(|e| KrbError::Network(format!("FTPS connect failed: {e}")))?;
        let ftp = ftp.into_secure(connector, host).await.map_err(|e| {
            KrbError::SecurityViolation(format!("FTPS TLS negotiation failed: {e}"))
        })?;
        fetch_secure(ftp, &remote_path, &part_path, cancel.clone()).await?;
    } else {
        let ftp = suppaftp::AsyncFtpStream::connect(&addr)
            .await
            .map_err(|e| KrbError::Network(format!("FTP connect failed: {e}")))?;
        fetch_plain(ftp, &remote_path, &part_path, cancel.clone()).await?;
    }
    tokio::fs::rename(&part_path, &final_path).await?;
    Ok(final_path)
}
