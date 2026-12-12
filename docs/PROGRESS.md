# Project progress

Last updated: 2026-12-12

## Overall status
Implementation is active. This is not a release-ready v1.0. Do not describe the application as complete until all required phases, Windows GUI checks, packaging, security review and release gates pass.

## Phase checklist
- [x] Step 0 — repository skeleton, governance, legal/privacy policies and phase prompts.
- [ ] Phase 1 — HTTP/HTTPS engine: first-pass engine and initial tests exist; crash-safe partial-segment recovery, work stealing, fault injection and full option coverage remain.
- [ ] Phase 2 — queue/scheduler/limits/categories/history/settings: reusable primitives and a manager exist; UI and persistence integration needs further validation.
- [ ] Phase 3 — GUI foundation: CustomTkinter shell, add-URL flow, live progress, locales and theme loader exist; manual Windows GUI review and polish remain.
- [ ] Phase 4 — GUI polish: Hindi locale exists; tray, notifications, graph, clipboard/drop, wizard, accessibility and advanced settings remain.
- [ ] Phase 5 — FTP/FTPS and plain HLS: initial adapters and parser tests exist; local FTP/FTPS integration tests, HLS edge cases and end-to-end tests remain.
- [ ] Phase 6 — browser handoff: not implemented.
- [ ] Phase 7 — packaging: starter batch/installer/release files exist; reproducible Windows builds and VM validation remain.
- [ ] Phase 8 — hardening/compliance audit: not complete.
- [ ] Phase 9 — community and v1.0: not complete.

## Implemented inventory

### Phase 1 — HTTP/HTTPS
- [x] Direct HTTP/HTTPS transport with TLS verification inherited from urllib.
- [x] 1–32 byte-range segments, default 8, and single-stream fallback when ranges are unavailable.
- [x] Redirect handling, Content-Disposition filename parsing and sanitisation.
- [x] Retry/backoff for transient HTTP errors; numeric and HTTP-date Retry-After parsing; metadata-probe retries.
- [x] Atomic JSON state, ETag/Last-Modified identity checks and completed-segment recovery.
- [x] Sliding-window/EMA/average speed, ETA when known, per-segment speed and progress callbacks.
- [x] Thread-safe progress events, pause/resume/cancel controls and headless CLI.
- [ ] Dynamic segment reallocation/work stealing.
- [ ] Fully verified partial-segment crash/power-loss recovery; unfinished segments currently restart.
- [ ] Complete fault-injection tests: 429 server, redirect, dropped connection, wrong-size response, pause/cancel, disk-full and validator changes.
- [ ] Custom headers/cookies/auth/proxy/checksum/preallocation options and associated tests.

### Phase 2 — queue and local data
- [x] Priority/FIFO queue and bounded concurrency primitives.
- [x] Asynchronous DownloadManager with pause/resume/cancel hooks and progress events.
- [x] Cooperative global token-bucket speed limiter.
- [x] Start/stop schedule gate, extension-based categories, SQLite history and atomic JSON settings.
- [ ] End-to-end scheduler, pause/cancel and queue recovery tests; UI history/settings are only partially wired.

### Phase 3/4 — desktop UI and localization
- [x] Optional CustomTkinter dependency and GUI entry point.
- [x] Nepali default and English/Hindi JSON locales with English fallback.
- [x] Dark/light JSON themes and schema loader.
- [x] Add URL dialog, folder selection, background worker queue and live progress/ETA updates.
- [ ] Manual Windows UI smoke test, theme switching, tray/notifications, graph, clipboard/drop, wizard, shortcuts, HiDPI and accessibility.

### Phase 5 — protocol adapters
- [x] Initial FTP adapter; plaintext FTP is disabled unless explicitly opted in.
- [x] FTPS uses certificate verification and protected data connections.
- [x] Plain finite HLS media playlists only; master/live/byte-range/encrypted/DRM playlists are refused.
- [ ] Local FTP/FTPS server integration tests, HLS end-to-end fixtures, init-map support and broader failure tests.

## Validation
- GitHub Actions runs tests, Ruff and dependency-notice checks on Python 3.12–3.15.
- Recent Actions runs showed pytest passing (19 tests) before manager/protocol additions, while Ruff reported fixable issues. The newest commits are being revalidated; no green-current-HEAD claim until the latest run completes.
- Python 3.15 package installation and pytest have been exercised in CI; the Windows desktop runtime and GUI remain unverified.
- Linux CI cannot replace manual Windows 10/11 install, GUI, tray, DPI, installer and uninstall tests.

## Release blockers / human review
- Trademark clearance for “KRB DOWNLOADER”.
- Review all direct/transitive dependency and bundled asset licences.
- Verify credential storage before adding authenticated FTP/HTTP support.
- Verify privacy/security and browser-extension permissions.
- Manual Windows 10/11 testing, installer signing and distribution/legal review.
