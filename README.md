# KRB DOWNLOADER

Created and maintained by Khemraj Bhattarai

**Paste a link, press one button, watch it fly.**

A privacy-first general-purpose download manager. The stable application on `main` is the existing Python implementation. The isolated `rust-v2-rewrite` branch contains an engineering-alpha Rust 2.x implementation focused on HTTP/HTTPS downloads, resumable transfers, queues, local history/settings and an early native desktop UI. Feature parity is incomplete; see the Rust migration audit before using the Rust branch as a replacement.

> **Disclaimer:** Provided “as is”, without warranty. This software does not host, index, or provide content. Users are responsible for what they download and must respect copyright, licences, and site terms.

## Project status

The Python application on `main` remains the stable reference and rollback path. Rust 2.x is **engineering alpha**, isolated on `rust-v2-rewrite` and tracked in [PR #2](https://github.com/khemraj73-coder/KRB-DOWNLOADER/pull/2); it is not a stable replacement or release. Exact-head CI, full feature parity, migration rollback, manual Windows 10/11 installer/GUI QA, accessibility, performance, browser/protocol and security reviews are still required. See the [Rust parity audit](docs/RUST_PARITY_AUDIT.md), [Rust migration plan](docs/RUST_MIGRATION_PLAN.md), [progress](docs/PROGRESS.md), [master plan](docs/MASTER_PLAN.md), [v1.0 release checklist](docs/RELEASE_CHECKLIST.md) and [Nepali quick start](QUICK_START.ne.md).

## Install

Python 3.12+:

```bat
install.bat
```

CLI:

```bat
python -m krb_downloader --help
python -m krb_downloader https://example.org/file.zip -o "%USERPROFILE%\\Downloads"
python -m krb_downloader https://example.org/file.zip --sha256 YOUR_SHA256_HEX
python -m krb_downloader https://example.org/file.zip --header "Authorization: Bearer YOUR_TOKEN"
python -m krb_downloader https://example.org/file.zip --proxy http://127.0.0.1:8080
python -m krb_downloader https://media.example.org/list.m3u8 --protocol hls
python -m krb_downloader ftp://files.example.org/file.zip --protocol ftp --allow-plain-ftp
python -m krb_downloader ftps://files.example.org/file.zip
```

Custom headers are used only in memory and are not written to resume state or history. Proxy URLs containing embedded credentials are rejected. Use care when passing header secrets on command lines because the operating system may expose process arguments.

Optional desktop UI:

```bat
python -m pip install -e ".[gui]"
krb-downloader-gui
```

Windows executable and installer build (Inno Setup 6 is needed for the installer):

```bat
build.bat
```


## FFmpeg media tools (Rust alpha)

The Rust branch includes an optional FFmpeg media tool for conversion and remuxing. FFmpeg can be detected from `KRB_FFMPEG_PATH`, beside the app, under `tools/ffmpeg/bin`, or on `PATH`. It is not silently downloaded or bundled until a specific build and its redistribution licence/notices are reviewed. See [FFmpeg setup and usage](docs/FFMPEG.md).

Check availability and convert a file from the `rust` directory:

```powershell
cargo run --release --bin krb-downloader-media -- --check
cargo run --release --bin krb-downloader-media -- -i "input.mov" -o "output.mp4"
```

The media CLI supports H.264/H.265/VP9 or stream-copy video and AAC/MP3/Opus/FLAC or stream-copy audio. The Rust desktop UI now has a Media Tools page for background H.264/AAC conversion and FFmpeg detection. The Windows release workflow downloads a pinned BtbN LGPL shared FFmpeg build, verifies its SHA-256 and required MPEG-4/AAC encoders, then packages the executable and DLLs with third-party notices. The GUI uses MPEG-4 Part 2 + AAC for compatibility with the LGPL-only build; GPL-only libx264/libx265 are not promised.

## Portable mode

For the Rust 2.x alpha build, create an empty file named `portable.flag` next to the executable. The Rust app selects SQLite settings/history under the adjacent `data/.krb-downloader/` directory. Use this only in a user-writable folder (such as a USB drive or your Downloads folder), not under Program Files. Without this marker, Rust settings/history use the normal per-user path. The existing Python application has its own storage behavior; do not assume this Rust marker changes Python data paths.

## Desktop features

The existing Python desktop application on `main` includes the broader feature set documented in its Python modules. The Rust alpha desktop preview currently provides Home, Queue, Downloads, History, Statistics and Settings pages, basic language/theme preferences, concurrency/retry/bandwidth settings, a persistent download folder, portable SQLite storage, queue restore/reorder/remove, progress/speed/ETA, and pause/resume/cancel controls. Rust first-run onboarding, full translations/accessibility, native folder picker, scheduling, clipboard confirmation and browser handoff are not yet implemented. See the [Rust parity audit](docs/RUST_PARITY_AUDIT.md) for the authoritative status.

## Privacy and safety

- No telemetry or analytics; download history/settings remain local.
- TLS verification is enabled by default.
- No torrents, site extractors, scraping, DRM circumvention, login/paywall/captcha bypass or rate-limit bypass.
- Encrypted/DRM, live and unsupported HLS playlists are refused. FTP transfers restart rather than resume when no stable remote validator is available. Plain FTP is disabled unless explicitly enabled by the caller because it is unencrypted; FTPS verifies certificates.
- Downloaded files are never executed automatically.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), the [contributor starter tasks](docs/GOOD_FIRST_ISSUES.md), and the [translation guide](docs/TRANSLATING.md). Please report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## Contact

Khemraj Bhattarai — Khemraj73@gmail.com
