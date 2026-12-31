# KRB-DOWNLOADER v2.2.0

**KRB**
Developer • Builder • Innovator

**Khemraj Bhattarai**
Founder & Independent Software Developer

*Building Innovative Digital Experiences*

A lightweight, secure, cross-platform download manager and integrated multimedia player ecosystem rebuilt from Python to **Rust + Tauri 2 + Svelte 5 + TypeScript**.

## Highlights

- **Zero Python runtime required** at runtime (legacy Python v0.5.0 is preserved read-only under `legacy-python/` for migration verification and rollback).
- **Native Rust download engine (`krb-engine`)**: async Tokio + Reqwest + pure-Rust `rustls`, HTTP/HTTPS segmented downloads with Range capability probing, bounded-memory streaming disk writes, atomic `.krbpart` finalization, validator-backed resume (`ETag` / `Last-Modified` / `If-Range`), exponential backoff with jitter, streaming SHA-256 verification, opt-in FTP / verified FTPS, and finite unencrypted HLS/M3U8.
- **Persistent SQLite storage (`krb-storage`)**: WAL mode, `secure_delete=ON`, schema migrations (`user_version = 3`), media library, playlists, playback history, consistent online backups, and read-only migration from Python v0.5 data.
- **Multimedia integration (`krb-media`)**: `ffprobe` metadata extraction, cancellable `ffmpeg` conversion/trimming/audio extraction/thumbnails with LGPL-safe defaults, SRT subtitle parsing and delay sync.
- **Cross-platform clients**:
  - Desktop (`apps/desktop`): Tauri 2 + Svelte 5 + TypeScript (Windows, macOS, Linux).
  - Mobile (`apps/mobile`): Android foreground `DownloadService.kt` and iOS `BackgroundDownloadManager.swift` respecting native OS background execution limits.
  - Web PWA (`apps/web`): Browser-safe download engine utilities and Svelte 5 PWA foundation.
  - Browser extension (`browser-extension`): Consent-based MV3 handoff over opt-in `127.0.0.1:8765` with CSPRNG Bearer token.
  - Standalone CLI (`crates/krb-cli`): `krb-downloader`.

## Build & Verification

See [docs/BUILD.md](docs/BUILD.md), [docs/TESTING.md](docs/TESTING.md), and [docs/RELEASE.md](docs/RELEASE.md).

> **Important:** In environments without `rustc`, `cargo`, Android/iOS SDKs, or signing certificates, Rust compilation and signed store builds must be run on the configured GitHub Actions runners (`.github/workflows/ci.yml` and `.github/workflows/release.yml`).
