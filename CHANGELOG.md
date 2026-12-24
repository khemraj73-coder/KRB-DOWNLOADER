# Changelog

## Unreleased
- Hardened GitHub Actions CI, release and security workflows: pinned all actions to verified immutable commit SHAs (`checkout@v7.0.1`, `setup-python@v7.1.0`, `upload-artifact@v7.0.2`, `codeql-action@v4.39.7`, `action-gh-release@v3.1.0`), enforced least-privilege `permissions:` and per-job `timeout-minutes`, added concurrency controls, `if-no-files-found: error`, tag-to-version verification, bundled resource verification, and installer SHA-256 self-verification.
- Added a zero-dependency `headless-install` CI job that installs `krb-downloader` without optional GUI dependencies, verifies `customtkinter` is absent, imports all headless engine/protocol/loopback modules, exercises the CLI entry point, and builds a wheel.
- Added `.github/dependabot.yml` for weekly `pip` and `github-actions` updates.
- Enabled Ruff Bandit security linting (`S`) in `pyproject.toml`, updated dependency floor ranges (`setuptools>=77`, `pytest>=8.4`, `ruff>=0.15`, `customtkinter>=5.2.2`, `wheel>=0.44`), added `packaging` to `freeze.py` packages, and hardened `build.bat` with `pip` upgrade, `pip check`, and licence/doc checks.
- Added `scripts/audit_dependencies.py` (JSON dependency/licence inventory and strict no-GPL/LGPL bundle check) and `scripts/check_workflows.py` (workflow and Dependabot policy validator), updated `THIRD_PARTY_NOTICES.md` and `scripts/check_licenses.py`, and added deterministic local tests in `tests/test_ci_and_supply_chain.py`.
- Synced release evidence for `v0.2.0` (`5796224`, CI run `50582861738`, Security audit runs `50582861698` and `50795359082`) across `docs/PROGRESS.md`, `docs/RELEASE_CHECKLIST.md` and `docs/DECISIONS.md`, and documented the read-only audit of Draft PR #2 (`rust-v2-rewrite`) in `docs/RUST_AND_CI_AUDIT_2026-12-24.md`.
- Completed full line-level gap analysis and Milestones 0–6 architecture blueprint for KRB DOWNLOADER 2.x (Rust) in `docs/GAP_ANALYSIS.md` (auditing `rust-v2-rewrite@8ce63c8` against Python `main` and the master prompt).
- Added `scripts/benchmark_baseline.py` (stdlib-only local loopback benchmark harness) and recorded real measured Python `0.2.0` baseline numbers with hardware specs in `docs/BENCHMARKS.md` (Rust columns explicitly marked `NOT MEASURED`).
- Added `git apply --check`-verified Milestone 0 patches targeting `rust-v2-rewrite@8ce63c8` under `docs/rust-v2-patches/` (`01-harden-rust-workflows.patch`, `02-fix-security-and-parity-gaps.patch`, `cargo-deny.toml`, `apply_on_rust_branch.sh`) without modifying Python `src/krb_downloader/` or `main`.

## 0.2.0 - 2026-12-20
- Verified the full local suite on Windows with Python 3.12: `python -m pytest -q` passed 165 tests, `python -m ruff check .` passed, and the licence-notice and documentation link/version checks passed. Version metadata bumped to 0.2.0 across the application, citation metadata and browser-extension manifests.
- Verified the contributor/release documentation and checksum-enabled CI on run 536: Python 3.12–3.15 checks and Windows executable/installer/checksum artifact build all passed.
- Verified the checksum-enabled tag release workflow on run 535; release artifacts now include the installer and `SHA256SUMS.txt`.
- Added concurrent queue stress coverage for the global active-download limit and parallel pause/resume/cancel lifecycles; Python 3.12–3.15 CI and Windows packaging passed (run 533).
- Windows CI and release workflows now generate and publish `SHA256SUMS.txt` alongside the installer; run 534 verified checksum generation and artifact upload.
- Verified Phase 1 against current `main`: GitHub Actions run 527 passed pytest, Ruff and licence-notice checks on Python 3.12–3.15, plus the Windows executable and Inno Setup installer build (commit `e9482ae9ca03f1691dcbf48e52572e4dc1d5f44e`).
- Added direct HTTP/HTTPS downloads with bounded range workers, strict Content-Range checks, single-stream fallback, validator-backed partial resume and atomic sidecar state.
- Added Retry-After/429 handling, interruptible retries, safe redirects, cross-origin secret-header stripping, custom header/proxy validation, HTTPS downgrade protection and identity-only content encoding.
- Refuse compressed representations and unsafe symlinked, directory or hard-linked partial output paths.
- Added SHA-256 verification, safe Windows filenames, conflict policies, unknown-size progress, sliding-window/EMA speed and ETA.
- Added pause/resume/cancel, cancellation cleanup, bounded priority queue, graceful shutdown recovery, global bandwidth limiting and local start/stop scheduling.
- Added SQLite history with schema migration, secure deletion and purging of signed, credential-bearing or malformed legacy URLs; JSON settings remain local and atomic.
- Added Nepali-first CustomTkinter desktop UI with English/Hindi, dark/light themes, queue cards, progress bars, 60-second graph, local history, first-run wizard, settings, About, keyboard shortcuts and opt-in clipboard confirmation.
- Added optional browser link handoff using a user-selected context-menu link, exact extension-origin pairing, ephemeral bearer token and authenticated 127.0.0.1 service; Chromium and temporary Firefox manifests are included.
- Added FTP with explicit plaintext opt-in, certificate-verified FTPS and finite unencrypted HLS media playlists. Unsupported/encrypted HLS features are refused; local protocol fixtures cover byte-exact transfers.
- Added cx_Freeze Windows build, Inno Setup installer, Windows CI/release workflows and portable.flag data-directory mode.
- Expanded local tests for resume corruption, ETag changes, disk space, redirects, header safety, cancellation, queue races, storage migration, FTP/FTPS, HLS and browser handoff.
- Project remains pre-release. Current-head CI and human Windows/browser/security/licence review must pass before v1.0; see docs/PROGRESS.md.
