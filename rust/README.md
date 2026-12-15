# KRB DOWNLOADER — Rust rewrite

This directory starts the Rust 2.x rewrite. The existing Python application remains intact on `main`; this branch is an isolated migration so the working application is not replaced by an incomplete port.

## Current alpha scope

- Rust 2024 / Tokio asynchronous CLI.
- HTTP(S) streaming download with TLS verification through rustls.
- Bounded request timeout, redirect limit, URL credential rejection.
- Writes to a temporary file and atomically finalizes the destination.
- Refuses to overwrite an existing destination.

## Build

```sh
cd rust
cargo fmt --check
cargo test
cargo build --release
```

## Not yet at feature parity

This alpha is not a replacement for the Python release. Resume/range validation, segmented transfers, retry policy, queue and scheduling, bandwidth shaping, SQLite history/settings, GUI, Nepali/English/Hindi UI, FTP/FTPS, finite HLS, browser extensions, Windows installer, and full security/manual QA remain to be ported and tested. Do not publish this alpha as a stable release.

See [the migration plan](../docs/RUST_MIGRATION_PLAN.md).
