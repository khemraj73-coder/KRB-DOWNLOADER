# Project progress

Last updated: 2026-12-30

## Rust + Tauri 2 edition — checkpoint 2026-12-30 (branch `rust/tauri2`)

Owner-approved rewrite. Plan, data migration and rollback: [MIGRATION_RUST.md](MIGRATION_RUST.md).
Python v0.5.x remains the stable release until parity.

### Done and verified (local `cargo test`/`clippy -D warnings`, UI smoke; CI on the PR)
- `krb-core` engine: Range probe, multi-connection segments, `.krbpart` + `.krbstate.json` resume across restarts (URL hash only), ETag/size change detection, retry with backoff + Retry-After, fail-fast 4xx, SHA-256 always computed and verified when given, global token-bucket speed limit, cancel cleanup, safe filenames + `name (1).ext` conflicts, Content-Disposition (incl. `filename*`), redirects.
- Queue manager: max concurrent, FIFO, pause/resume/cancel/retry/remove, pause-all/resume-all/clear-finished, `queue.json` persistence (interrupted jobs continue), scheduler window, live settings, events.
- Security: rusqlite 0.44 / bundled SQLite (fixes RUSTSEC-2026-0459 flagged by `cargo audit` on libsqlite3-sys 0.30).
- History in the **same** `history.sqlite3` as v0.x (+ `path`, `sha256`), secret-bearing URLs never stored; settings in the **same** `settings.json`, unknown keys preserved; one-time `backup-v0/`.
- Proxy (http/https/socks5), per-site headers, Netscape `cookies.txt` import, categories (+ per-category folders), clipboard capture (opt-in), batch add.
- Update check: GitHub Releases, semver incl. pre-release, skip version, per-OS/arch installer pick, installer verified against `SHA256SUMS` before the OS installer opens it; offline = silent.
- Browser-extension handoff on 127.0.0.1:8765, wire-compatible with v0.x and `browser-extension/` (exact origin, fresh random token, Host check, CORS, size/URL validation) — integration-tested.
- Plain HLS (finite, unencrypted media playlists; same refusal rules as v0.x: master/live/encrypted/DRM/byte-range/map refused; HTTPS→HTTP downgrade refused), resumable per segment — integration-tested.
- Live speed graph; shortcuts Ctrl/Cmd+N (new), Ctrl/Cmd+, (settings), Ctrl/Cmd+1–4 (tabs).
- CLI `krb-downloader-cli` (HTTP/HTTPS, resume with `--filename`, `--sha256`, `--header`, `--proxy`, `--limit`).
- Tauri 2 app: Downloads / History / Settings / About (premium, animated version, branding), update popup (Update now / Later / Skip), first-run folder picker, ne (default) / en / hi, dark/light/system, reduced motion, offline notice, bundled Devanagari font (OFL), no CDN.
- Tests: 29 unit + 11 engine integration (local Range server with fault injection) + 7 queue/HLS integration + 1 handoff contract; i18n key/placeholder test; Playwright smoke 4 sizes × 4 tabs × online/offline (no overflow, no console errors).
- CI `rust.yml`: fmt, clippy, tests (Linux/Windows/macOS), cargo/npm audit, installers (NSIS .exe, .msi, .dmg, .AppImage, .deb) with Linux launch smoke test, Android APK best-effort. `rust-release.yml`: pre-release tags `v*-*`, SHA256SUMS, direct files only.

### Remaining for parity / v1.0.0
| Item | Status |
| --- | --- |
| MSI installer | disabled for pre-releases (WiX needs numeric versions); returns with 1.0.0 |
| FTP/FTPS adapter | not started in Rust (Python has it; PR #2 has a starting point) |
| Tauri signed updater | needs owner secret `TAURI_SIGNING_PRIVATE_KEY` (see MIGRATION_RUST.md) |
| Android APK | CI best-effort job; storage permissions/download folder on Android need device testing |
| iOS | needs Apple signing (paid) → unsigned build only, not attempted |
| Web PWA | stays the Python-era `web/` app |
| Manual QA on real Windows/macOS/Android | pending |
| Move Python app to `legacy/`, bump 1.0.0 | at cut-over |

## Overall status (Python v0.x)

<em>Pre-release; not v1.0.</em> The repository contains a working implementation path for the HTTP/HTTPS engine, queue, Nepali-first desktop shell, FTP/FTPS and finite plain-HLS adapters, optional browser link handoff, and Windows packaging. `v0.2.0` was released on `2026-12-20` (commit `5796224`). Do not publish a v1.0 release until current-head CI, Windows manual QA, installer verification, and the human security/licence review are complete.

The current GitHub Actions run is the authority for automated status. A previous green run does not validate later commits. On `v0.2.0` (`5796224`), GitHub Actions CI run `50582861738` and Security audit run `50582861698` (plus scheduled run `50795359082`) all passed. Subsequent CI, dependency, supply-chain security and Rust 2.x Draft PR #2 audit updates on branch `arena/a07f3a92-krb-downloader` are recorded in [CI, dependency, security and Rust 2.x audit — 2026-12-24](RUST_AND_CI_AUDIT_2026-12-24.md).

## Platform status (owner rule: all six platforms must be fully functional)

| Platform | Status | Release file | Notes |
|---|---|---|---|
| Windows | पूर्ण / Full | `KRB-DOWNLOADER-Setup.exe` | cx_Freeze + Inno Setup, built in CI since 0.2.0 |
| macOS | आंशिक / Partial | `KRB-DOWNLOADER-macOS-arm64.dmg` | New in 0.3.0: unsigned Apple Silicon `.app`; not yet launched on a real Mac; Intel build pending |
| Linux | आंशिक / Partial | `KRB-DOWNLOADER-<ver>-amd64.deb`, wheel | New in 0.3.0: frozen bundle needs system Tk; `.deb` since 0.5.0, AppImage pending; GUI not yet launched in CI |
| Web | आंशिक / Partial → usable | `web/` PWA (zip removed in 0.5.0; Pages link pending) | New in 0.4.0: PWA with fetch-stream download, pause/resume (Range), history, ne/en, 3D tilt. Limited by CORS on cross-origin servers. GitHub Pages deploy needs Pages enabled in repo settings (owner action) |
| Android | छैन / None | — | Planned: Capacitor APK around the web UI |
| iOS | छैन / None | — | Planned: Capacitor unsigned IPA |

### अर्को कदम / Next steps
0. (0.5.0 done) Desktop update popup, web update/offline toasts, direct .dmg/.deb. Still open from MANDATE_2026-12-30: Linux AppImage; Windows portable .exe; Capacitor Android .apk (+update popup) and iOS .ipa; GitHub Pages (owner must enable); Playwright smoke in CI; Python app: dialog fit audit (about/settings use fixed geometry) and startup-time measurement.
1. (Done in 0.4.0) `web/` PWA + zip attached to release. Still to do for Web: Playwright smoke test in CI; queue persistence across reloads; optional GitHub Pages workflow once Pages is enabled.
2. Next: wrap `web/` with Capacitor (`mobile/` folder) for Android (debug-signed APK built in CI using `web/icons/android-foreground-1024.png`) and iOS (unsigned IPA on macOS runner using `web/icons/ios-1024.png`); use native HTTP plugin so CORS no longer limits mobile.
3. Linux: add an AppImage or `.deb` and an xvfb GUI smoke launch in CI; macOS: add an Intel (`macos-15-intel`) build and a launch smoke test.

## Phase checklist

- [x] Phase 1 — HTTP/HTTPS engine: byte-exact, resume, retry, redirect, privacy and partial-path safety coverage is implemented; current-head Python 3.12–3.15 CI and Windows packaging job passed on 2026-12-12. Dynamic work stealing is deferred as a post-v1.0 performance optimization.
- [x] Phase 2 — queue, scheduler, bandwidth, categories and persistence: bounded queue, lifecycle recovery, schedule, limiter and local persistence are implemented; concurrent claim/lifecycle stress tests pass. Editable category rules remain an optional deferred enhancement.
- [x] Phase 3 — desktop foundation implementation and automated checks are complete: Add URL, queue cards, progress, history, first-run and About flows are present. Native Windows UI, HiDPI and Nepali font rendering remain manual release checks.
- [x] Phase 4 — core usability polish is implemented: graph, themes, locales, keyboard shortcuts and opt-in clipboard. Tray, notifications, drag/drop and advanced mode remain deferred; accessibility sign-off is a manual release check.
- [x] Phase 5 — FTP/FTPS and finite plain-HLS adapters plus local byte-exact/refusal tests are implemented. Independent-server interoperability and certificate review remain manual release checks.
- [x] Phase 6 — authenticated loopback handoff and Chromium/temporary Firefox extensions are implemented and locally tested. Chrome/Edge/Firefox end-to-end testing and permission review remain manual release checks.
- [x] Phase 7 — cx_Freeze, Inno Setup, CI/release workflows and SHA-256 checksum generation are implemented and Windows CI builds pass. Clean Windows VM install/upgrade/uninstall remains a manual release check.
- [x] Phase 8 — automated hardening, privacy controls, fault-injection tests and dependency-notice checks are implemented. Human security, privacy, transitive-licence and accessibility review remains a release blocker.
- [x] Phase 9 — community documentation, hands-on manual QA guide and automated release-readiness checks are implemented: contributor guide, good-first-issue guide, translation/theme guides, issue/PR templates, citation metadata and release notes template. Human QA, trademark/legal review, original screenshots and maintainer sign-off remain release blockers; therefore v1.0 is not signed off.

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
- [x] Phase 1 baseline Python 3.12–3.15 CI passed (pytest, Ruff and licence-notice check; run 527, commit `e9482ae9ca03f1691dcbf48e52572e4dc1d5f44e`).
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
- [x] Concurrent queue-claim limit and parallel pause/resume/cancel lifecycle stress tests; current-head CI passes.
- [ ] Editable category rules are intentionally deferred as an optional UI enhancement; built-in extension categories remain available.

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
- [ ] Native Windows 10/11 GUI, HiDPI, Devanagari rendering and accessibility review (manual release gate).
- [ ] Tray, native notifications, drag/drop and simple/advanced mode are deferred enhancements.

### Phase 5 — protocol adapters
- [x] FTP adapter; plaintext FTP requires explicit opt-in and credentials/path input are bounded and checked.
- [x] FTPS uses a verified SSL context and protected data channel.
- [x] FTP transfers restart rather than resume without a stable validator.
- [x] Finite, unencrypted HLS media playlists; encrypted/DRM, master, live, byte-range, init-map, low-latency and unsupported playlist features are refused.
- [x] HLS redirects use the safe redirect handler; HTTPS playlists cannot downgrade to HTTP segments.
- [x] HLS playlist size and segment count are bounded; local HLS, FTP and FTPS test doubles cover byte-exact transfers and refusal paths.
- [ ] Validate interoperability with independent FTP/FTPS servers and rights-cleared HLS test assets (manual release gate).

### Phase 6 — browser handoff
- [x] Optional loopback service binds only to 127.0.0.1.
- [x] Fresh in-memory bearer token, constant-time token check, exact extension-origin allowlist, Host validation and bounded JSON body.
- [x] Chromium Manifest V3 and temporary Firefox extension manifests; extension only sends a user-selected context-menu link.
- [x] No page scanning, scraping, media sniffing, navigation interception or remote service.
- [x] Exact extension origin is displayed for pairing; no broad clipboard permission is required.
- [ ] Chrome, Edge and Firefox end-to-end testing on actual browsers and extension permission review (manual release gate).

### Phase 7 — packaging
- [x] cx_Freeze Windows build script and Inno Setup installer definition.
- [x] Windows CI build and tag-based release workflow.
- [x] Portable mode via `portable.flag`; settings/history stored in the adjacent `data/` folder.
- [ ] Clean Windows 10/11 VM launch, install/upgrade/uninstall, data preservation and signing review (manual release gate).

### Phase 9 — community and release preparation
- [x] Contributor guide, code of conduct, security policy, privacy statement, legal boundaries, good-first-issue guide, translation/theme guides and issue/PR templates.
- [x] Citation metadata, changelog and release-notes template.
- [x] Added `scripts/check_docs.py` to validate repository-local Markdown link targets and keep `CITATION.cff` version aligned with the application version; CI and release workflows run it.
- [x] Added `docs/MANUAL_QA_GUIDE.md` with Windows install/upgrade/uninstall, UI/accessibility, queue, browser, protocol and evidence-record procedures; actual execution remains a human release gate.
- [ ] Original screenshots from an actual manually tested Windows release build.
- [ ] Human trademark, privacy/legal, security and transitive-licence sign-off.
- [ ] Maintainer sign-off after all manual release gates pass.

## Validation and evidence

- GitHub Actions run 533 passed on commit `2289b1ff089f9ea77d06f74e27f17146cd884fdc`: pytest, Ruff and dependency-notice checks passed on Python 3.12–3.15; the Windows executable and Inno Setup installer build also passed. [Run 533](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49022770756).
- GitHub Actions run 534 passed on commit `7f150a4061241891ee6ca340b8fd7326c0e72e4e`: the full Python 3.12–3.15 test/lint/licence matrix and Windows build passed; the installer SHA-256 checksum was generated and included in the uploaded artifact. [Run 534](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49022975317).
- GitHub Actions run 535 passed on commit `271fa49426bc948607e29ac69837fb7a183266bc`, validating the release workflow's checksum attachment changes. [Run 535](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49022978333).
- GitHub Actions run 536 passed on commit `8a856abce090c283f4e128587425f664027ee9a9`: the Python 3.12–3.15 matrix, Windows tests, executable build, installer compilation, checksum generation and artifact upload all passed. [Run 536](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49023462036).
- Tests use local generated HTTP fixtures and local protocol test doubles; no copyrighted third-party download sources are used.
- CI evidence is automated build/test evidence only; it does not establish manual Windows GUI, clean-VM installer, independent protocol-server or real-browser validation.
- Source commit `afe71b9fc6e86ae27bc221f30969e9d30532c73d` passed run 538: Python 3.12–3.15 tests, Ruff, dependency-notice checks, documentation link/version checks, Windows tests, executable build, Inno Setup installer compilation, checksum generation and artifact upload all succeeded. [Run 538](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49024200559).
- Documentation follow-up commit `67474d71c49c76170f9e784a64ff8e61fc0fbeab` passed run 549. Commit `9b9392d054a99601952dc3ce6898bcd5c2f702e0` passed run 556: Python 3.12–3.15 tests, Ruff, dependency-notice checks, documentation checks, Windows executable build, Inno Setup installer compilation, SHA-256 generation and artifact upload all succeeded. [Run 556](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49025913235).
- The Windows CI artifact `KRB-DOWNLOADER-Windows-CI` (26,655,849 bytes) was uploaded successfully by run 556; it expires on 2027-03-12. GitHub reports artifact archive digest `sha256:1720ce188ac79f3d471365abf8f84b57e861d51e82eb81db1715df9546dc79fb`.
- Local verification on 2026-12-20 (Windows, Python 3.12): `python -m pytest -q` passed 165 tests, `python -m ruff check .` passed, and `scripts/check_licenses.py` / `scripts/check_docs.py` passed. This complements, but does not replace, the CI matrix and manual Windows/browser validation.
- No manual Windows desktop, clean-VM installer or real-browser test is claimed in this session.

## Release blockers / human review

- Trademark clearance for “KRB DOWNLOADER”.
- Review all direct/transitive dependency and bundled asset licences and notices.
- Human security review of URL/redirect handling, FTP credentials, FTPS certificate validation and browser-origin pairing.
- Windows 10/11 GUI, Devanagari font rendering, HiDPI, keyboard/accessibility and performance testing.
- Clean-VM install, upgrade, uninstall, portable-mode and data-retention testing.
- Installer signing, trademark/legal review and clean-VM/real-browser/manual validation.
- Release workflows now generate `Output/SHA256SUMS.txt`; verify the checksum against the published installer during release sign-off.
- Do not tag or announce v1.0 while any critical automated or human gate remains open.
- Documentation link/version checks are now part of both CI and tag-release workflows. CI run 563 and Security audit run 4 both completed successfully on commit `6051ea7`; `v0.2.0` release commit `5796224` subsequently passed CI run `50582861738`, Security audit run `50582861698` and scheduled Security audit run `50795359082`.
- CI, release and security workflows have been hardened with SHA-pinned Node.js 24-compatible actions (`checkout@v7.0.1`, `setup-python@v7.1.0`, `upload-artifact@v7.0.2`, `codeql-action@v4.39.7`, `action-gh-release@v3.1.0`), least-privilege `permissions:`, per-job `timeout-minutes`, a zero-dependency `headless-install` CI job, Ruff Bandit security linting (`S`), `scripts/audit_dependencies.py` dependency/licence inventory checks, `scripts/check_workflows.py`, and `.github/dependabot.yml`. Verified green on GitHub Actions commit `6364c0b` (push CI `51528172929`, PR #3 CI `51528181062`, push Security audit `51528172848`, PR #3 Security audit `51528181063`), including `headless-install`, Python 3.12–3.15, `windows-build` with Inno Setup 6 and SHA-256 self-check, CodeQL `security-extended`, `pip-audit --skip-editable --desc` and CycloneDX SBOM generation. Full evidence and the read-only audit of Draft PR #2 (`rust-v2-rewrite`) are recorded in [RUST_AND_CI_AUDIT_2026-12-24.md](RUST_AND_CI_AUDIT_2026-12-24.md).
- Completed full line-level audit of Draft PR #2 (`rust-v2-rewrite@8ce63c8`) against Python `main` and the Rust 2.x master specification, documented in [GAP_ANALYSIS.md](GAP_ANALYSIS.md), executed local Python baseline benchmarks via `scripts/benchmark_baseline.py` and recorded them in [BENCHMARKS.md](BENCHMARKS.md) (with Rust explicitly marked `NOT MEASURED` due to missing `cargo`/`rustc` and blocked `crates.io`/`static.rust-lang.org` in the sandbox), and prepared `git apply --check`-verified Milestone 0 patches and `cargo-deny.toml` under `docs/rust-v2-patches/` (`01-harden-rust-workflows.patch`, `02-fix-security-and-parity-gaps.patch`, `cargo-deny.toml`, `apply_on_rust_branch.sh`). Python `src/krb_downloader/` and `main` remain untouched; applying the Rust patches on `rust-v2-rewrite` requires a maintainer-controlled checkout of `rust-v2-rewrite` (blocked here by Arena's fixed session branch lock and sandbox proxy).
- Authored and clean-room-verified the complete Milestones 1–3 + Integration/Benchmarks/Fuzz patch bundle (`01..06`) for `rust-v2-rewrite@8ce63c8` under `docs/rust-v2-patches/`: `03-milestone1-engine-and-parity.patch` (lock-free segmented writer, resume/conflict/mirror/checksum/MD5, token-bucket bandwidth, authenticated `127.0.0.1:8765/download` loopback, scheduling, lifetime stats & legacy rollback, embedded SIL OFL-1.1 `NotoSansDevanagari-Regular.ttf` + `rustybuzz` Devanagari shaping), `04-milestone2-protocols-and-media.patch` (`keyring 3.6.1` OS credential store, `rustls-ring`, pure-Rust SFTP `russh 0.49.2` + `russh-sftp 2.0.8` with SHA-256 host-key pinning, finite unencrypted DASH parser `quick-xml 0.37.5` refusing DRM/live streams, queue-integrated HLS workspace, cancellable FFmpeg media queue), `05-milestone3-power-tools-ux-reliability.patch` (batch `.txt`/`.csv`, link grabber, in-memory cookies, per-download Referer/UA, confirmed post-download commands & opt-in shutdown/sleep countdown, privacy-redacted logs/crash reports, secret-filtered export/import, shared CLI+GUI `portable.flag`, history search/filter, HiDPI 100%–200% zoom, Nepali/English/Hindi empty states, deterministic 200-iteration property invariants), and `06-integration-bins-benchmarks-and-fuzz.patch` (migrated `ftp.rs` to pure-Rust `RustlsFtpStream` + keyring CLI, fixed `hls.rs` temp collision + cancellation, switched `bin/media.rs` default from GPL `h264` to LGPL `mpeg4` + Pro actions, added `TransferKind::{Sftp, Dash}`, fixed all 3 `Args` literals + wired `--conflict`/`--mirror`/`--segments`/`--per-download-limit`/`--rollback-legacy-import`/lock-free `write_segment_slice` in `main.rs`, wired `lifetime_statistics`/`LoopbackServer`/history search/HiDPI/shortcuts into `gui.rs`, and added `benchmarks.rs`/`benchmark_harness.rs` and `rust/fuzz/` targets). Added `scripts/verify_rust_patches.py`, `tests/test_browser_extension.py`, and `tests/test_rust_v2_patch_verifier.py` into CI. Verified sequential `git apply` of `01..06`, `tree-sitter-rust` AST parse across all 43 `.rs` files (14,949 lines, 0 AST errors), 23/23 `lib.rs` modules, 3/3 `Args` literals, and browser-extension MV3 security invariants. Rust `cargo build/clippy/test/audit/deny` and Rust benchmarks remain honestly marked unverified/unmeasured until run on `rust-v2-rewrite` with Rust 1.85.1+.

- Completed a full 43-file line-by-line static audit of the Rust 2.x crate (including live upstream verification of crate manifests, features, licences, MSRVs, and exact Rust APIs via `api.github.com`) and added `07-compile-security-msrv-and-parity-fixes.patch` plus corrected `cargo-additions-m1-m2.toml`, `cargo-deny.toml`, and `apply_all_on_rust_branch.sh` (`01..07`). Fixed all identified static compile errors (`pub mod benchmarks;`, `write_segment_slice` 4-arg calls, `MirrorList::from_urls`, `TokenBucket::consume`, `DownloadQueue::{pause,resume}`), all 13 MSRV `1.85.1`-breaking Rust `1.88` let-chains (E0658), missing direct Cargo dependencies/features (`egui`, `ed25519-dalek`, `keyring` pure-Rust `async-secret-service` + `crypto-rust`, `tokio` `sync`, `windows-sys` `Win32_Security_Cryptography`, `suppaftp` `rustls-ring`), `cargo-deny.toml` unverified clarify hashes, security gaps (real Ed25519 `verify_strict`, Windows `BCryptGenRandom`, multi-packet `Content-Length` + `application/json` + `Vary: Origin` loopback, FTP embedded URL password refusal, ISO/IEC 23009-1 DASH `dynamic` default), `tests/segmented.rs` worker-count mismatch, clippy/unused warnings, real library fuzz targets, and `installer/windows.iss` packaging of all 4 binaries + OFL font. Upgraded `scripts/verify_rust_patches.py` to detect all of these automatically in CI; clean-room apply `01..07` verified across 43 `.rs` files (15,201 lines, 0 `tree-sitter-rust` AST errors, 0 let-chains). Rust `cargo build/clippy/test/audit/deny` and Rust benchmarks remain honestly marked `UNVERIFIED` / `NOT MEASURED` until applied on `rust-v2-rewrite` with Rust `1.85.1+`.
- Advanced Step 4 (Rust 2.x execution readiness, CI/verification/benchmark pipeline, and final static audit): completed live upstream API verification for the remaining crates (`russh-sftp@f479846b`, `suppaftp@v8.0.2`, `quick-xml@v0.37.5`), audited all `#[cfg(...)]` Unix/Windows platform gates and all 7 integration tests, added `default-run = "krb-downloader"` and machine-readable same-machine benchmark output (`RUST_BENCH_JSON` / `KRB_BENCH_JSON_OUT`, loopback validator-protected resume overhead, CLI `--version` startup/RSS) to `07-compile-security-msrv-and-parity-fixes.patch`, authored `08-rust-ci-verification-and-benchmark-gate.patch` (SHA-pinned `.github/workflows/rust-verify.yml` with read-only `workflow_dispatch` lockfile/`rustfmt` bootstrap artifact path, clippy `--locked --all-targets -- -D warnings`, 3-OS test matrix incl. `macos-15-intel`, 5-binary CLI smoke tests, `cargo audit`, `cargo deny`, nightly fuzz compile check, same-machine Python vs Rust benchmark comparison artifact, and Inno Setup Windows x64 installer verification, plus `workflow_dispatch` on `rust.yml` and `apply_all_on_rust_branch.sh` updated for `01..08`), added `scripts/compare_benchmarks.py` + `tests/test_benchmark_compare.py`, authored `docs/RUST_V2_EXECUTION_RUNBOOK.md`, and expanded `scripts/verify_rust_patches.py`, `tests/test_rust_v2_deliverables.py`, and `tests/test_rust_v2_patch_verifier.py`. Rust compilation, audits, installer builds, and Rust performance benchmarks remain honestly marked `UNVERIFIED` / `NOT MEASURED` until executed on `rust-v2-rewrite` with Rust `1.85.1+`.
- Completed deep line-by-line compile/clippy/runtime/schema audit across all 43 patched `.rs` files, all 7 integration tests, `rust-verify.yml`, `cargo-deny.toml`, and `scripts/compare_benchmarks.py`, resolving 9 concrete pre-CI bugs (unused imports in `src/main.rs`, single-stream `--per-download-limit` throttling, `--help` support in `src/bin/krb-import-python.rs`, per-frame font atlas rebuild in `gui.rs::update()`, dead XML allocation in `proptest_invariants.rs`, real child-process RSS and real single-stream resume overhead in `benchmarks.rs`/`benchmark_harness.rs`, OS-family normalization and `cpu_model` matching in `compare_benchmarks.py`, CI proxy env isolation and `--manifest-path fuzz/Cargo.toml` in `rust-verify.yml`, and `Unlicense`/`0BSD` permissive allowances in `cargo-deny.toml`).
- Completed remaining automatable engineering deliverables on `arena/a07f3a92-krb-downloader`: authored `docs/RUST_PARITY_MATRIX.md` + `scripts/check_parity_matrix.py` (`tests/test_rust_parity_matrix.py`) covering every Python CLI flag, settings key, SQLite column, locale, and extension manifest; built the 1-command honest Rust 2.x execution & gate runner `scripts/run_rust_v2_gates.py` (`tests/test_rust_v2_gates_runner.py`); added Python-to-Rust migration schema compatibility + `node --check` JS syntax + live loopback contract verifier `scripts/verify_python_migration_compat.py` (`tests/test_python_migration_compat.py`); added local-only end-to-end HTTP/HLS/FTP/FTPS-TLS/loopback/privacy verification harness `scripts/verify_local_protocols.py` (`tests/test_local_protocol_interop.py`); and integrated `check_parity_matrix.py` and `node --check browser-extension/*.js` into `.github/workflows/ci.yml` and `tests/test_browser_extension.py`. All external/manual release blockers (real Rust `cargo`/`rustc` execution on `rust-v2-rewrite`, clean Windows 10/11 VMs, real Chrome/Edge/Firefox pairing, independent FTP/FTPS/HLS servers, installer signing, trademark clearance, and qualified human legal/security sign-off) remain honestly open.
- Merged PR #3 (`arena/a07f3a92-krb-downloader` -> `main`, merge commit `8229b2f2eb386a15fc0dbdb92c354eb770780e64`) on explicit user instruction with 6/6 GitHub Actions green on `main` (`CI`, `Security audit`, and Dependabot update runs) and `src/krb_downloader/` runtime logic preserved untouched.
- Authored `09-sync-workflows-and-rust-ci-hardening.patch` (`docs/rust-v2-patches/01..09`): fixed `.github/workflows/rust.yml` on `rust-v2-rewrite@8ce63c8` to install Linux X11/OpenGL dev headers (`pkg-config`, `libx11-dev`, `libxcursor-dev`, `libxrandr-dev`, `libxi-dev`, `libgl1-mesa-dev`) for `eframe`/`egui` and isolate proxy env vars, and synced hardened `ci.yml`, `release.yml`, `security.yml`, `dependabot.yml`, `CITATION.cff`, `THIRD_PARTY_NOTICES.md`, `pyproject.toml`, aligned `0.2.0` metadata, the 3 audited `# noqa` annotations, verification scripts, and `docs/RUST_PARITY_MATRIX.md` onto `rust-v2-rewrite@8ce63c8` — eliminating all 23 pre-hardening workflow policy errors across `ci.yml`, `release.yml`, and `security.yml` and achieving 0 policy errors across all 7 workflow YAML files after sequential `git apply` of `01..09` (verified clean-room via `scripts/verify_rust_patches.py --repo-root . --base-ref origin/rust-v2-rewrite`). Also added privacy-safe release-evidence collector `scripts/collect_release_evidence.py` (`tests/test_release_evidence.py`), upgraded `.github/PULL_REQUEST_TEMPLATE.md`, `.github/ISSUE_TEMPLATE/{bug_report,feature_request}.yml`, and refreshed `docs/GOOD_FIRST_ISSUES.md` while keeping `src/krb_downloader/` runtime logic untouched. All Rust compilation/benchmark gates, clean Windows VM QA, real browser pairing, independent server interop, trademark clearance, and qualified human legal review remain honestly open.
