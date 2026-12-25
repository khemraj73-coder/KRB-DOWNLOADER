//! Safe FFmpeg discovery and media conversion helpers.
//!
//! FFmpeg is an optional external executable. The application never downloads
//! third-party binaries silently; users may place a licensed build beside the
//! app, in tools/ffmpeg/bin, or configure KRB_FFMPEG_PATH / PATH.

use anyhow::{Context, Result, bail};
use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegInstallation {
    pub executable: PathBuf,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertOptions {
    pub input: PathBuf,
    pub output: PathBuf,
    pub video_codec: String,
    pub audio_codec: String,
    pub crf: u8,
    pub preset: String,
    pub overwrite: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            input: PathBuf::new(),
            output: PathBuf::new(),
            video_codec: "libx264".to_owned(),
            audio_codec: "aac".to_owned(),
            crf: 23,
            preset: "medium".to_owned(),
            overwrite: false,
        }
    }
}

fn executable_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(configured) = std::env::var_os("KRB_FFMPEG_PATH") {
        candidates.push(PathBuf::from(configured));
    }
    if let Ok(current) = std::env::current_exe()
        && let Some(directory) = current.parent()
    {
        #[cfg(windows)]
        let binary = "ffmpeg.exe";
        #[cfg(not(windows))]
        let binary = "ffmpeg";
        candidates.push(directory.join(binary));
        candidates.push(
            directory
                .join("tools")
                .join("ffmpeg")
                .join("bin")
                .join(binary),
        );
        candidates.push(directory.join("ffmpeg").join("bin").join(binary));
    }
    #[cfg(windows)]
    candidates.push(PathBuf::from("ffmpeg.exe"));
    #[cfg(not(windows))]
    candidates.push(PathBuf::from("ffmpeg"));
    candidates
}

/// Locate and validate an FFmpeg executable without invoking a shell.
pub fn discover_ffmpeg() -> Result<FfmpegInstallation> {
    let mut errors = Vec::new();
    for candidate in executable_candidates() {
        let mut command = Command::new(&candidate);
        command
            .arg("-version")
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        match command.output() {
            Ok(output) if output.status.success() => {
                let first_line = String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .next()
                    .unwrap_or("FFmpeg version unknown")
                    .trim()
                    .to_owned();
                return Ok(FfmpegInstallation {
                    executable: candidate,
                    version: first_line,
                });
            }
            Ok(output) => errors.push(format!(
                "{} returned exit status {}",
                candidate.display(),
                output.status
            )),
            Err(error) => errors.push(format!("{}: {error}", candidate.display())),
        }
    }
    bail!(
        "FFmpeg was not found. Install FFmpeg and add it to PATH, place it in tools/ffmpeg/bin, or set KRB_FFMPEG_PATH. {}",
        errors.join("; ")
    )
}

fn validate_options(options: &ConvertOptions) -> Result<()> {
    if !options.input.is_file() {
        bail!(
            "Input media file does not exist: {}",
            options.input.display()
        );
    }
    if options.output.as_os_str().is_empty() {
        bail!("Output path is required");
    }
    if options.input == options.output {
        bail!("Input and output paths must be different");
    }
    if options.output.exists() && !options.overwrite {
        bail!("Output already exists; choose another name or pass --overwrite");
    }
    const VIDEO: &[&str] = &["copy", "mpeg4", "libx264", "libx265", "libvpx-vp9"];
    const AUDIO: &[&str] = &["copy", "aac", "libmp3lame", "libopus", "flac"];
    const PRESETS: &[&str] = &[
        "ultrafast",
        "superfast",
        "veryfast",
        "faster",
        "fast",
        "medium",
        "slow",
        "slower",
        "veryslow",
    ];
    if !VIDEO.contains(&options.video_codec.as_str()) {
        bail!("Unsupported video codec selection");
    }
    if !AUDIO.contains(&options.audio_codec.as_str()) {
        bail!("Unsupported audio codec selection");
    }
    if options.crf > 51 {
        bail!("CRF must be between 0 and 51");
    }
    if !PRESETS.contains(&options.preset.as_str()) {
        bail!("Unsupported encoding preset");
    }
    Ok(())
}

fn build_arguments(options: &ConvertOptions) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".to_owned(),
        "-nostdin".to_owned(),
        if options.overwrite {
            "-y".to_owned()
        } else {
            "-n".to_owned()
        },
        "-i".to_owned(),
        options.input.to_string_lossy().into_owned(),
        "-c:v".to_owned(),
        options.video_codec.clone(),
        "-c:a".to_owned(),
        options.audio_codec.clone(),
    ];
    if options.video_codec == "mpeg4" {
        // MPEG-4 Part 2 is available in LGPL-only FFmpeg builds without GPL codecs.
        args.extend(["-q:v".to_owned(), "5".to_owned()]);
    } else if options.video_codec != "copy" {
        args.extend([
            "-crf".to_owned(),
            options.crf.to_string(),
            "-preset".to_owned(),
            options.preset.clone(),
        ]);
    }
    args.extend([
        "-progress".to_owned(),
        "pipe:1".to_owned(),
        "-nostats".to_owned(),
        options.output.to_string_lossy().into_owned(),
    ]);
    args
}

/// Convert/remux a media file. Progress key-value records are forwarded to the callback.
pub fn convert_media<F>(
    installation: &FfmpegInstallation,
    options: &ConvertOptions,
    mut on_progress: F,
) -> Result<()>
where
    F: FnMut(&str),
{
    validate_options(options)?;
    let arguments = build_arguments(options);
    let mut child = Command::new(&installation.executable)
        .args(&arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .with_context(|| {
            format!(
                "Could not start FFmpeg at {}",
                installation.executable.display()
            )
        })?;

    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines() {
            match line {
                Ok(value) => on_progress(&value),
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    bail!("Could not read FFmpeg progress: {error}");
                }
            }
        }
    }
    let status = child.wait().context("Could not wait for FFmpeg")?;
    if !status.success() {
        bail!("FFmpeg conversion failed with status {status}");
    }
    if !options.output.is_file() {
        bail!("FFmpeg exited successfully but did not create the output file");
    }
    Ok(())
}

/// Return a human-readable path hint for the bundled executable location.
pub fn bundled_directory(executable: &Path) -> Option<PathBuf> {
    executable
        .parent()
        .map(|parent| parent.join("tools").join("ffmpeg").join("bin"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_options_use_common_compatible_codecs() {
        let options = ConvertOptions::default();
        assert_eq!(options.video_codec, "libx264");
        assert_eq!(options.audio_codec, "aac");
        assert_eq!(options.crf, 23);
    }

    #[test]
    fn argument_builder_does_not_invoke_a_shell_and_keeps_paths_as_arguments() {
        let options = ConvertOptions {
            input: PathBuf::from("C:/My Videos/input file.mp4"),
            output: PathBuf::from("C:/My Videos/output file.mkv"),
            ..ConvertOptions::default()
        };
        let args = build_arguments(&options);
        assert!(
            args.iter()
                .any(|value| value == "C:/My Videos/input file.mp4")
        );
        assert!(
            args.iter()
                .any(|value| value == "C:/My Videos/output file.mkv")
        );
        assert!(args.windows(2).any(|pair| pair == ["-progress", "pipe:1"]));
    }

    #[test]
    fn mpeg4_profile_uses_options_supported_by_lgpl_builds() {
        let options = ConvertOptions {
            input: PathBuf::from("input.mov"),
            output: PathBuf::from("output.mp4"),
            video_codec: "mpeg4".to_owned(),
            audio_codec: "aac".to_owned(),
            ..ConvertOptions::default()
        };
        let args = build_arguments(&options);
        assert!(args.windows(2).any(|pair| pair == ["-c:v", "mpeg4"]));
        assert!(args.windows(2).any(|pair| pair == ["-c:a", "aac"]));
        assert!(args.windows(2).any(|pair| pair == ["-q:v", "5"]));
        assert!(
            !args
                .iter()
                .any(|value| value == "-crf" || value == "-preset")
        );
    }

    #[test]
    fn rejects_invalid_codec_crf_and_preset_values() {
        let options = ConvertOptions {
            video_codec: "arbitrary-shell-value".to_owned(),
            ..ConvertOptions::default()
        };
        assert!(validate_options(&options).is_err());

        let options = ConvertOptions {
            crf: 52,
            ..ConvertOptions::default()
        };
        assert!(validate_options(&options).is_err());

        let options = ConvertOptions {
            preset: "not-a-preset".to_owned(),
            ..ConvertOptions::default()
        };
        assert!(validate_options(&options).is_err());
    }
}
