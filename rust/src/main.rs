use anyhow::{bail, Context, Result};
use clap::Parser;
use futures_util::StreamExt;
use std::{path::PathBuf, time::Duration};
use tokio::{fs::File, io::AsyncWriteExt};

#[derive(Debug, Parser)]
#[command(name = "krb-downloader", version, about = "KRB DOWNLOADER — Rust edition")]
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

fn output_path(args: &Args) -> Result<PathBuf> {
    if let Some(path) = &args.output {
        return Ok(path.clone());
    }
    let parsed = url::Url::parse(&args.url).context("Invalid URL")?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("Only HTTP and HTTPS are supported in this initial Rust build");
    }
    let name = parsed.path_segments().and_then(|s| s.filter(|v| !v.is_empty()).next_back())
        .filter(|s| *s != "." && *s != "..").unwrap_or("download");
    Ok(PathBuf::from(name))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let parsed = url::Url::parse(&args.url).context("Invalid URL")?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        bail!("A valid HTTP or HTTPS URL is required");
    }
    if parsed.username() != "" || parsed.password().is_some() {
        bail!("Credentials embedded in URLs are not accepted");
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(args.timeout.clamp(1, 600)))
        .https_only(false)
        .redirect(reqwest::redirect::Policy::limited(10))
        .user_agent(concat!("KRB-DOWNLOADER/", env!("CARGO_PKG_VERSION")))
        .build()?;

    let response = client.get(args.url).send().await?.error_for_status()
        .context("Download request failed")?;
    let total = response.content_length();
    let path = output_path(&args)?;
    if path.exists() {
        bail!("Destination already exists: {} (choose another --output)", path.display());
    }
    let temporary = path.with_extension("krb-part");
    let mut file = File::create(&temporary).await?;
    let mut stream = response.bytes_stream();
    let mut received: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("Network stream interrupted")?;
        file.write_all(&chunk).await?;
        received += chunk.len() as u64;
        if let Some(total) = total {
            eprint!("\rDownloaded {received}/{total} bytes ({:.1}%)",
                received as f64 * 100.0 / total.max(1) as f64);
        } else {
            eprint!("\rDownloaded {received} bytes");
        }
    }
    file.flush().await?;
    file.sync_all().await?;
    drop(file);
    tokio::fs::rename(&temporary, &path).await
        .context("Could not finalize downloaded file")?;
    eprintln!("\nSaved: {}", path.display());
    Ok(())
}
