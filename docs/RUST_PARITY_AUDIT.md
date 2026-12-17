# Rust 2.x feature-parity audit

Last reviewed: 2026-12-17 (current branch also adds a persistent default download-folder setting shared by GUI and CLI child process; exact-head CI pending)  
Reference implementation: `main` (Python)  
Candidate: `rust-v2-rewrite` (Rust 2024, alpha)

This document is a migration gate, not a claim that the Rust edition is complete. The Python application remains the stable implementation until every required row is either implemented and tested in Rust or explicitly retired with a documented migration decision.

## Latest candidate CI snapshot (2026-12-17)

Last fully validated candidate `b5ea639505d45ca3bc5f085612e941074f6027db` passed Rust rewrite CI on Ubuntu, Windows and macOS (run `49988624287`), general CI including Python 3.12–3.15 and Windows packaging build (run `49988624562`), and Security Audit including CodeQL and dependency vulnerability audit (run `49988624295`). Subsequent branch commits add CLI SHA-256 verification with streaming 1 MiB file reads and mismatch cleanup, GUI digest input/validation, and CLI/GUI per-download custom HTTP headers plus HTTP/HTTPS proxy support. Custom header names/values are validated, reserved transport headers are rejected, cross-origin redirects are blocked whenever custom headers are configured, and proxy URLs containing credentials/query/fragment or unsupported schemes are rejected. Local HTTP integration tests cover header delivery, proxy routing and cross-origin redirect blocking. These new changes are not counted as validated until CI completes for the exact final head. The Windows installer workflow passed on earlier GUI candidate `90d611ad2eeeecd2e0b2979eed4ec88460b9c785` (run `49988554804`), not on the exact latest candidate; do not treat that as latest-head installer validation. These automated checks do not replace manual product, installer, migration, accessibility, performance or security review.

## Current Rust candidate

The latest GUI candidate retains queue-wide aggregate byte totals, combined speed and conditional ETA, per-item status/byte progress, and final queue summaries. The latest candidate also includes snapshot-consistent Python data migration: SQLite Online Backup snapshots (including committed WAL content) are fingerprinted and the importer reads from those same snapshots, with source-preservation, overwrite-protection, older-schema, nested-target-path, WAL and typed-settings regression tests. The exact latest candidate `b5ea639505d45ca3bc5f085612e941074f6027db` has passing Rust, general and security CI as listed above. Manual Windows GUI/install-upgrade/data-preservation QA remains outstanding.

The candidate currently contains a direct HTTP(S) streaming engine, validator-checked single-stream resume, opt-in four-worker segmented downloads for fresh files of at least 16 MiB when the server advertises byte ranges and a stable validator, retry/backoff, safe temporary-file finalization, a bounded FIFO batch queue, SQLite history/settings foundations, and an eframe/egui desktop preview. Segmented transfers validate every Content-Range, response length and resource validator; they are not yet crash-resumable. The desktop preview launches the CLI as a child process and displays byte progress, recent history, concurrency preference, a light/dark/system theme choice, and a persisted English/Nepali/Hindi selector with partial translations. Cooperative Cancel preserves resumable single-stream partial data. Pause/Resume is wired to active single-stream and segmented HTTP streams and also stops new queue admissions; cross-platform race testing remains required.

## Queue persistence implementation note

The CLI now exposes `--resume-queue` and `--clear-queue` when `--history-db` is supplied. New queue-file runs persist queue order, concurrency and matching job descriptors in one SQLite setting; the scheduler checkpoints lifecycle transitions and restores interrupted active jobs as queued. Restored descriptors are revalidated before use, and the download engine independently validates its partial-file sidecar and remote validator before appending bytes. Signed/private URLs containing credentials, query parameters or fragments are deliberately rejected for persistence rather than written to SQLite. The desktop GUI exposes saved-queue restore, reorder and remove actions; queue-level Pause/Resume stops new admissions and lets active transfers finish before waiting. Cross-platform crash/restart integration tests remain a release gate.

## User-visible feature comparison

| Python product capability (main README and desktop app) | Rust candidate status | Cutover requirement |
|---|---|---|
| Direct HTTP/HTTPS downloads | Implemented in CLI and GUI | Cross-platform integration tests on final candidate |
| Multi-URL queue | CLI bounded worker concurrency with SQLite checkpoint/restore via `--resume-queue`; GUI aggregate progress, combined speed/conditional ETA, per-item status and byte progress; saved-queue restore count shown | Validate final candidate on all OSes and complete end-to-end crash/restart tests |
| Resume after interruption | Single-stream validator-checked resume | Crash/restart tests and Windows/macOS/Linux validation |
| Multi-connection / segmented downloads | Four parallel range workers for fresh files ≥16 MiB when range support and a stable validator are available; end-to-end mock-server test added; segmented crash recovery is not implemented | Validate tests on all OSes, benchmark throughput, handle interrupted segmented temp files safely, and verify pause/cancel races |
| Live byte progress and speed display | GUI shows single-transfer progress/speed/ETA and queue aggregate bytes, combined speed, conditional ETA and per-item status | Validate multi-worker accuracy, unknown-size handling, pause/cancel races and final-candidate tests |
| Retry and retry-after behavior | Engine foundation implemented | Exhaustive network fault tests and UI retry state |
| Custom request headers | Repeatable CLI `--header` and GUI Home-screen multiline input for single downloads, new queues and restored queues. Validates names/values in the shared CLI engine, rejects reserved transport headers and blocks cross-origin redirects whenever arbitrary custom headers are configured. GUI values are session-only and not persisted; users must re-enter them after app restart. Local HTTP integration tests cover direct and queue worker header delivery plus redirect blocking. | Verify secret handling, redirects and behavior on all OSes; improve secure secret input beyond process arguments |
| SHA-256 verification | CLI `--expected-sha256` and GUI digest field for a single new download; CLI queue runs also accept `--queue-sha256-file` with one ordered digest or `-` per job, including restored pending queues. Hashes completed temporary files in 1 MiB chunks and discards mismatches. | Verify exact-head tests, mismatch cleanup, resumed-download behavior, queue manifest count/order validation and user documentation; GUI queue-wide digest entry remains unavailable |
| Proxy configuration | CLI `--proxy` and GUI Home-screen field support HTTP/HTTPS proxy URLs without embedded credentials, query or fragment for single downloads, new queues and restored queues. GUI proxy value is session-only and not persisted; users must re-enter it after app restart. Local HTTP integration tests verify direct and queue-worker proxy routing. | Validate proxy routing and failure behavior on all OSes; improve secure secret input beyond process arguments |
| FTP / verified FTPS | Not implemented | Port with certificate validation and explicit plaintext FTP opt-in, or retire |
| Finite unencrypted HLS | Not implemented | Port with strict playlist restrictions, or retire |
| Nepali / English / Hindi interface | Persisted language selector and initial translations for core controls/history; coverage is partial | Translate and linguistically review every user-facing screen in all three languages |
| Dark / light themes | Theme selector and persistence foundation implemented | Verify actual system-theme behavior and all UI states |
| Download history | SQLite history foundation, recent-history panel, CLI-driven Python history import, pre-import backup, and sanitized legacy records visible in the GUI history | Validate restore/rollback, broaden fixtures, and complete retention policy |
| Persistent settings | Typed SQLite settings foundation and one-way sanitized Python settings import via CLI implemented; GUI exposes concurrency, retry, global bandwidth limit, theme, language and default download folder | Validate restore/rollback and verify settings migration with real user data |
| Pause / resume / cancel controls | Cooperative Cancel plus Pause/Resume for active single-stream and segmented HTTP transfers; queue admission also pauses | Verify signal, cancellation and checkpoint races on Windows, macOS and Linux; verify that segmented cancellation never leaves an unrecoverable temp file |
| Schedule windows | Not implemented | Port schedule engine and test timezone, DST and restart behavior |
| Global speed limit | GUI setting persisted in SQLite and shared by active transfer workers | Exact-head cross-platform enforcement and race tests |
| Default download folder | GUI Settings accepts a persistent full folder path; creates and validates the directory at download start; applies it to single downloads and queue jobs through the shared CLI engine | Add native folder picker and first-run onboarding/disclaimer; verify Windows/macOS/Linux paths and permissions |
| Portable mode | GUI detects `portable.flag` beside the executable and stores SQLite settings/history in the adjacent `data/.krb-downloader/` directory; default per-user paths remain unchanged when marker is absent | Verify writable-folder behavior and install/upgrade/data-preservation on Windows, macOS and Linux |
| Clipboard confirmation | Not implemented | Port with explicit user confirmation, or retire |
| Browser extension / user-initiated handoff | Not implemented in Rust candidate | Secure native messaging/loopback design and Chromium/Firefox E2E, or retire |
| Windows executable and installer | Windows x64 binary and Inno Setup per-user installer built; automated install/uninstall smoke test and SHA-256 artifact generation passed on candidate `dbeae899`; signing and manual Windows 10/11 install/upgrade/data-preservation QA remain unverified | Complete manual clean install/upgrade/uninstall and data-preservation QA; document unsigned status or sign binaries |
| Portable mode | Not implemented | Port with safe writable-path rules, or retire |

## Release gates

- [ ] Review every current Python README, changelog, command-line option, desktop screen and extension workflow against this matrix.
- [ ] Implement and test every retained capability; document every intentionally retired capability and its user impact.
- [x] Implement one-way import of Python settings and SQLite history with backup, transactional target writes, idempotency, secret filtering, CLI invocation and GUI-visible imported history. [ ] Verify restore/rollback and broaden tests against real-format fixtures.
- [x] Commit `rust/Cargo.lock`; locked dependency resolution and reproducible builds passed on candidate `dbeae899`.
- [x] Pass Rust format, all-target tests, Clippy with warnings denied, and release-build jobs on Windows, macOS and Linux for exact candidate `2340de398607388b610a1687f156df10224f917b` (Rust rewrite CI run `49985718339`). General CI (run `49985718384`) and Security Audit (run `49985718508`) also passed for this candidate.
- [x] Build the Windows x64 installer, run automated install/uninstall smoke test, and generate SHA-256 checksums on candidate `90d611ad2eeeecd2e0b2979eed4ec88460b9c785` (workflow run `49988554804`). This is not the exact latest candidate `b5ea6395`; the artifact is an unsigned alpha build and does not replace manual QA.
- [ ] Complete manual Windows 10/11 GUI smoke tests, upgrade/data-preservation checks, keyboard/accessibility/HiDPI review and maintainer sign-off.
- [ ] Verify portable mode on writable and read-only install locations; ensure the app reports a clear error rather than silently falling back if portable storage cannot be created.
- [ ] Complete browser extension E2E and protocol interoperability tests if those capabilities are retained.
- [ ] Benchmark startup, idle RAM, active RAM, CPU and throughput against the Python baseline on the same hardware and workload.
- [ ] Update root documentation, installation, packaging, release workflows and security guidance only after the parity and migration gates pass.
- [ ] Keep Python available as a rollback archive/tag through a defined rollback window; merge the Rust PR and switch the default only after all gates are signed off.

## Safety rule

A passing Rust unit-test matrix proves only that the tested Rust code passed those tests. It does not prove product parity, installer readiness, data migration, GUI usability or a safe Python replacement. Do not delete or overwrite the Python implementation based only on CI success.
