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


## Desktop GUI

The Rust desktop preview includes a **Media tools** page. Enter an input and output path, then choose **Convert to MP4 (H.264 + AAC)**. Conversion runs on a background thread and reports progress/status without blocking the interface. The initial GUI profile uses safe defaults; advanced codec selection and a dedicated conversion-cancel control are not implemented yet.

## Windows installer bundling

The Windows installer conditionally packages all files under `rust/tools/ffmpeg/bin/` into `{app}/tools/ffmpeg/bin` when `ffmpeg.exe` is present. It also includes a `LICENSE` or `LICENSE.txt` notice. The release workflow can stage a supplied, redistributable Windows build by setting the repository Actions variable `KRB_FFMPEG_BUNDLE_DIR` to the runner-visible directory containing:

- `bin/ffmpeg.exe`
- all required runtime DLLs (if the selected build is shared)
- `LICENSE` or `LICENSE.txt` with the exact distribution's licence text

Use a build whose codec configuration and redistribution terms have been reviewed. The workflow runs `ffmpeg.exe -version` before packaging and refuses a supplied bundle without a licence notice. If no bundle is supplied, the installer is intentionally built without FFmpeg rather than downloading an unreviewed executable. This repository does not yet include third-party FFmpeg binaries.
