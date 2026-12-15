use anyhow::{Context, Result, bail};
use clap::Parser;
use futures_util::StreamExt;
use krb_downloader::download::{DownloadProgress, DownloadState};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{fs::OpenOptions, io::AsyncWriteExt};

#[derive(Debug, Parser)]
#[command(
    name = "krb-downloader",
    version,
    about = "KRB DOWNLOADER — Rust edition"
)]
struct Args {
    /// HTTP or HTTPS URL to download
    url: String,
    /// Output file path (defaults to the URL filename)
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Request timeout in seconds
    #[arg(long, default_value_t = 30)]
    timeout: u64,
}

fn safe_filename(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches([' ', '.']);
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "download".to_owned()
    } else {
        cleaned.chars().take(240).collect()
    }
}

fn validate_download_url(raw: &str) -> Result<url::Url> {
    let parsed = url::Url::parse(raw).context("Invalid URL")?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        bail!("A valid HTTP or HTTPS URL is required");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("Credentials embedded in URLs are not accepted");
    }
    Ok(parsed)
}

fn output_path(args: &Args) -> Result<PathBuf> {
    if let Some(path) = &args.output {
        return Ok(path.clone());
    }
    let parsed = validate_download_url(&args.url)?;
    let name = parsed
        .path_segments()
        .and_then(|mut segments| segments.rfind(|v| !v.is_empty()))
        .map(safe_filename)
        .unwrap_or_else(|| "download".to_owned());
    Ok(PathBuf::from(name))
}

fn validate_received_length(received: u64, expected: Option<u64>) -> Result<()> {
    if let Some(expected) = expected {
        if received != expected {
            bail!("Incomplete download: received {received} of {expected} expected bytes");
        }
    }
    Ok(())
}

fn temporary_path(destination: &Path) -> Result<PathBuf> {
    let name = destination
        .file_name()
        .context("Output path has no filename")?
        .to_string_lossy();
    Ok(destination.with_file_name(format!(".{name}.krb-part")))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let parsed = validate_download_url(&args.url)?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(args.timeout.clamp(1, 600)))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().iter().any(|url| url.scheme() == "https")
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
        .build()?;

    let mut state = DownloadState::Queued.transition(DownloadState::Connecting)?;

    let response = client
        .get(parsed)
        .send()
        .await?
        .error_for_status()
        .context("Download request failed")?;
    let total = response.content_length();
    let path = output_path(&args)?;

    if path.exists() {
        bail!(
            "Destination already exists: {} (choose another --output)",
            path.display()
        );
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if !parent.is_dir() {
            bail!("Output directory does not exist: {}", parent.display());
        }
    }

    let temporary = temporary_path(&path)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .await
        .with_context(|| {
            format!(
                "Temporary file already exists or cannot be created: {}",
                temporary.display()
            )
        })?;

    state = state.transition(DownloadState::Downloading)?;
    let mut progress = DownloadProgress::new(total);
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("Network stream interrupted")?;
        file.write_all(&chunk).await?;
        progress.record(chunk.len() as u64)?;
        if let Some(percent) = progress.percent() {
            eprint!(
                "\rDownloaded {}/{} bytes ({percent:.1}%)",
                progress.received_bytes,
                progress.total_bytes.unwrap_or_default()
            );
        } else {
            eprint!("\rDownloaded {} bytes", progress.received_bytes);
        }
    }

    validate_received_length(progress.received_bytes, progress.total_bytes)?;
    state = state.transition(DownloadState::Finalizing)?;
    file.flush().await?;
    file.sync_all().await?;
    drop(file);

    // Hard-link creation is atomic and fails if the destination already exists.
    tokio::fs::hard_link(&temporary, &path)
        .await
        .context("Could not finalize download without overwriting an existing file")?;
    tokio::fs::remove_file(&temporary)
        .await
        .context("Downloaded file is complete, but the temporary link could not be removed")?;

    state = state.transition(DownloadState::Completed)?;
    eprintln!("\n{}: {}", state.label(), path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_truncated_downloads_when_length_is_known() {
        assert!(validate_received_length(99, Some(100)).is_err());
        assert!(validate_received_length(101, Some(100)).is_err());
    }

    #[test]
    fn accepts_exact_or_unknown_download_lengths() {
        assert!(validate_received_length(100, Some(100)).is_ok());
        assert!(validate_received_length(100, None).is_ok());
    }

    #[test]
    fn sanitizes_untrusted_url_filenames() {
        assert_eq!(safe_filename("../../hello.zip"), "_.._hello.zip");
        assert_eq!(safe_filename(""), "download");
        assert_eq!(safe_filename("..."), "download");
        assert!(!safe_filename("folder\\evil.exe").contains('\\'));
    }

    #[test]
    fn rejects_unsupported_url_schemes() {
        assert!(validate_download_url("ftp://example.test/file.zip").is_err());
        assert!(validate_download_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn rejects_credentials_embedded_in_url() {
        assert!(validate_download_url("https://user:secret@example.test/file.zip").is_err());
    }

    #[test]
    fn accepts_http_and_https_urls() {
        assert!(validate_download_url("http://example.test/file.zip").is_ok());
        assert!(validate_download_url("https://example.test/file.zip").is_ok());
    }

    #[test]
    fn derives_filename_from_url_path() {
        let args = Args::try_parse_from([
            "krb-downloader",
            "https://example.test/files/archive.zip?token=secret",
        ])
        .unwrap();
        assert_eq!(output_path(&args).unwrap(), PathBuf::from("archive.zip"));
    }

    #[test]
    fn uses_default_name_for_root_url() {
        let args = Args::try_parse_from(["krb-downloader", "https://example.test/"]).unwrap();
        assert_eq!(output_path(&args).unwrap(), PathBuf::from("download"));
    }

    #[test]
    fn temporary_file_is_hidden_and_sibling() {
        let path = PathBuf::from("downloads/archive.zip");
        assert_eq!(
            temporary_path(&path).unwrap(),
            PathBuf::from("downloads/.archive.zip.krb-part")
        );
    }
}
