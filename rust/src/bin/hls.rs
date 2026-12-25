use anyhow::{Context, Result};
use clap::Parser;
use krb_downloader::hls::download_hls;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "krb-downloader-hls",
    about = "Download a finite, unencrypted HLS media playlist"
)]
struct Args {
    /// Direct HTTP(S) media-playlist URL (.m3u8)
    playlist_url: String,
    /// Output file (must not already exist)
    #[arg(short, long)]
    output: PathBuf,
    /// Request timeout in seconds (1..=600)
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..=600))]
    timeout: u64,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let report = download_hls(&args.playlist_url, &args.output, args.timeout)
        .await
        .context("HLS download failed")?;
    println!("Completed: {}", report.destination.display());
    println!("Segments: {}", report.segments);
    println!("Bytes: {}", report.bytes_written);
    Ok(())
}
