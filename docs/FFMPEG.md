# FFmpeg media tools (Rust alpha)

FFmpeg is an optional media-processing dependency. KRB DOWNLOADER does not silently download executable media binaries. Use a legally obtained FFmpeg build whose licence is compatible with your distribution.

## Detection order

1. `KRB_FFMPEG_PATH` environment variable (full executable path).
2. `ffmpeg.exe` / `ffmpeg` beside the KRB DOWNLOADER executable.
3. `tools/ffmpeg/bin/ffmpeg.exe` (Windows) or `tools/ffmpeg/bin/ffmpeg` (Unix) beneath the app directory.
4. `ffmpeg.exe` / `ffmpeg` available on PATH.

## CLI

From the `rust` directory:

```powershell
cargo run --release --bin krb-downloader-media -- --check
cargo run --release --bin krb-downloader-media -- -i "input.mov" -o "output.mp4"
cargo run --release --bin krb-downloader-media -- -i "input.mkv" -o "output.mp4" --video-codec h265 --audio-codec aac --crf 26 --preset slow
cargo run --release --bin krb-downloader-media -- -i "input.ts" -o "output.mp4" --video-codec copy --audio-codec copy
```

Supported video choices: `copy`, `h264`, `h265`, `vp9`. Supported audio choices: `copy`, `aac`, `mp3`, `opus`, `flac`.

Existing output files are not replaced unless `--overwrite` is explicitly supplied. Arguments are passed directly to the executable without a shell. FFmpeg codec availability depends on the selected FFmpeg build.

## Release and licensing

Before bundling FFmpeg in a Windows installer, choose and pin a trusted Windows build, include its licence/notices and required DLLs, review LGPL/GPL build configuration and redistribution obligations, and add provenance plus SHA-256 verification to CI. The initial Rust integration deliberately supports an external or app-local executable rather than silently fetching or redistributing an unreviewed binary.

## Current scope

This module provides FFmpeg discovery, version validation, safe codec/preset selection, conversion/remux command construction and progress-record forwarding in a standalone CLI. GUI queue integration, cancellation, persistent media-job history, and automatic installer bundling remain follow-up work.
