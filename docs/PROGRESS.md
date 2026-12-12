# Project progress

Last updated: 2026-12-12

## Overall status
Active pre-release development. The repository now contains the first integrated desktop/engine foundation, but it is not a finished v1.0 product. Current-head CI and Windows packaging must pass before release claims. Manual Windows 10/11 GUI, installer, accessibility and security reviews remain mandatory.

## Phase checklist
- [ ] Phase 1 — HTTP/HTTPS engine: first-pass implementation and tests exist; crash-safe partial-segment recovery, work stealing, fault injection and advanced options remain.
- [ ] Phase 2 — queue/scheduler/limits/categories/history/settings: queue manager, concurrency, limiter, schedule gate and local persistence exist; edge-case and recovery validation remain.
- [ ] Phase 3 — GUI foundation: CustomTkinter shell, add URL, background queue, live progress, locale and theme infrastructure exist; Windows GUI smoke test and usability work remain.
- [ ] Phase 4 — GUI polish: Hindi locale and basic theme files exist; graph, tray, notifications, clipboard/drop, wizard, advanced settings and accessibility remain.
- [ ] Phase 5 — FTP/FTPS and plain HLS: initial adapters and parser tests exist; local protocol integration and edge-case tests remain.
- [ ] Phase 6 — browser handoff: secure loopback endpoint and user-initiated browser extension exist; desktop pairing UI and end-to-end browser testing remain.
- [ ] Phase 7 — packaging: cx_Freeze build script, Inno Setup script and Windows CI/release workflow exist; Windows build is being validated; clean-VM install/upgrade/uninstall remains.
- [ ] Phase 8 — hardening/compliance audit: not complete.
- [ ] Phase 9 — community and v1.0: not complete.

## Implemented inventory

### Phase 1 — HTTP/HTTPS
- [x] Direct HTTP/HTTPS transport with TLS verification inherited from urllib.
- [x] 1–32 byte-range segments, default 8, and single-stream fallback when ranges are unavailable.
- [x] Redirect handling, Content-Disposition filename parsing and sanitisation.
- [x] Retry/backoff for transient errors; numeric and HTTP-date Retry-After parsing; metadata-probe retries.
- [x] Atomic JSON state, ETag/Last-Modified identity checks and completed-segment recovery.
- [x] Sliding-window/EMA/average speed, ETA when known, per-segment speed and progress callbacks.
- [x] Thread-safe progress events, pause/resume/cancel controls and CLI.
- [ ] Dynamic segment reallocation/work stealing.
- [ ] Fully verified partial-segment crash/power-loss recovery; unfinished segments currently restart.
- [ ] Complete fault-injection tests for 429, redirects, dropped connections, wrong lengths, pause/cancel, disk-full and validator changes.
- [ ] Proxy, checksum, preallocation and advanced credential/cookie configuration with secure storage.

### Phase 2 — queue and local data
- [x] Priority/FIFO queue, bounded concurrency and asynchronous DownloadManager.
- [x] Pause/resume/cancel hooks and progress event forwarding.
- [x] Shared token-bucket bandwidth limiter and start/stop schedule gate.
- [x] Extension-based categories, SQLite history and atomic JSON settings.
- [ ] Queue restoration after process restart and complete scheduler/pause/cancel integration tests.
- [ ] UI settings/history screens and configurable category rules.

### Phase 3/4 — desktop UI
- [x] Optional CustomTkinter desktop shell and GUI launcher.
- [x] Nepali default; English and Hindi locale resources with English fallback.
- [x] Dark/light JSON theme resources and schema validation.
- [x] Add URL dialog, folder selection, bounded background queue and live speed/ETA.
- [x] Local settings and SQLite history are connected to the desktop shell.
- [ ] Live theme switching, speed graph, tray, notifications, clipboard monitor, drag/drop, first-run wizard, simple/advanced modes, keyboard shortcuts, HiDPI and accessibility.
- [ ] Manual Windows GUI smoke test and native Devanagari rendering review.

### Phase 5 — protocol adapters
- [x] FTP adapter with plaintext FTP disabled unless explicitly opted in.
- [x] FTPS uses certificate verification and protected data connections.
- [x] Plain finite HLS media playlists only; master/live/byte-range/encrypted/DRM playlists are refused.
- [ ] Local FTP/FTPS integration tests, HLS end-to-end fixtures, init-map support, conflict policy and broader failure tests.

### Phase 6 — browser handoff
- [x] Loopback-only listener binds to 127.0.0.1.
- [x] Bearer-token authentication, constant-time comparison, exact extension-origin allowlist, host validation, request-size limit and HTTP(S)-only URL validation.
- [x] Browser extension adds a context-menu action only for an explicitly selected link; no page scanning or automatic interception.
- [ ] Pairing-token generation/display, desktop start/stop integration and end-to-end Chrome/Edge/Firefox testing.

### Phase 7 — packaging
- [x] Isolated cx_Freeze build script; it is not imported by normal package installation.
- [x] Inno Setup installer definition and Windows CI/release workflow.
- [ ] Verify current Windows build, installer output, app launch, portable data location, upgrade/uninstall and clean-VM behaviour.
- [ ] Code signing and release metadata review.

## Validation
- GitHub Actions tests Python 3.12–3.15, runs pytest, Ruff and dependency-notice checks.
- One complete earlier CI run passed all four Python versions, tests, Ruff and licence checks. Later protocol, loopback and packaging changes are being revalidated; do not assume current HEAD is green until the newest run finishes.
- Windows packaging now runs in a separate Windows CI job. Linux CI cannot replace native GUI and clean-VM tests.
- No claim is made that a human has performed Windows desktop testing in this session.

## Release blockers / human review
- Trademark clearance for “KRB DOWNLOADER”.
- Review direct/transitive dependency and bundled asset licences.
- Verify credential storage before adding authenticated FTP/HTTP workflows.
- Pairing-token lifecycle, extension permissions and loopback security review.
- Windows 10/11 GUI, installer, upgrade/uninstall, accessibility and performance testing.
- Installer signing, legal review and distribution readiness.
