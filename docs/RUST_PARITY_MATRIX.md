<!-- SPDX-License-Identifier: LicenseRef-KRB-Proprietary -->
<!-- Copyright (c) 2026 Khemraj Bhattarai -->

# KRB DOWNLOADER — Python `0.2.0` to Rust `2.0.0-alpha.1` Feature Parity Matrix

Date: `2026-12-24`  
Status: **STATICALLY MAPPED & AUDITED — Rust compilation & runtime execution remain UNVERIFIED until run on `rust-v2-rewrite` with Rust `1.85.1+`**  
Reference branch: `main` (`5796224`, Python `0.2.0`, untouched rollback baseline)  
Prepared target: `rust-v2-rewrite@8ce63c8` + `docs/rust-v2-patches/01..09` + `cargo-deny.toml`

This document fulfills the Python feature inventory and Rust parity mapping requirements in `docs/RUST_PARITY_ACCEPTANCE.md` (items 1 and 2). Every Python `0.2.0` capability below was inspected directly from `src/krb_downloader/`, `browser-extension/`, `installer/`, and `locales/`, and mapped to its exact Rust implementation in the prepared `01..09` patch series, automated test coverage, and required manual QA case.

---

## 1. Command-Line Interface (CLI) Parity

| Python `0.2.0` CLI (`src/krb_downloader/cli.py`) | Rust `2.0.0-alpha.1` Equivalent (`rust/src/`) | Automated Test Coverage | Manual QA Case |
|---|---|---|---|
| `--version` | `krb-downloader --version` (`clap` `#[command(version)]`) | `rust-verify.yml` CLI smoke test, `benchmark_harness.rs` | Verify version banner on Windows/Linux/macOS |
| `--help` / `-h` | All 5 binaries (`krb-downloader`, `-hls`, `-ftp`, `-media`, `krb-import-python`) | `rust-verify.yml` 5-binary `--help` smoke test | Verify readable help text on Windows console |
| `url` (positional direct URL) | `krb-downloader [URL]` (`main.rs`) | `tests/integration.rs`, `proptest_invariants.rs` | Direct HTTP/HTTPS download on clean Windows VM |
| `-o`, `--output` | `krb-downloader -o/--output <PATH>` (`main.rs`) | `tests/download.rs`, `tests/segmented.rs` | Download into Unicode/spaced Windows folder path |
| `-n`, `--segments` (1–32, default 8) | `krb-downloader --segments <1..=32>` (`main.rs`, `segment_engine.rs`) | `tests/segmented.rs`, `proptest_invariants.rs` | Segmented 8-connection HTTP download + fallback |
| `--protocol` (`auto`/`http`/`hls`/`ftp`/`ftps`) | Unified GUI queue `TransferKind` + dedicated `krb-downloader-{hls,ftp}` CLI binaries (`protocols/{hls_queue,dash,sftp}.rs`, `ftp.rs`) | `tests/protocols.rs`, `tests/security.rs` | Verify HTTP, FTP opt-in, FTPS, and finite HLS transfers |
| `--allow-plain-ftp` | `krb-downloader-ftp --allow-plaintext` (`bin/ftp.rs`, `ftp.rs`) | `tests/ftp_security.rs` | Confirm plain FTP refused without explicit flag |
| `--filename` (override filename in output dir) | `-o <dir>/<filename>` + Windows reserved-name sanitizer `safe_filename()` (`main.rs`, `segment_engine.rs`) | `tests/security.rs`, `proptest_invariants.rs` | Download `CON`/`NUL`/Unicode filename on Windows |
| `--conflict` (`rename`/`overwrite`/`skip`) | `krb-downloader --conflict <rename\|overwrite\|skip>` (`ConflictPolicy` in `segment_engine.rs`) | `tests/integration.rs` | Verify rename/overwrite/skip collision behavior |
| `--sha256` (64-hex digest) | `krb-downloader --expected-sha256 <HEX>` + `--queue-sha256-file` (`main.rs`, `segment_engine.rs`) | `tests/download.rs`, `tests/integration.rs` | Verify SHA-256 pass and mismatch cleanup |
| `--header "Name: Value"` (repeatable, in-memory only) | `krb-downloader --header "Name: Value"` (`parse_custom_headers` in `main.rs`, `download.rs`) | `tests/security.rs` | Verify reserved headers rejected & cross-origin strip |
| `--proxy <HTTP/HTTPS URL>` | `krb-downloader --proxy <URL>` (`validate_proxy_url` in `main.rs`, `download.rs`) | `tests/security.rs` | Verify embedded proxy credentials rejected |
| *(Rust 2.x additions)* | `--gui`, `--timeout`, `--history-db`, `--queue-file`, `--resume-queue`, `--clear-queue`, `--import-python-data-dir`, `--rollback-legacy-import`, `--max-concurrent`, `--mirror`, `--per-download-limit` | `tests/queue.rs`, `tests/legacy_import.rs`, `tests/segmented.rs` | Verify GUI launch, queue recovery & rollback import |

---

## 2. Settings Keys & Persistence Parity

All 11 keys in Python `DEFAULT_SETTINGS` (`src/krb_downloader/engine/storage.py`) and all 9 columns of Python's `downloads` table (`PRAGMA user_version = 2`) are explicitly accounted for in Rust `settings.rs` and `legacy_import.rs`:

| Python `0.2.0` Settings / Storage | Rust `2.0.0-alpha.1` Implementation | Migration & Parity Status |
|---|---|---|
| `language` (`"ne"` / `"en"` / `"hi"`) | `AppSettings::language: UiLanguage::{Nepali, English, Hindi}` (`settings.rs`) | Migrated in `legacy_import.rs::mapped_preferences()` (`"ne"->"nepali"`, `"hi"->"hindi"`) |
| `theme` (`"dark"` / `"light"`) | `AppSettings::theme: UiTheme::{Light, Dark, System}` (`settings.rs`) | Migrated in `legacy_import.rs::mapped_preferences()` |
| `max_concurrent` (`1..16`, default `3`) | `AppSettings::max_concurrent_downloads: u8` (`settings.rs`) | Migrated & clamped `1..=16` in `legacy_import.rs` |
| `segments` (`1..32`, default `8`) | `AppSettings::segments: u8` (`settings.rs`) | Migrated & clamped `1..=32` in `legacy_import.rs` |
| `speed_limit_bps` (`0` = unlimited) | `AppSettings::max_bandwidth_bytes_per_second: Option<u64>` (`settings.rs`) + `TokenBucket` (`segment_engine.rs`) | Migrated (`0 -> None`) in `legacy_import.rs` |
| `download_directory` (path string) | `AppSettings::download_directory: String` (`settings.rs`) | Migrated verbatim in `legacy_import.rs` |
| `update_skip_version` (`""` default, added 0.5.0) | Python-only: release version the user chose to skip in the update popup | Python-only UI preference; Rust 2.x uses signed updates |
| `update_checks` (`true` default since 0.5.0; Python only) | Opt-in Ed25519/minisign signed update check, **off by default** (`reliability.rs`) | Intentional security upgrade: unsigned/plain update checks are never enabled; Rust self-update verifies Ed25519 signatures and stays off unless opted in |
| `clipboard_monitor` (`false` default) | `AppSettings::clipboard_monitor: bool` (`settings.rs`) + confirmation dialog (`gui.rs`) | Migrated in `legacy_import.rs`; off by default with explicit confirmation |
| `reduce_motion` (`false` default, added 0.3.0) | `AppSettings::reduce_motion: bool` (`settings.rs`) — planned | Python-only UI preference for the card hover depth animation; Rust GUI must honour it before parity sign-off |
| `first_run` (`true` default) | `AppSettings::onboarding_completed: bool` (`settings.rs`) + first-run wizard (`gui.rs`) | Migrated (`onboarding_completed: true` after Python import so migrating users are not re-prompted unnecessarily) |
| `schedule_start_at` (`YYYY-MM-DD HH:MM` or `""`) | `AppSettings::schedule_start_at: Option<String>` (`settings.rs`, `schedule.rs`) | Migrated & strictly validated via `is_valid_local_schedule_timestamp()` in `legacy_import.rs` |
| `schedule_stop_at` (`YYYY-MM-DD HH:MM` or `""`) | `AppSettings::schedule_stop_at: Option<String>` (`settings.rs`, `schedule.rs`) | Migrated & validated (`stop > start`) in `legacy_import.rs` |
| Python SQLite `downloads` table (`id`, `url`, `filename`, `category`, `state`, `total_bytes`, `downloaded_bytes`, `created_at`, `completed_at`, `error`) | `legacy_import.rs` (`import_python_data`, SQLite Online Backup API, idempotent fingerprint batching, `rollback_legacy_import`) | Migrated into `legacy_download_history` + `download_history`; credential/query/fragment URLs skipped; free-form `error` text intentionally dropped to avoid leaking secrets; WAL source never mutated |
| Portable mode (`portable.flag` -> `data/`) | Shared CLI + GUI `resolve_data_dir()` (`reliability.rs`) + `KRB_DOWNLOADER_DOWNLOAD_DIR` | Parity implemented (`tests/portable_mode` / `tests/integration.rs`) |

---

## 3. Download Engine, Security & Privacy Parity

| Python `0.2.0` Capability (`src/krb_downloader/engine/`) | Rust `2.0.0-alpha.1` Implementation | Automated Test Coverage | Manual QA Case |
|---|---|---|---|
| Direct HTTP/HTTPS with verified TLS & honest `KRB-DOWNLOADER/<version>` UA | `reqwest` + pure-Rust `rustls` (`ring`) + `webpki-roots` (`download.rs`, `main.rs`) | `tests/download.rs`, `tests/security.rs` | Verify TLS cert validation on Windows |
| Strict redirect policy (credential-free HTTP(S), HTTPS->HTTP blocked, cross-origin sensitive header strip) | `download.rs` + `main.rs` (`same_origin`, redirect refusal) | `tests/security.rs` | Verify redirect refusal & header stripping |
| Identity `Content-Encoding` enforcement | `validate_identity_encoding()` (`main.rs`, `download.rs`) | `tests/security.rs` | Verify gzip-br refusal |
| Symlink / directory / hard-link partial path refusal | `segment_engine.rs` (`symlink_metadata`, `nlink > 1` check) | `tests/security.rs` | Verify restricted/symlink paths refused |
| Validator-backed resume (`ETag`/`Last-Modified`, `If-Range`, atomic sidecar + fsync) | `resume.rs` + `segment_engine.rs` (`write_all_at` positioned I/O, `MoveFileExW` atomic replace on Windows) | `tests/resume.rs`, `proptest_invariants.rs`, `benchmark_harness.rs` | Interrupt & resume 8 MiB file on Windows NTFS |
| Retry/Retry-After/429 bounded exponential backoff | `retry.rs` (`RetryPolicy`) | `tests/retry.rs` | Verify 429 Retry-After backoff |
| Bounded queue, priority, pause/resume/cancel, graceful restart recovery | `queue.rs` + `queue_persistence.rs` + `DownloadEngine` | `tests/queue.rs`, `tests/queue_persistence.rs` | Restart app mid-queue and verify clean recovery |
| Sensitive URL/credential/query exclusion from SQLite history | `storage.rs` + `legacy_import.rs` | `tests/storage.rs`, `tests/legacy_import.rs` | Confirm `?token=` URLs never persist |
| Global & per-download token-bucket bandwidth limiter | `TokenBucket` & `BandwidthRegistry` (`segment_engine.rs`, wired into both segmented and single-stream loops in `main.rs` and `queue.rs`) | `proptest_invariants.rs`, `tests/integration.rs` | Verify speed limit in GUI & CLI |

---

## 4. Protocols, Browser Handoff, Desktop UI & Packaging Parity

| Domain | Python `0.2.0` Implementation | Rust `2.0.0-alpha.1` Implementation | Automated Test Coverage | Manual QA Case |
|---|---|---|---|---|
| **FTP / FTPS** | `protocols/ftp.py` (explicit plaintext opt-in, verified TLS + protected data channel) | `ftp.rs` (`suppaftp` `rustls-ring`, zero OpenSSL, OS `keyring 3.6.1`, URL password refusal, queue-integrated `TransferKind::Ftp`) + `bin/ftp.rs` | `tests/ftp_security.rs`, `tests/protocols.rs` | Interop test against independent FTP & FTPS servers |
| **SFTP** | *(Rust 2.x addition)* | `protocols/sftp.rs` (`russh 0.49.2` + `russh-sftp 2.0.8`, SHA-256 host-key pinning, keyring password) | `tests/protocols.rs` | Verify host-key pin & keyring on Windows/Linux |
| **HLS** | `protocols/hls.py` (finite unencrypted only; refuses DRM/live/master/byte-range/init-map/low-latency) | `hls.rs` + `protocols/hls_queue.rs` (unique temp dir, bounded concurrency, queue-integrated, remux via LGPL-safe FFmpeg) + `bin/hls.rs` | `tests/protocols.rs`, `fuzz/fuzz_targets/hls_and_dash_parser.rs` | Test finite HLS sample & encrypted/live refusal |
| **DASH** | *(Rust 2.x addition)* | `protocols/dash.rs` (`quick-xml 0.37.5`, ISO/IEC 23009-1 `dynamic` default, unconditional DRM/`ContentProtection`/`cenc` refusal, `TransferKind::Dash`) | `tests/protocols.rs`, `fuzz/fuzz_targets/hls_and_dash_parser.rs` | Verify finite DASH & DRM refusal |
| **Media tools (FFmpeg)** | *(Rust 2.x Pro layer)* | `ffmpeg.rs` + `media_queue.rs` (cancellable async convert/trim/extract-audio/thumbnail/subtitles, `-progress pipe:1`, LGPL `mpeg4` default, `--enable-gpl` probe before GPL codecs) + `bin/media.rs` | `tests/media.rs` | Verify bundled LGPL FFmpeg DLL loading & cancel on Windows |
| **Browser handoff** | `integrations/loopback.py` + `browser-extension/{manifest.json,manifest.firefox.json,background.js,options.js,options.html}` | `loopback.rs` (`127.0.0.1:8765/download`, CSPRNG `BCryptGenRandom` / `/dev/urandom` >=32-char Bearer token, constant-time compare, exact `Origin` allowlist, `Host` check, `application/json` 415, `Vary: Origin`) reusing exact same MV3 `browser-extension/` | `tests/loopback.rs`, `tests/security.rs`, `tests/test_browser_extension.py`, `tests/test_local_protocol_interop.py` | Real Chrome, Edge & temporary Firefox pairing on Windows |
| **Desktop GUI & i18n** | `ui/app.py` (CustomTkinter, Nepali/English/Hindi, dark/light, 60 keys each in `locales/{en,ne,hi}.json`, 2 themes in `themes/`) | `gui.rs` + `fonts.rs` (native `eframe`/`egui`, embedded SIL OFL-1.1 `NotoSansDevanagari-Regular.ttf` + `rustybuzz` shaping, Nepali/English/Hindi, Light/Dark/System themes, 100%–200% HiDPI zoom, history search/filter, uncapped lifetime stats, keyboard shortcuts, redacted notifications) | `tests/settings.rs`, `tests/test_rust_v2_patch_verifier.py` | Manual Windows 10/11 UI, Devanagari glyph & HiDPI visual QA |
| **Packaging & licences** | `freeze.py` (cx_Freeze) + `installer/krb_downloader.iss` + `SHA256SUMS.txt` | `rust/installer/windows.iss` (Inno Setup x64, all 4 binaries + OFL font, optional pinned BtbN LGPL FFmpeg bundle, `SHA256SUMS.txt`) + `rust/deny.toml` (zero GPL/LGPL/AGPL, zero OpenSSL/native-tls/aws-lc-sys) | `rust-verify.yml` Windows installer job, `scripts/verify_rust_patches.py` | Clean Windows 10 & 11 VM install/upgrade/uninstall & checksum verification |

---

## 5. Explicit Legal & Product Non-Goals (Preserved Across Python & Rust)

- **No BitTorrent / Magnet engine:** Intentionally excluded per `docs/LEGAL_AND_COMPLIANCE.md` and `docs/DECISIONS.md` (peer IP broadcasting conflicts with local-only privacy model and introduces large C++/copyleft networking exposure).
- **No site scrapers / yt-dlp / DRM circumvention / paywall / CAPTCHA / rate-limit bypass / downloaded-file auto-execution / telemetry.**
- **No GPL/LGPL/AGPL linked or bundled dependencies:** Enforced by `scripts/audit_dependencies.py --strict-licenses`, `scripts/check_licenses.py`, and `rust/deny.toml` (`cargo deny`).

---

## 6. Honest Verification Boundary

Static parity mapping and schema/migration compatibility checks are verified automatically in CI via `scripts/check_parity_matrix.py` and `scripts/verify_python_migration_compat.py`. Real Rust compilation, `clippy -D warnings`, `cargo test --all-targets`, `cargo audit`, `cargo deny`, Windows installer build, Rust benchmark measurements, and manual Windows 10/11/browser/legal reviews remain **OPEN / UNVERIFIED** until executed per `docs/RUST_V2_EXECUTION_RUNBOOK.md` and `docs/RELEASE_CHECKLIST.md`.
