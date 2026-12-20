# Changelog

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
