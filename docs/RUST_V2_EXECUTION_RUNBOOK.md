<!-- SPDX-License-Identifier: LicenseRef-KRB-Proprietary -->
<!-- Copyright (c) 2026 Khemraj Bhattarai -->

# Rust 2.x Execution & Verification Runbook (Step 4)

This runbook is the exact, deterministic operating procedure for applying prepared patches `01`–`09` onto `rust-v2-rewrite`, resolving the stale `rust/Cargo.lock`, running every Rust verification gate (`fmt`, `clippy`, `test`, CLI smoke, `cargo audit`, `cargo deny`, fuzz compile, Windows installer), and capturing honest same-machine Rust 2.x benchmark measurements against the Python `0.2.0` baseline.

---

## 1. Honest Verification Status (As of 2026-12-25)

No Rust toolchain (`rustc`/`cargo`) is present in this Arena sandbox, and outbound network access to `crates.io` is blocked. Accordingly, **no Rust compilation, lint, test, audit, or Rust benchmark result has been fabricated or claimed as passing.**

| Verification Gate | Status | Evidence / Notes |
|---|---|---|
| Sequential patch application `01`–`09` onto `rust-v2-rewrite@8ce63c8` | **VERIFIED (clean-room)** | `scripts/verify_rust_patches.py --repo-root . --base-ref origin/rust-v2-rewrite` applies `01..09` + `cargo-deny.toml` cleanly, verifies all 43 Rust files, and validates all 7 `.github/workflows/*.yml` files with 0 policy errors |
| Static Rust syntax, balanced delimiters, MSRV `1.85.1`, struct literals, cross-module symbols, upstream crate APIs (`russh`, `russh-sftp`, `suppaftp`, `rustls`, `quick-xml`, `keyring`, `egui`, `rustybuzz`, `windows-sys`) | **VERIFIED (static)** | Audited against upstream source on `api.github.com` |
| Workflow hygiene across all 7 workflows (`ci.yml`, `release.yml`, `security.yml`, `rust.yml`, `rust-release.yml`, `windows-installer.yml`, `rust-verify.yml`) | **VERIFIED (static)** | Validated via `scripts/check_workflows.py` & `scripts/verify_rust_patches.py` (0 policy errors after Patch `09`) |
| Python `0.2.0` baseline measurements | **VERIFIED (measured)** | `docs/BENCHMARKS.md` (Linux x86_64, Python `3.12.3`) |
| `cargo generate-lockfile` & refreshed `rust/Cargo.lock` | **UNVERIFIED** | Existing `rust/Cargo.lock` on `8ce63c8` is stale after patches `01..07`; guaranteed to fail `--locked` until regenerated |
| `cargo fmt --all -- --check` | **UNVERIFIED** | Requires Rust `1.85.1+` with `rustfmt` |
| `cargo clippy --locked --all-targets -- -D warnings` | **UNVERIFIED** | Requires Rust `1.85.1+` with `clippy` |
| `cargo test --locked --all-targets` (3-OS matrix: Linux, Windows, `macos-15-intel`) | **UNVERIFIED** | Requires Rust `1.85.1+` |
| 5-binary CLI `--help` smoke tests | **UNVERIFIED** | Requires `cargo build --locked --release` |
| `cargo audit --file Cargo.lock` | **UNVERIFIED** | Requires Rust toolchain + `cargo-audit` |
| `cargo deny --locked --config deny.toml check licenses bans sources` | **UNVERIFIED** | Requires Rust toolchain + `cargo-deny` |
| Fuzz targets compile (`cargo +nightly check` in `fuzz/`) | **UNVERIFIED** | Requires nightly Rust toolchain |
| Windows Inno Setup installer (`KRB-DOWNLOADER-Setup-*.exe`) | **UNVERIFIED** | Requires `windows-latest` + Inno Setup 6 |
| Rust 2.x benchmark numbers (`< 300 ms` startup, `< 60 MiB` RSS, segmented throughput/resume, queue ops) | **NOT MEASURED** | Must be measured on the same machine as Python `0.2.0` via `benchmark_harness` + `scripts/compare_benchmarks.py` |

---

## 2. Pre-Flight Preconditions

1. **Keep `main` untouched as the stable Python `0.2.0` release and rollback path.**
2. Patch `09-sync-workflows-and-rust-ci-hardening.patch` already syncs the hardened CI/security/release workflows and verification scripts onto `rust-v2-rewrite`, so `scripts/benchmark_baseline.py`, `scripts/compare_benchmarks.py`, `scripts/check_workflows.py`, and `scripts/check_parity_matrix.py` are present immediately after applying `01..09`.
3. Explicitly switch to `rust-v2-rewrite` on a clean working tree:
   ```bash
   git fetch origin
   git checkout rust-v2-rewrite
   git pull --ff-only origin rust-v2-rewrite
   ```
4. Confirm Rust `1.85.1+` (MSRV target: `1.85.1`) and OS build headers (Linux only — pure-Rust stack requires **no** `libssl-dev`, **no** `libdbus-1-dev`, **no** `libappindicator3-dev`, and **no** `libgtk-3-dev`; also installed automatically in `rust.yml` and `rust-verify.yml` after patches `08` and `09`):
   ```bash
   rustc --version   # must be >= 1.85.1
   cargo --version
   # Linux (Ubuntu/Debian) X11/OpenGL headers for eframe/egui:
   sudo apt-get update && sudo apt-get install -y --no-install-recommends \
     pkg-config libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
   ```

---

## 3. Applying Patches `01`–`09`

Always run dry-run verification first, then apply:

```bash
# Dry-run check (refuses to run unless current branch is rust-v2-rewrite)
./docs/rust-v2-patches/apply_all_on_rust_branch.sh --dry-run

# Apply patches 01..09 and install rust/deny.toml
./docs/rust-v2-patches/apply_all_on_rust_branch.sh --apply
```

Alternatively, use the 1-command stdlib gate runner `scripts/run_rust_v2_gates.py` (never runs `git push`, refuses `--apply-patches` off `rust-v2-rewrite`, and honestly records missing tools as `UNAVAILABLE` / `NOT MEASURED`):

```bash
# Inspect environment & planned gates safely without modifying anything
python3 scripts/run_rust_v2_gates.py --dry-run

# On rust-v2-rewrite with Rust 1.85.1+: apply 01..09, regenerate Cargo.lock, run fmt/clippy/test/smoke/audit/deny/fuzz/benchmarks
python3 scripts/run_rust_v2_gates.py --apply-patches --out-json rust-v2-report.json --out-md rust-v2-report.md
```

---

## 4. Resolving the Stale `rust/Cargo.lock` & Formatting

Because patches `03`, `04`, `05`, `06`, and `07` add pure-Rust crates (`egui`, `ed25519-dalek`, `rustybuzz`, `russh`, `russh-sftp`, `quick-xml`, `keyring`, `rustls`, `webpki-roots`, `tokio/sync`, `windows-sys/Win32_Security_Cryptography`) and remove `native-tls`, the existing 4,356-line `rust/Cargo.lock` from `8ce63c8` **will fail `cargo ... --locked`** until regenerated.

Choose **one** of the two safe bootstrap paths:

### Path A — Local Rust `1.85.1+` Checkout

```bash
cd rust
cargo generate-lockfile
cargo fmt --all
cd ..
git status --short
```

Commit the applied patches, refreshed `rust/Cargo.lock`, and any `rustfmt` adjustments to `rust-v2-rewrite`.

### Path B — GitHub Actions Read-Only Bootstrap (No Local Rust Toolchain)

1. Ensure `scripts/benchmark_baseline.py` and `scripts/compare_benchmarks.py` exist on the checked-out branch (for same-machine benchmark comparison).
2. Commit and push the applied `01..09` patches onto `rust-v2-rewrite`.
3. In GitHub Actions, run workflow **`Rust 2.x Verification & Benchmark Gate`** (`rust-verify.yml`) via **Run workflow** with **`bootstrap_lockfile_and_fmt = true`**.
   - This job has `permissions: contents: read` and **never runs `git push`**.
   - It generates `rust/Cargo.lock` and `rustfmt.patch` inside the ephemeral runner and uploads artifact `rust-bootstrap-lockfile-and-fmt`.
4. Download `rust-bootstrap-lockfile-and-fmt`, copy `rust/Cargo.lock` and apply `rustfmt.patch` locally, inspect the diff, and commit to `rust-v2-rewrite`.
5. Re-run **`Rust 2.x Verification & Benchmark Gate`** with **`bootstrap_lockfile_and_fmt = false`**.

---

## 5. Full Verification Gate Sequence (Step 4 Acceptance)

Once `rust/Cargo.lock` is committed and up to date, run every gate below (locally or via `rust-verify.yml` with `bootstrap_lockfile_and_fmt = false`):

```bash
cd rust

# 1. Lockfile freshness, formatting, and strict Clippy (MSRV 1.85.1)
cargo generate-lockfile && git diff --exit-code Cargo.lock
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings

# 2. All unit & integration tests (run on Linux, Windows, and macOS x86_64)
cargo test --locked --all-targets

# 3. Release build & 5-binary CLI smoke test
cargo build --locked --release
EXT=""; [[ "$OSTYPE" == "msys" || "$OSTYPE" == "win32" ]] && EXT=".exe"
./target/release/krb-downloader${EXT} --help
./target/release/krb-downloader-hls${EXT} --help
./target/release/krb-downloader-ftp${EXT} --help
./target/release/krb-downloader-media${EXT} --help
./target/release/krb-import-python${EXT} --help

# 4. Security & license policy gates (zero GPL/LGPL/AGPL, zero openssl/native-tls/aws-lc-sys)
cargo audit --file Cargo.lock
cargo deny --locked --config deny.toml check licenses bans sources

# 5. Fuzz targets compile verification (requires nightly Rust)
rustup toolchain install nightly --profile minimal
(cd ../fuzz && cargo +nightly check)
```

On Windows (`x86_64-pc-windows-msvc`), verify the 4-binary installer and checksum manifest:

```powershell
cd rust
cargo build --locked --release --target x86_64-pc-windows-msvc
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" "/DAppVersion=2.0.0-alpha.1" "installer\windows.iss"
Get-ChildItem dist -Filter "KRB-DOWNLOADER-Setup-*.exe"
Get-Content dist\SHA256SUMS.txt
```

---

## 6. Same-Machine Benchmark Measurement & Comparison Protocol

**Honesty Rule:** Never compare a Rust benchmark run on one CPU/OS against a Python baseline run on a different CPU/OS, and never populate `docs/BENCHMARKS.md` until genuine JSON measurements from the same machine pass review.

Run both suites **back-to-back on the exact same idle machine**:

```bash
# From repository root (containing both rust/ and scripts/)
# 1. Measure Python 0.2.0 baseline
python3 scripts/benchmark_baseline.py --json > python-baseline.json

# 2. Build Rust release binary and run Rust 2.x benchmark harness
(cd rust && cargo build --locked --release --bin krb-downloader)
BIN="$(pwd)/rust/target/release/krb-downloader"
KRB_BENCH_BIN="$BIN" \
KRB_BENCH_JSON_OUT="$(pwd)/rust-benchmark.json" \
cargo test --manifest-path rust/Cargo.toml --locked --release --test benchmark_harness -- --nocapture

# 3. Generate structured JSON + Markdown comparison with target evaluation
python3 scripts/compare_benchmarks.py \
  --python-json python-baseline.json \
  --rust-json rust-benchmark.json \
  --out-json comparison.json \
  --out-md BENCHMARKS-comparison.md
```

### Target Pass Criteria Evaluated by `compare_benchmarks.py`

| Metric | Rust 2.x Target | Notes |
|---|---|---|
| Cold CLI startup (`--version`) | `< 300.0 ms` | Release binary `target/release/krb-downloader --version` |
| Process RSS (`--version`) | `< 60.0 MiB` | Measured via `/proc/self/status` `VmRSS` on Linux |
| Segmented resume extra bytes | `0` extra bytes | Verified over local loopback HTTP with `ETag` + `If-Range` validator |
| Segmented vs single-stream throughput | Reported honestly | Loopback local fixture; no external network dependency |

---

## 7. Failure Triage Quick Reference

| Failure Symptom | Likely Cause | Correct Fix |
|---|---|---|
| `cargo --locked` fails: lock file needs to be updated | Stale `Cargo.lock` from `8ce63c8` after applying `01..07` | Regenerate `rust/Cargo.lock` (Section 4) and commit |
| `cargo clippy` warning on MSRV `1.85.1` | Accidental `1.88+` let-chain (`if let ... && ...`) or unused import | Rewrite as nested `if let ... { if ... {} }` and clean unused imports |
| `cargo test` loopback failure on Linux CI | Missing X11/OpenGL dev headers on headless runner | Install `pkg-config libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev` (already included in `rust-verify.yml`) |
| `cargo deny` rejects license or `ring` | Copyleft transitive dependency or missing license | Inspect `cargo deny --locked --config deny.toml check licenses bans sources`; never add GPL/LGPL/AGPL |
| `cargo test --test benchmark_harness` reports `NOT MEASURED` for startup/RSS | `KRB_BENCH_BIN` env var not set or binary not built first | Run `cargo build --locked --release --bin krb-downloader` and export `KRB_BENCH_BIN` (Section 6) |

---

## 8. Rust 2.x Release Promotion Gate

Before promoting Rust 2.x, run the repository parity & schema compatibility checks alongside the Rust gates:

```bash
python3 scripts/check_parity_matrix.py
python3 scripts/verify_python_migration_compat.py
python3 scripts/verify_local_protocols.py
```

See `docs/RUST_PARITY_MATRIX.md` for the complete Python `0.2.0` -> Rust `2.0.0-alpha.1` feature inventory and manual QA mapping.

Do **not** replace the Python `0.2.0` `main` release or mark Draft PR #2 ready until ALL of the following are genuinely verified:

1. `rust-verify.yml` completes green across **Ubuntu, Windows, and macOS (Intel)** on Rust `1.85.1`.
2. `cargo audit` and `cargo deny` pass with zero advisories and zero GPL/LGPL/AGPL linked/bundled crates.
3. Windows Inno Setup installer builds cleanly and produces verified `SHA256SUMS.txt`.
4. Same-machine benchmark JSON passes via `scripts/compare_benchmarks.py` and real measured Rust numbers replace `NOT MEASURED` in `docs/BENCHMARKS.md`.
5. Independent security review passes before publishing any Rust 2.x release artifact.
