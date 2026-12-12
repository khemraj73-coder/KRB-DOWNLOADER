# Project progress

Last updated: 2026-12-12

## Overall status
Active pre-release development. The repository now contains an integrated engine, queue, desktop foundation, protocol adapters, browser handoff and Windows packaging path. It is not yet a finished v1.0 product. Latest CI must pass and manual Windows 10/11 GUI, clean-VM installer, accessibility and security reviews remain mandatory.

## Phase checklist
- [ ] Phase 1 — HTTP/HTTPS engine: segmentation, validator-backed partial resume, state privacy, retries, checksum, headers and proxy support exist; work stealing and broader fault injection remain.
- [ ] Phase 2 — queue/scheduler/limits/categories/history/settings: manager, pause/resume/cancel, concurrency, limiter, scheduler, persistence and queue restoration exist; more integration and restart tests remain.
- [ ] Phase 3 — GUI foundation: CustomTkinter shell, Add URL, queue rows, live progress, locale/theme and history exist; manual Windows UI testing remains.
- [ ] Phase 4 — GUI polish: speed graph, Hindi, live themes, keyboard shortcuts and opt-in clipboard monitor exist; tray, notifications, drag/drop, advanced mode and accessibility remain.
- [ ] Phase 5 — FTP/FTPS and plain HLS: adapters and CLI integration exist; local FTP/FTPS integration and broader HLS tests remain.
- [ ] Phase 6 — browser handoff: opt-in pairing UI, ephemeral token, authenticated loopback server and context-menu extension exist; browser end-to-end and permission review remain.
- [ ] Phase 7 — packaging: cx_Freeze, Inno Setup and Windows CI/release workflows exist; current-head build and clean-VM install/upgrade/uninstall remain.
- [ ] Phase 8 — hardening/compliance audit: not complete.
- [ ] Phase 9 — community and v1.0: not complete.

## Implemented inventory

### Phase 1 — HTTP/HTTPS
- [x] Direct HTTP/HTTPS transport with verified TLS.
- [x] 1–32 byte-range segments, default 8, single-stream fallback and Content-Range validation.
- [x] Redirect handling, Content-Disposition filename parsing and sanitisation.
- [x] Numeric and HTTP-date Retry-After, retry/backoff, metadata-probe retry, 429 and redirect tests.
- [x] Validator-backed resume requiring ETag or Last-Modified.
- [x] Partial segment offsets persisted atomically; partial bytes from interrupted reads are written and fsynced before state advances.
- [x] Resume state stores URL/header hashes, never raw URL query strings or header values.
- [x] Sliding-window/EMA/average speed, ETA when known, per-segment speed and progress callbacks.
- [x] Thread-safe events, pause/resume/cancel controls, CLI.
- [x] Optional SHA-256 integrity check, custom headers and HTTP/HTTPS proxy configuration; proxy URLs with embedded credentials are rejected.
- [ ] Dynamic segment reallocation/work stealing.
- [ ] More fault-injection tests: disk full, validator mutation, server range mutation, long-running pause/resume and corrupted partial files.

### Phase 2 — queue and local data
- [x] Priority/FIFO queue, bounded concurrency and asynchronous DownloadManager.
- [x] Pause/resume/cancel, terminal states, progress events and stable IDs for restoration.
- [x] Shared token-bucket bandwidth limiter and start/stop schedule gate.
- [x] Extension-based categories, SQLite history and atomic JSON settings.
- [x] Queued/downloading/paused items restored from local history; HTTP engine resumes matching sidecar state.
- [x] UI controls for concurrency, global speed limit and download folder.
- [ ] Schedule and editable category controls; extensive concurrent cancellation and restart tests.
- [ ] Extensive concurrent cancellation, process-crash and queue-restoration tests.

### Phase 3/4 — desktop UI
- [x] Optional CustomTkinter shell and GUI launcher.
- [x] Nepali default; English and Hindi locales with English fallback.
- [x] Dark/light JSON themes, live theme switching and schema validation.
- [x] Add URL, folder selection, queue rows, pause/resume/cancel, local history, first-run wizard and settings dialog.
- [x] Live speed/ETA, determinate and indeterminate per-download progress bars, and 60-second speed graph.
- [x] Keyboard shortcuts Ctrl+N and Ctrl+Q.
- [x] Clipboard monitoring is opt-in/off by default and asks before adding links.
- [ ] Tray, notifications, drag/drop, first-run wizard, simple/advanced mode, accessibility and native Devanagari review.
- [ ] Manual Windows 10/11 GUI smoke test.

### Phase 5 — protocol adapters
- [x] FTP adapter with plaintext FTP disabled unless explicitly opted in.
- [x] FTPS uses certificate verification and protected data connections.
- [x] Finite unencrypted HLS media playlists; encrypted/DRM, master, live, byte-range, init-map and low-latency playlists are refused.
- [x] CLI protocol selection and explicit plain-FTP opt-in.
- [ ] Local FTP/FTPS integration server tests, HLS end-to-end fixtures, conflict policy and broader protocol failure tests.

### Phase 6 — browser handoff
- [x] Optional loopback listener binds only to 127.0.0.1.
- [x] Fresh in-memory bearer token, constant-time authentication, exact extension-origin allowlist, Host validation and bounded JSON body.
- [x] Desktop pairing UI copies token; extension uses a user-selected context-menu link only.
- [x] No page scanning, scraping, navigation interception or remote extension service.
- [ ] Chrome/Edge/Firefox end-to-end testing and extension permission review.

### Phase 7 — packaging
- [x] Isolated cx_Freeze build script; normal package installation does not import build tools.
- [x] Inno Setup installer definition, Windows CI build, tag release workflow and portable.flag data mode.
- [x] An earlier Windows CI run built the executable and installer successfully.
- [ ] Current-head Windows package rerun, clean-VM install/launch, upgrade/uninstall, signing and release metadata review.

## Validation
- GitHub Actions covers Python 3.12–3.15, pytest, Ruff and dependency-notice checks.
- Tests include local generated HTTP fixtures for segmented/single-stream, redirect, 429, dropped connections, partial resume, SHA-256, headers, queue/storage, locales/themes, FTP/HLS refusal and loopback security.
- An earlier complete CI run passed all four Python versions and an earlier Windows run built the executable and installer. Later resume/privacy/UI changes are being revalidated; only report current HEAD green after the newest workflow finishes.
- No claim is made that a human has performed Windows desktop testing in this session.

## Release blockers / human review
- Trademark clearance for “KRB DOWNLOADER”.
- Review direct/transitive dependency and bundled asset licences.
- Review FTP/FTPS credential handling and loopback/browser-origin security.
- Windows 10/11 GUI, Devanagari rendering, installer, upgrade/uninstall, accessibility and performance tests.
- Installer signing, legal review and distribution readiness.
