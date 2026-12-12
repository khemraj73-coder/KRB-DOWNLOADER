# Project progress

Last updated: 2026-12-12

## Overall status

<em>Pre-release; not v1.0.</em> The repository contains a working implementation path for the HTTP/HTTPS engine, queue, Nepali-first desktop shell, FTP/FTPS and finite plain-HLS adapters, optional browser link handoff, and Windows packaging. Do not publish a v1.0 release until current-head CI, Windows manual QA, installer verification, and the human security/licence review are complete.

The current GitHub Actions run is the authority for automated status. A previous green run does not validate later commits. This workspace cannot reach GitHub for a local clone, so no local pytest/Ruff result is claimed.

## Phase checklist

- [x] Phase 1 — HTTP/HTTPS engine: byte-exact, resume, retry, redirect, privacy and partial-path safety coverage is implemented; current-head Python 3.12–3.15 CI and Windows packaging job passed on 2026-12-12. Dynamic work stealing is deferred as a post-v1.0 performance optimization.
- [ ] Phase 2 — queue, scheduler, bandwidth, categories and persistence: queue and settings UI are present; finish remaining category-rule editing and concurrency/restart stress coverage.
- [ ] Phase 3 — desktop foundation: Add URL, queue cards, progress, history, first-run and About flows are present; native Windows UI and Nepali font rendering still need manual review.
- [ ] Phase 4 — usability/accessibility: graph, themes, locales, keyboard shortcuts and opt-in clipboard are present; tray, notifications, drag/drop, advanced mode and full accessibility are deferred.
- [ ] Phase 5 — FTP/FTPS and HLS: adapters and local test coverage are present; real-server interoperability and certificate review remain.
- [ ] Phase 6 — browser handoff: Chromium and temporary Firefox extension paths are documented; browser end-to-end testing and permission review remain.
- [ ] Phase 7 — packaging: cx_Freeze, Inno Setup and CI/release workflows are present; clean Windows VM install/upgrade/uninstall is not yet verified.
- [ ] Phase 8 — hardening/compliance: automated tests are expanding; human security, privacy, licence and accessibility review remains.
- [ ] Phase 9 — community and v1.0: contributor/legal docs exist; release checklist, screenshots from a real tested UI, and final human sign-off remain.

## Implemented inventory

### Phase 1 — HTTP/HTTPS engine
- [x] Direct HTTP/HTTPS transport with verified TLS and truthful `KRB-DOWNLOADER/<version>` User-Agent.
- [x] Bounded 1–32 range workers, default 8, strict Content-Range validation and single-stream fallback.
- [x] Redirect validation: credential-free HTTP(S) only, HTTPS downgrade blocked, sensitive custom headers stripped on cross-origin redirects.
- [x] Identity content encoding is requested; unexpected compressed HTTP/HLS responses are refused to protect byte-range and output integrity.
- [x] HTTP/FTP/HLS partial outputs reject pre-planted symlinks, directories and hard-linked files.
- [x] Header name/value/size validation; reserved transport headers cannot be overridden.
- [x] Numeric and HTTP-date Retry-After, 429 handling, bounded backoff and interruptible waits.
- [x] Validator-backed resume with ETag/Last-Modified, atomic sidecar state and fsync-before-offset updates.
- [x] State stores URL/header fingerprints rather than raw URLs or header values.
- [x] SHA-256 verification, safe filename handling, Windows reserved-name protection and shared conflict policies.
- [x] Unknown-size, empty, one-byte, interrupted, changed-validator, corrupted-state, disk-space and range-fallback tests.
- [x] Sliding-window/EMA/average speed, ETA only when size is known, per-segment speed and thread-safe events.
- [x] Pause/resume/cancel, cancellation cleanup and cooperative global bandwidth limiting.
- [x] Custom headers and HTTP/HTTPS proxy support; proxy credentials and malformed proxy URLs are rejected.
- [x] Current-head Python 3.12–3.15 CI passed (pytest, Ruff and licence-notice check; run 527, commit `e9482ae9ca03f1691dcbf48e52572e4dc1d5f44e`).
- [x] Existing local tests cover disk-space refusal, interrupted reads/retries, validator mutation, corrupted state, invalid ranges and fallback; add further long-duration/adversarial cases only when a concrete gap is identified in later security review.
- [ ] Dynamic work stealing/segment reallocation is intentionally deferred; fixed range workers remain bounded.

### Phase 2 — queue and local data
- [x] Priority/FIFO queue, bounded concurrency and asynchronous DownloadManager.
- [x] Pause/resume/cancel state handling, cancellation races and graceful shutdown recovery.
- [x] Shared token-bucket bandwidth limiter with pause/cancel-aware waits and rate-aware chunk sizing.
- [x] Local start/stop scheduling gate; settings accept local `YYYY-MM-DD HH:MM` times. Stop time prevents new starts; active downloads continue.
- [x] Extension-based categories, SQLite history, schema migration and atomic JSON settings.
- [x] Sensitive and malformed URLs are not written to history; legacy signed/credential URLs are purged.
- [x] Desktop controls for concurrency, global speed limit, schedule and download folder.
- [ ] Editable category rules and extended process-crash/concurrency stress tests.

### Phase 3/4 — desktop UI
- [x] Optional CustomTkinter desktop app; engine/CLI remain headless.
- [x] Nepali default, English fallback and Hindi; locale-key parity tests.
- [x] Validated dark/light JSON themes and live switching.
- [x] Add URL, queue cards, pause/resume/cancel, folder selection and local history.
- [x] Determinate/indeterminate progress bars, live speed/ETA and 60-second graph.
- [x] First-run welcome/disclaimer/folder wizard and About dialog.
- [x] Keyboard shortcuts Ctrl+N and Ctrl+Q.
- [x] Clipboard monitoring is opt-in/off by default and requires confirmation.
- [x] Browser handoff requests are routed to the UI thread and shown as normal queue cards.
- [ ] Native Windows 10/11 GUI, HiDPI, Devanagari rendering and accessibility review.
- [ ] Tray, native notifications, drag/drop and simple/advanced mode are deferred enhancements.

### Phase 5 — protocol adapters
- [x] FTP adapter; plaintext FTP requires explicit opt-in and credentials/path input are bounded and checked.
- [x] FTPS uses a verified SSL context and protected data channel.
- [x] FTP transfers restart rather than resume without a stable validator.
- [x] Finite, unencrypted HLS media playlists; encrypted/DRM, master, live, byte-range, init-map, low-latency and unsupported playlist features are refused.
- [x] HLS redirects use the safe redirect handler; HTTPS playlists cannot downgrade to HTTP segments.
- [x] HLS playlist size and segment count are bounded; local HLS, FTP and FTPS test doubles cover byte-exact transfers and refusal paths.
- [ ] Validate interoperability with independent FTP/FTPS servers and real-world but rights-cleared HLS test assets.

### Phase 6 — browser handoff
- [x] Optional loopback service binds only to 127.0.0.1.
- [x] Fresh in-memory bearer token, constant-time token check, exact extension-origin allowlist, Host validation and bounded JSON body.
- [x] Chromium Manifest V3 and temporary Firefox extension manifests; extension only sends a user-selected context-menu link.
- [x] No page scanning, scraping, media sniffing, navigation interception or remote service.
- [x] Exact extension origin is displayed for pairing; no broad clipboard permission is required.
- [ ] Chrome, Edge and Firefox end-to-end testing on actual browsers and extension permission review.

### Phase 7 — packaging
- [x] cx_Freeze Windows build script and Inno Setup installer definition.
- [x] Windows CI build and tag-based release workflow.
- [x] Portable mode via `portable.flag`; settings/history stored in the adjacent `data/` folder.
- [ ] Current-head Windows build, clean-VM launch, upgrade/uninstall, data preservation and signing review.

## Validation and evidence

- GitHub Actions run 527 passed on current `main` commit `e9482ae9ca03f1691dcbf48e52572e4dc1d5f44e` (2026-12-12): pytest, Ruff and dependency-notice checks passed on Python 3.12, 3.13, 3.14 and 3.15; the Windows packaging job also built the executable and Inno Setup installer successfully. [Run 527](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49020412832).
- Tests use local generated HTTP fixtures and local protocol test doubles; no copyrighted third-party download sources are used.
- This is automated build/test evidence only; it does not establish manual Windows GUI, clean-VM installer or real-browser validation.
- No manual Windows desktop, clean-VM installer or real-browser test is claimed in this session.

## Release blockers / human review

- Trademark clearance for “KRB DOWNLOADER”.
- Review all direct/transitive dependency and bundled asset licences and notices.
- Human security review of URL/redirect handling, FTP credentials, FTPS certificate validation and browser-origin pairing.
- Windows 10/11 GUI, Devanagari font rendering, HiDPI, keyboard/accessibility and performance testing.
- Clean-VM install, upgrade, uninstall, portable-mode and data-retention testing.
- Installer signing, legal review and release-artifact checksum verification.
- Do not tag or announce v1.0 while any critical automated or human gate remains open.
