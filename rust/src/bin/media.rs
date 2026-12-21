use anyhow::{Context, Result};
use clap::{Parser, ValueEnum};
use krb_downloader::ffmpeg::{ConvertOptions, convert_media, discover_ffmpeg};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum VideoCodec {
    Copy,
    H264,
    H265,
    Vp9,
}

impl VideoCodec {
    fn as_str(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::H264 => "libx264",
            Self::H265 => "libx265",
            Self::Vp9 => "libvpx-vp9",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum AudioCodec {
    Copy,
    Aac,
    Mp3,
    Opus,
    Flac,
}

impl AudioCodec {
    fn as_str(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Aac => "aac",
            Self::Mp3 => "libmp3lame",
            Self::Opus => "libopus",
            Self::Flac => "flac",
        }
    }
}

#[derive(Debug, Parser)]
#[command(name = "krb-downloader-media", version, about = "KRB DOWNLOADER media tools powered by FFmpeg")]
struct Args {
    /// Print the detected FFmpeg executable and version, then exit.
    #[arg(long)]
    check: bool,
    /// Input media file.
    #[arg(short, long, required_unless_present = "check")]
    input: Option<PathBuf>,
    /// Output media file. Existing files are protected unless --overwrite is supplied.
    #[arg(short, long, required_unless_present = "check")]
    output: Option<PathBuf>,
    /// Video codec.
    #[arg(long, value_enum, default_value_t = VideoCodec::H264)]
    video_codec: VideoCodec,
    /// Audio codec.
    #[arg(long, value_enum, default_value_t = AudioCodec::Aac)]
    audio_codec: AudioCodec,
    /// Constant-rate-factor quality value (0..=51; lower is higher quality).
    #[arg(long, default_value_t = 23, value_parser = clap::value_parser!(u8).range(0..=51))]
    crf: u8,
    /// Encoder speed/compression preset.
    #[arg(long, default_value = "medium", value_parser = ["ultrafast", "superfast", "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow"])]
    preset: String,
    /// Explicitly replace an existing output file.
    #[arg(long)]
    overwrite: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let installation = discover_ffmpeg().context("FFmpeg is required for media processing")?;
    println!("{}", installation.version);
    println!("Executable: {}", installation.executable.display());
    if args.check {
        return Ok(());
    }

    let options = ConvertOptions {
        input: args.input.context("Input path is required")?,
        output: args.output.context("Output path is required")?,
        video_codec: args.video_codec.as_str().to_owned(),
        audio_codec: args.audio_codec.as_str().to_owned(),
        crf: args.crf,
        preset: args.preset,
        overwrite: args.overwrite,
    };
    convert_media(&installation, &options, |record| {
        if let Some(progress) = record.strip_prefix("out_time=") {
            eprint!("\rProcessing media: {progress}");
        }
        if record == "progress=end" {
            eprintln!("\nMedia processing complete.");
        }
    })?;
    println!("Output: {}", options.output.display());
    Ok(())
}
