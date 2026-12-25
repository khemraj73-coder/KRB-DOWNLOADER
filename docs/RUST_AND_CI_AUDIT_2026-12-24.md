# CI, dependency, security and Rust 2.x audit — 2026-12-24

This audit records verified repository, CI, dependency, security and Draft PR #2 (`rust-v2-rewrite`) findings inspected on `2026-12-24`. It is engineering evidence only; it does not approve a v1.0 release or authorize cutting over from Python `main` to Rust.

## 1. Verified baseline on `main` (`v0.2.0`)

- Branch: `main`, commit `57962240025195831bdef68275b5dd0f4dbb5c79`, tag `v0.2.0`, published `2026-12-20`.
- GitHub Release `v0.2.0`: published `KRB-DOWNLOADER-Setup.exe` (12,966,301 bytes) and `SHA256SUMS.txt` (92 bytes).
- GitHub Actions CI run `50582861738` on `5796224`: passed Python 3.12, 3.13, 3.14, 3.15 test/lint/licence/doc checks and Windows executable + Inno Setup installer + checksum build.
- GitHub Actions Security audit run `50582861698` on `5796224`: passed CodeQL security-extended analysis and `pip-audit`.
- Scheduled GitHub Actions Security audit run `50795359082` on `main`: passed CodeQL security-extended analysis and `pip-audit`.
- Note: GitHub's Dependabot Alerts API reports that Dependabot alerts are currently disabled in repository settings.

## 2. CI, dependency and security updates on branch `arena/a07f3a92-krb-downloader`

The following supply-chain, CI and security improvements are implemented on this branch without modifying branding or weakening any privacy/legal invariant:

### GitHub Actions and Dependabot
- Pinned every GitHub Action across `ci.yml`, `release.yml` and `security.yml` to verified immutable 40-character commit SHAs with version comments:
  - `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1` (`v7.0.1`)
  - `actions/setup-python@6d4fd22b20465ccc0f7354476588e8df7c9ca0e0` (`v7.1.0`)
  - `actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9` (`v7.0.2`)
  - `github/codeql-action@536ab0cf61cdc964bbc218ac93b5274e7c297b2c` (`v4.39.7`)
  - `softprops/action-gh-release@b8fc24e13ab96efed5a0dd7ec0e96411a26065e3` (`v3.1.0`, upgraded from `v2` for verified asset digests and safer publishing)
- Added explicit least-privilege `permissions:` blocks per workflow and per job (`ci.yml` defaults to `contents: read`; `security.yml` scopes `security-events: write` exclusively to the `codeql` job).
- Added `timeout-minutes` to every job, concurrency controls (`cancel-in-progress: ${{ github.event_name == 'pull_request' }}` on CI/security PR runs, `cancel-in-progress: false` on tag releases), `if-no-files-found: error` and explicit artifact retention windows.
- Added a `headless-install` CI job that installs the package with `--no-deps`, asserts `customtkinter` is absent, imports all headless engine/protocol/loopback modules, runs `krb-downloader --version`/`--help`, and builds a wheel.
- Added tag-to-`__version__` verification, bundled locale/theme resource verification, installer checksum self-verification, `$GITHUB_STEP_SUMMARY` reporting and `dependency-inventory.json` generation to Windows CI and release workflows.
- Added `.github/dependabot.yml` for weekly `pip` and `github-actions` updates (enable Dependabot security alerts in GitHub repository settings to activate automated advisory alerts alongside these update PRs).

### Dependencies, licences and static security gates
- Updated `pyproject.toml` minimum floors (`setuptools>=77`, `pytest>=8.4`, `ruff>=0.15`, `customtkinter>=5.2.2`, `darkdetect>=0.8`, `cx-Freeze>=7.2`, `wheel>=0.44`) and added explicit Python 3.12–3.15 classifiers.
- Enabled Ruff Bandit security rules (`S`) in `pyproject.toml` with documented inline justifications for audited `S310`/`S321` protocol boundaries and test-scoped ignores.
- Added `"packaging"` to `freeze.py` packages because `customtkinter 6.0.0` and `cx-Freeze 8.8.0` depend on `packaging`.
- Updated `THIRD_PARTY_NOTICES.md` and `scripts/check_licenses.py` to document direct, transitive and SHA-pinned CI action licences and explicitly reject `GPL`/`LGPL`/`AGPL` licence labels.
- Added `scripts/audit_dependencies.py` to generate a JSON dependency/licence inventory and enforce the no-GPL/LGPL bundle policy (accounting transparently for Linux-only `cx-Freeze` helper `patchelf` and Windows-only `cx-Freeze`/`freeze-core` build tools `cabarchive` [`LGPL-2.1-or-later`], `lief`, `python-msilib` and `striprtf`, none of which are bundled into `KRB DOWNLOADER.exe` or the Inno Setup installer).
- Added `scripts/check_workflows.py` to enforce YAML validity, SHA-pinned actions, no deprecated `@v4` actions, explicit `permissions:`, job `timeout-minutes`, required CI/security gates, and Dependabot coverage.
- Added deterministic local tests in `tests/test_ci_and_supply_chain.py` (preserving `os.environ` such as `SystemRoot` in subprocess tests for Windows compatibility) and updated `build.bat` to upgrade `pip`, run `pip check`, and run licence/doc checks before freezing.
- Verified on GitHub Actions (commit `9ae41dc`, PR #3):
  - CI push run `51527666085` and PR run `51527676078` all passed: `headless-install`, Python 3.12–3.15 test/lint/licence/doc/workflow suites, and `windows-build` (pytest, Ruff, licence/doc/workflow checks, `cx-Freeze` build, bundled locale/theme verification, strict dependency-licence inventory, Inno Setup 6 installer build, SHA-256 checksum self-verification and `KRB-DOWNLOADER-Windows-CI` artifact upload).
  - Security audit push run `51527666033` and PR run `51527676084` all passed: CodeQL `security-extended` analysis, Ruff Bandit (`S`), notice/workflow checks, `pip-audit --skip-editable --desc`, CycloneDX SBOM generation and `KRB-DOWNLOADER-Dependency-Inventory` artifact upload.

## 3. Audit of Draft PR #2 (`rust-v2-rewrite`)

PR #2 (`WIP: Begin KRB DOWNLOADER 2.x Rust rewrite`) was inspected read-only on `2026-12-24`. Per the repository's own cutover contract (`docs/RUST_PARITY_ACCEPTANCE.md`) and branch policy, Python `main` remains stable and `rust-v2-rewrite` is **not** merged into `main`.

### Current PR #2 CI status
- Head commit inspected: `8ce63c8e6296645c0b327cea35458199331d6391` (`style(rust): apply canonical rustfmt formatting`), following `ecfa68c396d04217dd439623193660b7ef116a30` (`feat(queue): classify HLS playlists in shared transfer jobs`).
- Runs on `8ce63c8` (`50853844400` Rust rewrite CI, `50853844327` CI, `50853844118` Security audit) are all in `action_required` state with 0 seconds elapsed, awaiting manual maintainer approval on GitHub because the preceding commit `8ce63c8` was pushed by `github-actions[bot]`.
- Preceding run `50853763407` (`Rust rewrite CI` on `ecfa68c`) failed on all three matrix OSes:
  - `macos-latest` timed out waiting for a hosted runner (`The job was not acquired by Runner of type hosted even after multiple attempts` — GitHub macOS arm64 runner capacity issue).
  - `ubuntu-latest` and `windows-latest` failed at `cargo fmt --all -- --check` (subsequently auto-formatted by run `50853763475` in `8ce63c8`, whose PR checks now await approval).
- Windows installer run `50853763433` passed on `ecfa68c`, but emitted GitHub Actions deprecation warnings for Node.js 20 actions (`actions/checkout@v4`, `actions/upload-artifact@v4`).

### Concrete findings to address on `rust-v2-rewrite`
1. **Approve pending PR checks or stop auto-pushing as `github-actions[bot]`:** Pushing formatting fixes via `github-actions[bot]` triggers GitHub's `action_required` gate on PR #2 and leaves CI paused until manually approved. Replace bot auto-commits with a local/CI formatting check, or approve runs `50853844400`, `50853844327`, `50853844118` in GitHub Actions.
2. **Eliminate deprecated Node.js 20 actions and broad write permissions in Rust workflows:** `.github/workflows/rust-release.yml`, `rustfmt-autofix.yml` and `windows-installer.yml` still reference `actions/checkout@v4` and `actions/upload-artifact@v4` (now deprecated on GitHub Actions runners) and use broad `permissions: contents: write` / `persist-credentials: true`. Upgrade them to SHA-pinned Node.js 24-compatible actions (`checkout@v7.0.1`, `upload-artifact@v7.0.2`) and least-privilege permissions matching `main`.
3. **Stabilize macOS CI runner matrix in `.github/workflows/rust.yml`:** Add `fail-fast: false` and consider pinning an available hosted macOS runner label (e.g., `macos-15-intel` or `macos-14`) if `macos-latest` arm64 queue timeouts recur.
4. **Close protocol-validation parity gap in `rust/src/transfer.rs`:** `RemoteSource::parse` rejects credentials, fragments and ambiguous FTP targets, but does not reject explicit port `0` (`url.port() == Some(0)`, e.g. `http://example.com:0/file.bin`), whereas Python `main` rejects port `0` across HTTP, FTP and HLS. `TransferJob::new` also does not check for control characters in `id` or `destination`.
5. **Audit outdated Rust crate versions in `rust/Cargo.toml`:** `rusqlite = "0.32"` (with `bundled` C SQLite), `eframe = "0.31.1"` and `windows-sys = "0.59"` lag behind newer releases; updating them and re-running `cargo audit` / licence inventory is recommended before any cutover candidate.
6. **Keep PR #2 Draft:** All manual Windows 10/11 QA, FTP/FTPS & HLS full queue/GUI integration, scheduling, clipboard confirmation, browser handoff, complete Nepali/English/Hindi localization, accessibility, licence/legal review and signing gates in `docs/RUST_PARITY_ACCEPTANCE.md` remain open.

## 4. Unresolved human release gates

Manual Windows 10/11 VM testing, Devanagari/HiDPI/accessibility review, Chrome/Edge/Firefox pairing, independent FTP/FTPS/HLS server interoperability, package/asset inspection, code signing, trademark clearance and qualified legal review remain open v1.0 release blockers.
