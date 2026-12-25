use anyhow::{Context, Result};
use clap::Parser;
use std::{path::PathBuf, time::Duration};

#[derive(Debug, Parser)]
#[command(
    name = "krb-downloader-ftp",
    about = "FTP / explicit FTPS download preview"
)]
struct Args {
    /// ftp:// or ftps:// URL identifying one file
    url: String,
    /// Destination file path (must not already exist)
    #[arg(short, long)]
    output: PathBuf,
    /// Explicitly allow unencrypted FTP (credentials and data are sent in cleartext)
    #[arg(long)]
    allow_plaintext: bool,
    /// Socket read/write timeout in seconds
    #[arg(long, default_value_t = 30)]
    timeout: u64,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    if args.timeout == 0 || args.timeout > 600 {
        anyhow::bail!("Timeout must be between 1 and 600 seconds");
    }

    let url = args.url;
    let output = args.output;
    let allow_plaintext = args.allow_plaintext;
    let timeout = Duration::from_secs(args.timeout);

    let destination = tokio::task::spawn_blocking(move || {
        krb_downloader::ftp::download(&url, output, allow_plaintext, timeout)
    })
    .await
    .context("FTP worker thread failed")??;

    println!("FTP download completed: {}", destination.display());
    Ok(())
}
