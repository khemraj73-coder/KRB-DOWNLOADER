# Changelog

## 2.0.0 — Cross-Platform Rust Rebuild
- Replaced Python runtime with 5-crate Rust workspace (`krb-core`, `krb-storage`, `krb-engine`, `krb-media`, `krb-cli`).
- Added Tauri 2 + Svelte 5 + TypeScript desktop application (`apps/desktop`).
- Added Android Kotlin foreground `DownloadService` and iOS Swift `BackgroundDownloadManager` mobile scaffolding (`apps/mobile`).
- Added pure ESM Web engine & unit test suite (`apps/web`).
- Added multi-platform GitHub Actions CI, Release, and Security workflows.
- Preserved legacy Python v0.5.0 implementation under `legacy-python/` with read-only migration.
