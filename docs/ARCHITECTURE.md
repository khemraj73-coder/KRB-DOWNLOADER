# Architecture

## Workspace Layout

```
crates/
  krb-core/      Domain models, typed errors, security validators, categories, token bucket, config
  krb-storage/   SQLite (WAL, secure_delete, migrations v3), atomic settings, Python v0.5 migrator
  krb-engine/    Async Tokio/Reqwest/rustls engine, segmentation, recovery, FTP/FTPS, HLS, queue, loopback
  krb-media/     ffprobe metadata, cancellable ffmpeg runner, SRT subtitle parser & sync
  krb-cli/       Standalone clap CLI binary (`krb-downloader`)
apps/
  desktop/       Tauri 2 + Svelte 5 + TypeScript (Windows, macOS, Linux)
  mobile/        Native Android (Kotlin) & iOS (Swift) background download integrations
  web/           Svelte 5 + TypeScript PWA + browser-safe ESM engine utilities
browser-extension/  MV3 consent-based link handoff extension
legacy-python/      Preserved Python v0.5.0 reference & migration verification baseline
```

## Key Design Decisions

1. **Bounded Memory**: Files are streamed directly to `.krbpart` files in 64 KiB chunks; full files are never loaded into RAM.
2. **Pure-Rust TLS**: `reqwest` and `suppaftp` use `rustls` (no OpenSSL/native-tls dependency, enforced in `deny.toml`).
3. **Safety First**: No telemetry, no DRM circumvention, no auto-execution of downloaded files, strict redirect downgrade protection, and zero credential persistence in SQLite history.
4. **Offline-First Migration**: `migrate_python_data` opens legacy Python SQLite strictly read-only (`SQLITE_OPEN_READ_ONLY`) and creates a backup of the target DB before applying changes.
