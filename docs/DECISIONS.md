# Decisions

## 2026-12-12 — standard library first
The HTTP engine, threading, persistence and CLI use the Python standard library. This reduces runtime dependencies and improves compatibility. urllib verifies TLS by default. Retry, Range and resume correctness remain our responsibility.

## 2026-12-12 — CustomTkinter desktop shell
CustomTkinter is an optional GUI dependency; the HTTP engine and CLI remain importable without it. UI work is isolated under `ui/`.

## 2026-12-12 — cx_Freeze instead of PyInstaller
Use cx_Freeze (PSF licence) plus Inno Setup for Windows packaging. This aligns with the project's no-GPL/LGPL-bundles policy. The freezer build script is isolated from normal setuptools installation.

## 2026-12-12 — protocol boundaries
FTP plaintext requires explicit opt-in; FTPS uses certificate validation and protected data connections. HLS is restricted to finite, unencrypted media playlists. Master, live, byte-range, init-map, low-latency and encrypted/DRM playlists are refused. HLS playlists are size- and segment-count-bounded.

## 2026-12-12 — browser handoff security
The browser extension acts only on a user-selected link context-menu item. It does not inspect pages or intercept navigation. The desktop listener binds to 127.0.0.1, authenticates a fresh in-memory bearer token and requires an exact extension-origin allowlist. Chromium and temporary Firefox development manifests are supplied.

## 2026-12-12 — sensitive URL and header handling
Persistent resume state stores URL and request-header hashes, not raw URLs or header values. Resume across sessions requires a remote ETag or Last-Modified validator. URLs with query strings, fragments or embedded credentials are excluded from local history. Legacy sensitive history rows are purged. Headers, proxy credentials and pairing tokens are not stored in settings. Sensitive custom headers are stripped on cross-origin redirects; HTTPS-to-HTTP redirects are blocked.

## 2026-12-12 — local schedule format
Desktop scheduling uses local, timezone-naive `YYYY-MM-DD HH:MM` values. A stop time prevents new downloads from starting; active downloads continue. Schedule changes take effect after restarting the application.

## 2026-12-12 — encoded response and partial-path safety
HTTP/HLS requests ask for identity content encoding and refuse compressed representations rather than risk saving bytes that do not match byte-range offsets. HTTP, FTP and HLS refuse symlinked, directory and hard-linked partial output paths before writing.

## 2026-12-12 — fixed-range workers for v1.0
Keep the HTTP worker count bounded and range boundaries deterministic. Dynamic work stealing adds state migration complexity and is deferred as a post-v1.0 performance optimization unless benchmarks demonstrate a correctness-preserving need.

## 2026-12-12 — Phase 1 validation evidence
The current `main` commit `e9482ae9ca03f1691dcbf48e52572e4dc1d5f44e` passed GitHub Actions run 527: pytest, Ruff and licence-notice checks on Python 3.12–3.15, plus the Windows executable and Inno Setup installer build. This closes the Phase 1 automated validation gate; it does not replace manual Windows, browser, security or legal review.

## Deferred enhancements
System tray, native notifications, drag/drop, simple/advanced modes, editable category rules, per-download speed limits, full accessibility certification and bundled Devanagari fonts remain outside the v1.0 release gate. A font will be bundled only after the exact file and OFL licence are verified.

## 2026-12-12 — queue stress coverage and category-rule scope
Keep built-in extension categories deterministic and safe for v1.0. A user-editable category-rule editor is deferred until a validated, accessible UI can be designed; custom rules are not accepted from untrusted settings. Added parallel queue-claim and lifecycle stress tests to verify the concurrency cap and cancellation transitions.

## 2026-12-12 — installer integrity metadata
Windows CI and release workflows generate a SHA-256 checksum file beside the Inno Setup installer and include it in uploaded/released artifacts. A successful checksum-generation step does not replace maintainer verification of the exact published file.

## 2026-12-12 — Phase 2–8 engineering completion evidence
The core implementation, automated local tests and Windows packaging workflow are recorded as complete. Manual Windows VM, real-browser, independent protocol-server, accessibility, security, licence and legal reviews remain explicit v1.0 release blockers. Community/release sign-off is not complete until those external checks and original tested-UI screenshots are supplied.

## 2026-12-12 — documentation integrity gate
Validate repository-local Markdown links and ensure CITATION.cff version matches the single application version source in CI and the Windows release workflow. This catches broken contributor/release navigation and stale citation metadata before packaging. It does not replace manual legal, licence or platform review.

## 2026-12-24 — CI supply-chain hardening and dependency/licence automation
Pin all GitHub Actions in `.github/workflows/` to verified immutable commit SHAs, enforce least-privilege `permissions:` and per-job `timeout-minutes`, add a dedicated zero-dependency `headless-install` CI check, enable Ruff Bandit security rules (`S`), add `scripts/audit_dependencies.py` (JSON dependency/licence inventory with strict no-GPL/LGPL bundle enforcement) and `scripts/check_workflows.py`, and add `.github/dependabot.yml` for weekly `pip` and `github-actions` updates. Upgrade `softprops/action-gh-release` to `v3.1.0` for verified asset digests and enforce tag-to-`__version__` consistency on tag releases.

## 2026-12-24 — build-platform-only helper classification for cx-Freeze
`cx-Freeze 8.8.0` pulls in `cabarchive` (`LGPL-2.1-or-later`) on Windows and `patchelf` (`GPL-3.0-or-later`) on Linux exclusively as build-time helpers for MSI/CAB/ELF processing; neither is imported or bundled into `KRB DOWNLOADER.exe` or the Inno Setup installer. `scripts/audit_dependencies.py` classifies `patchelf` as `build-linux-only` and Windows-only `cx-Freeze`/`freeze-core` helpers (`cabarchive`, `lief`, `python-msilib`, `striprtf`) as `build-windows-only`, while continuing to fail `--strict-licenses` on any GPL/LGPL/AGPL package in `runtime-core`, `runtime-gui`, `build`, `dev` or `transitive`, and `scripts/check_licenses.py` continues to reject any GPL/LGPL/AGPL table label in `THIRD_PARTY_NOTICES.md`.

## 2026-12-24 — keep Python main stable while auditing Draft PR #2 (rust-v2-rewrite)
Keep Python `main` as the stable application and rollback path. Do not merge `rust-v2-rewrite` or publish a Rust cutover release while parity and manual Windows/browser/legal gates remain open. Record Draft PR #2 CI failures (`action_required` bot-pushed runs, `macos-latest` runner capacity timeout, deprecated Node.js 20 actions, `RemoteSource::parse` port-0 validation gap and outdated Cargo crates) in `docs/RUST_AND_CI_AUDIT_2026-12-24.md`.

## 2026-12-24 — Rust 2.x platform blockers, legal boundary for BitTorrent/Magnet, and LGPL FFmpeg defaults
1. **Transparent platform blockers and handoff packaging:** Arena locks this session to `arena/a07f3a92-krb-downloader` (forbidding checkout/push to `rust-v2-rewrite`), and this sandbox lacks `cargo`/`rustc`/`ffmpeg` with `crates.io` and `static.rust-lang.org` blocked by proxy allowlist. Rather than silently skipping or fabricating Rust results, we preserved Python `main` untouched, measured the real Python `0.2.0` baseline via `scripts/benchmark_baseline.py` (`docs/BENCHMARKS.md`, Rust columns marked `NOT MEASURED`), authored the full gap analysis and Milestones 0–6 architecture (`docs/GAP_ANALYSIS.md`), and packaged `git apply --check`-verified unified patches and `cargo-deny.toml` under `docs/rust-v2-patches/` for direct application on `rust-v2-rewrite`.
2. **No embedded BitTorrent/Magnet engine:** KRB DOWNLOADER 2.x will not ship an embedded BitTorrent/Magnet client because DHT/PEX/LSD peer discovery broadcasts user IP addresses to untrusted peers, conflicts with KRB DOWNLOADER's local-only privacy model, introduces large C++/copyleft networking attack surfaces, and creates copyright-abuse exposure.
3. **LGPL-safe FFmpeg default in Rust 2.x:** `rust/src/ffmpeg.rs` defaulted `ConvertOptions::default().video_codec` to GPL-only `libx264`, breaking CLI/media conversion on the bundled LGPL-only Windows FFmpeg build. The prepared Rust patch switches the default to LGPL-compatible `mpeg4` and probes `ffmpeg -buildconf` (`--enable-gpl`) before permitting GPL-only codecs (`libx264`/`libx265`).
4. **Pure-Rust TLS unification and EOL Action migration:** `rustsec/audit-check` is officially end-of-life upstream; Rust 2.x CI will use SHA-pinned `taiki-e/install-action` (`v2.91.7`) for `cargo-audit` and `cargo-deny`, and future FTP/FTPS work will migrate `suppaftp` from `native-tls` to `rustls-ring` to eliminate `openssl-sys` on Linux.

## 2026-12-24 — Milestones 1–3 Rust 2.x patch architecture, OFL-1.1 Devanagari font, and AST-verified handoff
1. **Sequential clean-room patch series (`01`–`05`):** Because Arena locks this session to `arena/a07f3a92-krb-downloader`, Milestones 1–3 were implemented as clean-room verified unified/binary patches stacked sequentially on `rust-v2-rewrite@8ce63c8` (`docs/rust-v2-patches/03-milestone1-engine-and-parity.patch`, `04-milestone2-protocols-and-media.patch`, `05-milestone3-power-tools-ux-reliability.patch`, plus `cargo-additions-m1-m2.toml` and `apply_all_on_rust_branch.sh`). Every patch passes `git apply --check` and applies cleanly in order onto a fresh `git archive` export of `8ce63c8`, and all 38 resulting Rust source/test files (14,331 lines) parse with zero errors under official `tree-sitter-rust` (`0.24.2`).
2. **Real SIL OFL-1.1 Devanagari font asset embedded in binary:** Downloaded static `NotoSansDevanagari-Regular.ttf` (`219,212` bytes, SFNT magic `00010000`, SHA-256 `385e78e6359a9d88a0f243d53b1209d7548361ba2194e2b9ec779bcaa7e8949d`) and upstream `OFL.txt` (SHA-256 `a216f6f8d85c7228093e0ee5e258d9d377e6671f68acb4db1930b29583d0f331`) from `notofonts/noto-fonts` and `google/fonts` and embedded them via `include_bytes!` + `rustybuzz 0.20.1` so Nepali and Hindi UI text renders conjuncts and matras cleanly on Windows, macOS, and Linux without requiring external OS font installation.
3. **Strict copyright, DRM, and protocol security boundaries:** `protocols/dash.rs` (`quick-xml 0.37.5`) unconditionally refuses DRM/encrypted manifests (`<ContentProtection>`, `cenc`, `cbcs`, Widevine/PlayReady/FairPlay markers), live/dynamic presentations (`type="dynamic"`, `availabilityStartTime`), and HTTPS-to-HTTP downgrade. `protocols/sftp.rs` (`russh 0.49.2` + `russh-sftp 2.0.8`) rejects credentials in URLs and enforces explicit SHA-256 host-key pinning (never silently accepting unknown host keys). `protocols/mod.rs` stores passwords exclusively in OS keyring (`keyring 3.6.1`) and builds pure-Rust `rustls-ring` configs for FTPS (`suppaftp/rustls-ring`, zero OpenSSL). `power_tools.rs` holds user-supplied Netscape cookies strictly in memory with `Debug` redaction and requires explicit user confirmation for post-download commands and opt-in shutdown/sleep countdowns. BitTorrent/Magnet remains intentionally excluded.
4. **Integration audit & Milestone 4 readiness (`06-integration-bins-benchmarks-and-fuzz.patch`):** Line-by-line review of existing `rust/src/` binaries and modules caught five concrete defects that would have broken compilation or licence compliance: (a) `main.rs` constructed `Args { ... }` in three places before the four Milestone 1 fields were added; (b) `bin/media.rs` still defaulted to GPL-only `h264` (`libx264`); (c) `ftp.rs` still used `NativeTlsFtpStream` (`native-tls`/OpenSSL on Linux); (d) `hls.rs` still used a shared `.krb-hls-part` temp filename; and (e) `transfer.rs` lacked `Sftp` and `Dash` variants. Patch `06` fixes all five, wires `LoopbackServer`, `lifetime_statistics()`, history search/filter, and HiDPI zoom into `gui.rs`, and adds `rust/src/benchmarks.rs`, `rust/tests/benchmark_harness.rs`, and `rust/fuzz/fuzz_targets/` so Milestone 4 verification can run immediately once applied. `scripts/verify_rust_patches.py`, `tests/test_browser_extension.py`, and `tests/test_rust_v2_patch_verifier.py` enforce these invariants automatically in GitHub Actions CI.
5. **Honest verification boundary:** Because `cargo`/`rustc`/`ffmpeg` are absent and `crates.io`/`static.rust-lang.org` are blocked in this sandbox, Rust compilation, `clippy -D warnings`, `cargo test`, `cargo audit`, `cargo deny`, and Rust performance benchmarks remain explicitly marked **UNVERIFIED / NOT MEASURED** until executed on `rust-v2-rewrite` in a Rust `1.85.1+` environment.
