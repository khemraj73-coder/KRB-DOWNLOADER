# Rust 2.x Python-Replacement Acceptance Contract

Status: NOT READY FOR CUTOVER
Target: make the Rust desktop application a complete replacement for the Python desktop application, without losing any supported user-facing capability.
Stable reference: `main` (Python)
Candidate: `rust-v2-rewrite` (Rust)

This contract is additive to `RUST_PARITY_AUDIT.md`. A feature is not considered complete merely because a module or UI control exists: it must work end-to-end, persist correctly where appropriate, recover safely after interruption, and have automated tests plus documented platform QA.

## Non-negotiable migration rules

1. Keep Python `main` unchanged as the stable release and rollback implementation until cutover is approved.
2. Do not silently remove a Python capability. Either implement it in Rust with parity tests, or document an explicit product decision and user-visible replacement.
3. Preserve existing downloads, settings, history, portable-mode data, and user-selected paths. Migration must be repeatable, idempotent, backed up, and reversible.
4. Never persist credentials, signed URLs, custom authorization headers, or proxy secrets in settings, history, logs, crash reports, or queue manifests.
5. Never bypass TLS validation, DRM, authentication, paywalls, CAPTCHAs, rate limits, or site restrictions. Do not execute downloaded files.
6. Do not publish a stable release or merge the Rust branch into `main` while any required parity, data-safety, CI, installer, or manual QA gate is open.

## Required Python-to-Rust parity

| Python capability | Rust replacement acceptance |
|---|---|
| Direct HTTP/HTTPS | Safe URL validation, redirects, TLS verification, filename sanitization, conflict policy, temporary-file write, atomic finalization, accurate errors |
| Multi-connection downloads | Parallel range workers only when the server proves range support and a stable validator; verify every range and final byte count; safe fallback to single stream |
| Resume and retry | Validator-checked resume, bounded exponential retry/backoff, Retry-After handling, safe restart when validators change |
| Queue and scheduling | Add, reorder, remove, pause, resume, cancel, bounded concurrency, persisted queue, restart recovery, schedule windows and timezone/DST-safe behavior |
| Progress and statistics | Per-item and aggregate byte progress, speed, conditional ETA, unknown-size state, completed/failed counts, history and statistics |
| File integrity | SHA-256 for individual and queued downloads, strict digest-manifest validation, mismatch cleanup and clear UI result |
| HTTP options | Custom headers and HTTP/HTTPS proxy support, strict validation, no cross-origin secret forwarding, no secret persistence |
| FTP / FTPS | FTP only with explicit plaintext opt-in; FTPS with certificate validation; safe filename handling, size checks, cancellation and cleanup |
| HLS | Finite, unencrypted media playlists only; reject DRM/encryption, live/master playlists and unsupported playlist features; safe segment URL validation |
| Desktop experience | Native desktop app with feature-complete Home, Queue, Downloads, History, Statistics, Settings and About screens; keyboard navigation and accessible labels |
| Preferences | Persistent default folder, concurrency, retry, bandwidth limit, language, theme, schedule, portable mode and all Python settings that remain supported |
| Languages and themes | Complete English, Nepali and Hindi coverage on every screen, dialog, validation error, notification and first-run flow; consistent light/dark/system themes |
| Clipboard and browser handoff | Explicit user confirmation for clipboard additions; secure opt-in Chrome/Edge/Firefox handoff with strict local-origin validation and no background scraping |
| Packaging | Windows 10/11 x64 portable build and installer; install/upgrade/uninstall; clean-user-data preservation; SHA-256 release manifest; signed build when signing credentials are available |

## Required validation gates

- [ ] Build a Python feature inventory from every CLI argument, GUI screen/dialog, settings key, protocol module, browser extension action, and documented workflow.
- [ ] Map every Python feature to a Rust implementation, a parity test, and a manual QA case.
- [ ] Rust format, tests, Clippy with warnings denied, and optimized release build pass on Linux, Windows and macOS at the exact PR head.
- [ ] Add local mock-server integration tests for redirects, invalid URLs, interrupted transfers, changed validators, range mismatch, retry exhaustion, proxy failure, custom-header leakage, digest mismatch and disk-full/permission errors.
- [ ] Add queue crash/restart tests for queued, active, paused, failed and completed jobs; prove no duplicate or truncated final files.
- [ ] Add FTP/FTPS and HLS protocol integration tests with local fixtures; prove unsafe/unsupported cases are rejected.
- [ ] Add settings/history import fixtures from real Python database and settings formats; prove backup, idempotency, rollback and source preservation.
- [ ] Add UI end-to-end tests for all primary screens, actions, settings, keyboard operation, language switching and error states.
- [ ] Complete clean Windows 10/11 VM testing: first install, upgrade, portable mode, folder picker, paths with Unicode/spaces, restricted permissions, restart recovery, uninstall and retained user data.
- [ ] Complete performance comparison against Python on the same machine and workload: startup, idle/active RAM, CPU, throughput, queue responsiveness and large-file resume.
- [ ] Complete dependency/license/privacy/security review and maintainer sign-off.
- [ ] Only after all required gates pass: publish a clearly marked migration release, retain a Python rollback tag/archive through the agreed rollback window, then switch the default release path to Rust.

## Current verified status (2026-12-21)

Latest inspected candidate: PR #2, branch `rust-v2-rewrite`, exact head
`74bc144909e1c16b726cb0fcc1f44ee9215ba0ae`.

### Verified on this exact candidate

- Rust Rewrite CI passed on Ubuntu, Windows and macOS: formatting, tests, Clippy with warnings denied, and optimized release build.
- Windows x64 release workflow passed: Rust tests, Clippy, optimized binary, pinned FFmpeg archive SHA-256 verification, FFmpeg MPEG-4/AAC encode/decode smoke test, Inno Setup installer build, install/uninstall smoke test, portable executable/checksum staging and artifact upload.
- Security audit passed, including CodeQL and Python dependency audit.
- Existing Python CI passed across its configured Python versions and Windows build job.
- Windows artifact `krb-downloader-windows-x64` was uploaded by workflow run `50849718200` (about 66.7 MiB; artifact retention is temporary).
- PR #2 remains open and Draft. Python `main` remains the stable fallback.

### Remaining blockers — do not cut over

- Manual Windows 10/11 testing on a real device or clean VM: GUI launch, first-run, upgrade, portable mode, Unicode/spaced paths, folder picker, data preservation, restart recovery, uninstall and retained user data.
- Test the packaged FFmpeg through the actual GUI on Windows, including DLL loading, output validation, cancellation, overwrite protection and failure recovery. The CI smoke test proves the bundled codecs can encode/decode a generated MP4; it does not prove the complete GUI workflow.
- FTP/FTPS and HLS are currently standalone CLI previews, not fully integrated into the desktop queue, persistent history, progress, cancellation, retry and secure credential flow.
- Media conversion is a separate GUI task, not yet a first-class queue job with shared progress, pause/cancel, retry and history.
- Schedule windows and timezone/DST-safe scheduling, clipboard confirmation and browser extension handoff remain incomplete.
- Complete Nepali, English and Hindi localization across every screen, validation, dialog and notification; accessibility and keyboard-navigation review remain incomplete.
- Finish feature-by-feature Python inventory and parity tests, queue crash/restart tests, protocol integration fixtures, real Python database/settings migration fixtures, performance comparison, and dependency/licence/privacy review.
- Release signing is not configured. Do not describe unsigned artifacts as signed.
- Do not merge or publish a stable Rust release until every required acceptance item above has evidence and maintainer approval.

Keep Python `main` unchanged as the stable release and rollback implementation. This document must be updated only from evidence on the exact candidate head; code presence or a prior commit's green checks are not sufficient.
