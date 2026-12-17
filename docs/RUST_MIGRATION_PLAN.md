# KRB DOWNLOADER 2.x — Rust migration plan

## Goal

Replace the Python desktop application and its Python runtime dependencies with a native Rust implementation while preserving the existing product's safety and privacy commitments. The Python application on `main` remains the stable reference until the Rust edition reaches feature parity.

## Branch and release policy

- Work on `rust-v2-rewrite`; never overwrite the stable Python application during migration.
- Rust package version begins at `2.0.0-alpha.1`.
- Alpha builds are for engineering validation only. No stable release/tag until all mandatory gates below pass.
- Keep browser extensions in JavaScript/HTML/CSS because browser extension APIs require those platform languages; all downloader application/backend/desktop UI code must be Rust.

## Architecture direction

The current implementation is a single Rust crate under `rust/`, not the multi-crate layout described in the original proposal. The desktop preview uses **eframe/egui** (not Slint) and delegates transfers to the CLI process. Keep this architecture until parity and cross-platform behavior are proven; split crates only when there is a measured maintenance or testing benefit.

- Rust application, download engine and desktop UI: Rust 2024.
- Desktop UI: eframe/egui; early preview, not a finished product UI.
- Persistence: SQLite via rusqlite; a one-way Python settings/history importer is exposed through `--import-python-data-dir` (with `--history-db`), creates a consistent SQLite Online Backup snapshot (including committed WAL data), imports from those exact immutable snapshots, uses WAL-aware idempotency fingerprinting, and supports target paths under new directories without modifying the Python source files, refuses to overwrite either Python source file, strips sensitive settings, rejects credential/signed URLs, and inserts safe records into the Rust GUI history. Manual restore/rollback validation remains outstanding.
- Browser extensions, if retained, use browser-supported extension technologies and remain separate from the Rust application.
- Future protocol adapters and authenticated browser handoff require explicit security design and tests before being claimed as implemented.

## Mandatory parity checklist

- [x] HTTP/HTTPS direct downloads, safe filenames and destination conflict handling.
- [x] Validator-checked single-stream resume, bounded retries, durable checkpoints and safe finalization.
- [x] Bounded FIFO batch queue, concurrency limit, aggregate bandwidth preference and optional SQLite transfer history.
- [x] Segmented/multi-connection HTTP transfers, GUI Pause/Resume/Cancel controls and persisted queue recovery are implemented; cross-platform race testing remains required.
- [x] Resume with server validator checks and exact byte accounting for the single-stream HTTP(S) implementation.
- [x] Bounded multi-connection HTTP downloads are implemented; [ ] complete cancellation/race testing across supported operating systems.
- [x] Queue, concurrency limits and global bandwidth cap in the Rust engine/CLI.
- [ ] Schedule windows and full in-window queue lifecycle controls.
- [x] Portable desktop data mode: detect `portable.flag` beside the executable and place Rust SQLite preferences/history under the adjacent `data/.krb-downloader/` directory; cross-platform writable-path QA remains required.
- [x] SQLite history/settings foundations and one-way Python settings/history import exposed by CLI, visible in Rust history, with pre-migration online backup, committed-WAL fixture coverage, snapshot-based idempotency, byte-for-byte source preservation checks, nested target-path support, source-file overwrite protection, secret filtering, and a regression check through the same typed settings loader used by the desktop app; [ ] restore/rollback validation and broader real-world fixtures.
- [ ] Complete Nepali, English and Hindi UI coverage; dark/light theme verification, progress graph and accessibility.
- [x] First-run safety onboarding and alpha disclaimer with persisted acknowledgement in English, Nepali and Hindi; [ ] usability and screen-reader review.
- [ ] FTP/FTPS certificate validation and explicit plaintext FTP opt-in.
- [ ] Finite unencrypted HLS only; reject DRM/encrypted/live/unsupported playlists.
- [ ] Authenticated loopback handoff; explicit browser user action; origin and CSRF protections.
- [x] CLI, native desktop preview and Windows x64 packaging; automated Windows install/uninstall smoke test and SHA-256 artifact generation passed on candidate `dbeae899d409311bf69e7f33f2fdb7cb64143119` (workflow run `49851531142`); [ ] manual Windows 10/11 GUI, upgrade and data-preservation QA.
- [ ] Browser extension E2E tests for Chromium and Firefox.
- [x] Rust formatting, all-target tests, Clippy with warnings denied, and release builds passed on Linux, Windows and macOS for candidate `dbeae899d409311bf69e7f33f2fdb7cb64143119`; General CI and Security Audit also passed. [ ] Property/fuzz and cross-platform race testing remain.
- [ ] Dependency/license audit, privacy review, manual QA and maintainer sign-off.

## Initial alpha implementation

The current Rust alpha provides an HTTP(S) streaming CLI, SQLite-backed transfer history/settings foundation, bounded queue execution, validator-checked single-stream resume and an early eframe/egui desktop preview with byte-progress display. It is intentionally not feature complete and must not be presented as a stable replacement. The desktop preview in `rust/src/gui.rs` delegates work to a child CLI process and includes Home, Queue, Downloads, History, Statistics and Settings navigation, cooperative Pause/Resume/Cancel, saved-queue restore/reorder/remove, byte progress and recent history. Per-item live state, speed/ETA, file-picker integration and full queue management remain incomplete. The current implementation is a single Rust crate under `rust/`; any future multi-crate split is optional and must not be described as already implemented. Performance budgets, visual rules, renderer scope, and measurement gates are defined in [the Performance and UI Standard](PERFORMANCE_UI_STANDARD.md). Each feature must be ported with tests before the stable release is considered.


## Implemented Rust foundation (December 2026)

- [x] Cross-platform HTTP(S) CLI streaming, safe temporary-file finalization and URL validation.
- [x] Validator-checked single-stream resume, durable checkpoints, bounded request retry and same-run interrupted-stream recovery.
- [x] Versioned SQLite schema foundation in `rust/src/storage.rs`: download-history records, validated progress/status updates, JSON settings, bounded history reads, deletion, migration version guard and WAL mode.
- [x] History deliberately stores only source origin and path; URL credentials, query strings and fragments are excluded to avoid retaining passwords and signed tokens.
- [x] Add import/migration from existing Python settings and history formats via `--import-python-data-dir`; imported history is visible in the GUI (rollback validation remains).
- [x] Connect opt-in SQLite history to CLI download creation, progress checkpoints, cancellation, stream failure and completion.
- [x] Complete the Rust format, test, Clippy and release-build matrix on Linux, Windows and macOS for candidate `dbeae899d409311bf69e7f33f2fdb7cb64143119` (Rust rewrite CI run `49851546039`).
- [x] Generate and commit `rust/Cargo.lock`; validate locked dependency resolution and reproducible builds on candidate `dbeae899d409311bf69e7f33f2fdb7cb64143119`.
- [x] Implement one-way import of Python settings and history with a pre-import SQLite Online Backup, WAL-aware snapshot fingerprinting, transactional target writes, idempotency, secret filtering, source-file overwrite protection, nested target-path support and CLI invocation; imported downloads appear in the standard GUI history. [ ] validate restore/rollback and test against broader real-world fixtures.
- [x] Expose core persistent settings through the desktop app, including concurrency, retry, global bandwidth cap, theme, language and default download folder. [x] Persist first-run onboarding acknowledgement with backward-compatible defaults. [ ] Complete settings parity and stale in-progress history recovery after an unclean exit.

Run the importer with `krb-downloader --import-python-data-dir <PYTHON_DATA_DIRECTORY> --history-db <RUST_DATABASE_PATH>`. The command prints the backup location and import counts; repeat imports of the same source snapshot do not duplicate records. The SQLite module and one-way Python importer are an initial persistence/migration layer, not completion of the full storage parity requirement. Manual backup restore/rollback, retention policy, schema migration tests across released versions, and complete lifecycle integration remain release work.


## Python-to-Rust cutover gates

The feature-by-feature comparison against the current Python product is maintained in [RUST_PARITY_AUDIT.md](RUST_PARITY_AUDIT.md). Treat that matrix as a mandatory review checklist and update it whenever either implementation changes.


The Python implementation remains the stable application until **all** gates below are checked against the exact candidate commit. A green Rust unit-test matrix alone is not enough to replace it.

1. Rust feature parity: every user-facing capability in the current Python README/CHANGELOG is either implemented in Rust or explicitly retired with a documented reason and migration note. This includes the full desktop lifecycle (pause/resume/cancel, scheduling, speed controls, history/settings, first-run setup), protocols, browser handoff, and safe redirect/header behavior.
2. Data migration: tested import of Python settings and SQLite history, preserving records while excluding credentials, cookies, signed query strings and other secrets; backup and rollback instructions verified.
3. Build/release: locked dependencies; Linux, Windows and macOS tests, Clippy and release builds green; Windows installer signed or clearly unsigned, checksum verified; clean install/upgrade/uninstall tested on Windows 10/11.
4. Product QA: real Windows GUI smoke tests, accessibility/keyboard/HiDPI and Nepali/English/Hindi review, browser extension E2E, protocol interoperability, security and licence review.
5. Cutover: update root README, install scripts, packaging, CI, security/release workflows and docs to Rust; retain Python under a clearly labelled legacy/python archive or a dedicated tag until the rollback window closes. Do not remove user data or publish a stable tag until the migration and rollback have been independently checked.

Only after all five gates pass should PR #2 be merged as the new default implementation and the Python entry points/build workflow be retired. The repository must not claim Python has been replaced while this checklist is incomplete.


## Current validation snapshot (2026-12-17)

Exact candidate branch head: `98e765281c29e859b9bb1841ca031ad5b483ea88`.

- Security Audit passed on this exact head (run `50000741100`), including CodeQL static analysis and Python dependency vulnerability audit.
- General CI passed on this exact head (run `50000741088`), including the Python test matrix and Windows packaging workflow.
- Rust rewrite CI is still pending with no jobs reported (run `50000741134`). No exact-head Rust formatting, all-target tests, Clippy or Linux/Windows/macOS release-build pass is claimed.
- Manual Windows 10/11 GUI, upgrade/data-preservation, migration restore/rollback, accessibility, performance and maintainer sign-off remain outstanding.

Recheck every workflow against the latest branch head after any code or documentation commit. Do not reuse older passing run results as evidence for a newer commit.
