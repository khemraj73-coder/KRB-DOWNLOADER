# KRB DOWNLOADER 2.x — Rust migration plan

## Goal

Replace the Python desktop application and its Python runtime dependencies with a native Rust implementation while preserving the existing product's safety and privacy commitments. The Python application on `main` remains the stable reference until the Rust edition reaches feature parity.

## Branch and release policy

- Work on `rust-v2-rewrite`; never overwrite the stable Python application during migration.
- Rust package version begins at `2.0.0-alpha.1`.
- Alpha builds are for engineering validation only. No stable release/tag until all mandatory gates below pass.
- Keep browser extensions in JavaScript/HTML/CSS because browser extension APIs require those platform languages; all downloader application/backend/desktop UI code must be Rust.

## Proposed architecture

- `rust/crates/krb-core`: validated URL model, download state machine, events, cancellation.
- `rust/crates/krb-engine`: HTTP(S), byte ranges, validators, segmented transfers, retry/backoff, redirect credential stripping, speed limits.
- `rust/crates/krb-storage`: SQLite history, atomic settings, migrations.
- `rust/crates/krb-protocols`: explicit FTP/verified FTPS and finite unencrypted HLS adapters.
- `rust/crates/krb-app`: queue, scheduler, worker supervision, local authenticated browser handoff.
- `rust/crates/krb-ui`: native desktop UI using Slint with Rust; Nepali-first plus English/Hindi, dark/light themes, accessibility, bounded event delivery, and GPU-accelerated rendering with a software fallback. Avoid an embedded browser runtime.
- `browser-extension/`: retain user-initiated browser integrations, update native messaging/loopback protocol only with security review.

## Mandatory parity checklist

- [ ] HTTP/HTTPS direct downloads, safe filenames and destination conflict handling.
- [ ] Resume with server validator checks and exact byte accounting.
- [ ] Bounded multi-connection downloads, retry/backoff and cancellation.
- [ ] Queue, concurrency limits, schedule windows and global bandwidth cap.
- [ ] SQLite history and persistent settings with migration/import from Python data.
- [ ] Nepali, English and Hindi UI; dark/light themes; progress graph and accessibility.
- [ ] FTP/FTPS certificate validation and explicit plaintext FTP opt-in.
- [ ] Finite unencrypted HLS only; reject DRM/encrypted/live/unsupported playlists.
- [ ] Authenticated loopback handoff; explicit browser user action; origin and CSRF protections.
- [ ] CLI, native desktop GUI, Windows 10/11 packaging and clean install/upgrade/uninstall.
- [ ] Browser extension E2E tests for Chromium and Firefox.
- [ ] Unit, integration, property/fuzz, race and security tests.
- [ ] Dependency/license audit, privacy review, manual QA and maintainer sign-off.

## Initial alpha implementation

The first Rust alpha currently provides a small HTTP(S) streaming CLI only. It is intentionally not feature complete and must not be presented as a stable replacement. The desktop UI direction is Slint; no GUI dependency is added until the first UI slice is implemented and validated on all target operating systems. Performance budgets, visual rules, renderer scope, and measurement gates are defined in [the Performance and UI Standard](PERFORMANCE_UI_STANDARD.md). Each feature must be ported with tests before the stable release is considered.


## Implemented Rust foundation (December 2026)

- [x] Cross-platform HTTP(S) CLI streaming, safe temporary-file finalization and URL validation.
- [x] Validator-checked resume, durable checkpoints, bounded request retry and same-run interrupted-stream recovery.
- [x] Versioned SQLite schema foundation in `rust/src/storage.rs`: download-history records, validated progress/status updates, JSON settings, bounded history reads, deletion, migration version guard and WAL mode.
- [x] History deliberately stores only source origin and path; URL credentials, query strings and fragments are excluded to avoid retaining passwords and signed tokens.
- [ ] Add import/migration from existing Python settings and history formats.
- [x] Connect opt-in SQLite history to CLI download creation, progress checkpoints, cancellation, stream failure and completion.
- [ ] Run the full Rust matrix (tests, Clippy and release build) after lifecycle integration; record results against the exact commit.
- [ ] Expose persistent settings through the CLI/desktop app and recover stale in-progress history entries after an unclean exit.

The SQLite module is an initial persistence layer, not completion of the full storage parity requirement. Database backup/recovery, retention policy, schema migration tests across released versions, and lifecycle integration remain release work.
