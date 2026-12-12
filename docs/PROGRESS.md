# Project progress

Last updated: 2026-12-12

## Phase checklist
- [x] Step 0 — repository skeleton, governance, legal/privacy and phase prompts.
- [ ] Phase 1 — Core HTTP/HTTPS engine (implementation started; validation and several requirements remain).
- [ ] Phase 2 — Queue, scheduler, limits, categories, history/settings.
- [ ] Phase 3 — GUI foundation, themes, Nepali/English i18n.
- [ ] Phase 4 — GUI polish, tray, graph, wizard, Hindi locale.
- [ ] Phase 5 — FTP/FTPS and plain non-DRM HLS.
- [ ] Phase 6 — browser integration.
- [ ] Phase 7 — packaging.
- [ ] Phase 8 — hardening/compliance audit.
- [ ] Phase 9 — community and v1.0.

## Phase 1 implementation inventory
- [x] Direct HTTP/HTTPS transport with TLS verification inherited from urllib.
- [x] 1–32 segment configuration, byte-range requests and single-stream fallback when ranges are ignored.
- [x] Redirect handling through urllib; Content-Disposition filename parsing and sanitisation.
- [x] Retry/backoff for transient download errors; numeric Retry-After handling.
- [x] Atomic JSON state files and ETag/Last-Modified identity checks.
- [x] Speed meter with injected clock, sliding window, EMA and optional ETA.
- [x] Thread-safe event queue option, pause/resume/cancel controls and headless CLI.
- [x] Local-only Range-capable fixture server and basic byte-exact tests.
- [ ] Dynamic segment reallocation / work stealing when a segment finishes early.
- [ ] Fully verified crash/power-loss resume for partial segments; current segmented resume skips completed segments and restarts unfinished segments.
- [x] Per-segment speed, aggregate sliding-window/EMA, average speed and ETA progress fields.
- [ ] Complete retry/fault-injection test coverage.
- [ ] HTTP-date Retry-After parsing and retry handling during metadata probe.
- [ ] Resume, pause/cancel, redirect, 429, dropped-connection, wrong-size and disk-full tests.
- [ ] Full custom header/cookie/auth/proxy/checksum/preallocation support.
- [ ] Run automated tests and lint on supported Python versions.

## Log — 2026-12-12
- Done: Step 0 repository documents/policies/prompts, Python package skeleton, first-pass HTTP engine, segmented progress reporting, CLI and local test fixture.
- Validation: no Python runtime is attached to the GitHub editing session. Tests and Ruff have NOT been executed. A workflow file is committed, but no Actions run is currently visible; therefore no green CI claim is made.
- Python 3.15: not executable in this session; compatibility remains unverified. Phase 1 runtime currently uses only the standard library.
- Next: run CI on Python 3.12–3.15; fix failures; complete unchecked Phase 1 requirements before marking it done.
- Open human review: trademark search for “KRB DOWNLOADER” and full dependency/asset licence review before release.
