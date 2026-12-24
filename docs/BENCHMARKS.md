# KRB DOWNLOADER — Benchmarks (Python vs Rust)

Date: 2026-12-24  
Harness: `scripts/benchmark_baseline.py` (local-only, deterministic generated loopback HTTP fixture, zero external network traffic)  
Status: **Python `0.2.0` baseline MEASURED on this machine; Rust `2.0.0-alpha.1` NOT MEASURED (blocked: no `cargo`/`rustc` toolchain and blocked `crates.io`/`static.rust-lang.org` outbound access in this sandbox). No Rust numbers are estimated or fabricated.**

## 1. Test Machine & Environment Specs

| Property | Measured Value |
|---|---|
| Operating system | `Linux-6.1.158+-x86_64-with-glibc2.36` |
| Architecture | `x86_64` |
| CPU | `Intel(R) Xeon(R) Processor @ 2.60GHz` (2 vCPUs) |
| RAM | `3.85 GiB` |
| Python runtime | `Python 3.11.2` (headless, stdlib only for engine/CLI benchmarks) |
| Rust runtime / compiler | **Not available in sandbox** (`cargo`/`rustc` absent; `crates.io` & `static.rust-lang.org` blocked by proxy allowlist) |
| GUI / Tk availability | No `tkinter` / display server in sandbox — GUI startup, GUI idle RAM, and 60 fps UI under load cannot be measured here and remain `NOT MEASURED`. |

## 2. Measured Results Table (Python Baseline vs Rust Targets)

Reproduce the Python baseline on any machine with:
```bash
python3 scripts/benchmark_baseline.py --json
```

| Metric | Target (Rust 2.x Prompt) | Python `0.2.0` Measured (2026-12-24) | Rust `2.0.0-alpha.1` | Status / Notes |
|---|---|---|---|---|
| CLI `--version` startup latency (median of 7 runs) | `< 300 ms` | **78.75 ms** (min `76.54 ms`, max `97.00 ms`) | `NOT MEASURED` | Python `-m krb_downloader --version` subprocess wall-clock time |
| Idle RSS memory — CLI `--version` peak RSS | `< 60 MiB` | **30.97 MiB** (`31,712 KiB`) | `NOT MEASURED` | Measured via Linux `/proc/<pid>/status` + `RUSAGE_CHILDREN` |
| Idle RSS memory — headless process after all engine/protocol/loopback imports | `< 60 MiB` | **33.87 MiB** (`34,680 KiB`) | `NOT MEASURED` | CustomTkinter GUI idle RAM `NOT MEASURED` (no `tkinter`/GUI in sandbox) |
| Loopback HTTP throughput — raw 1 MiB reference | Reference line rate | **306.18 MiB/s** | `NOT MEASURED` | `urllib.request` against local `ThreadingHTTPServer` (`127.0.0.1`) |
| Loopback HTTP throughput — 8 MiB single-stream (`segments=1`) | `>= 95%` of local line rate | **92.71 MiB/s** (`86.29 ms`; `30.3%` of raw 1 MiB reference) | `NOT MEASURED` | Python per-256 KiB `os.fsync()` + JSON sidecar save on every chunk limits raw loopback speed; expected to improve sharply in Rust without per-chunk fsync |
| Loopback HTTP throughput — 8 MiB 8-segment parallel (`segments=8`) | `>= 95%` of local line rate | **99.75 MiB/s** (`80.20 ms`; **1.08x** single-stream; `32.6%` of raw 1 MiB ref; `9` range reqs incl. probe) | `NOT MEASURED` | Local 2-vCPU loopback saturates SQLite/Python GIL + fsync |
| Resume overhead — single-stream 8 MiB resumed from 2 MiB | `< 1 segment` overhead | **0 extra bytes** (`1` range req, `6,291,456 B` requested, `73.61 ms`) | `NOT MEASURED` | Exact byte-range resume with strong `ETag` + `Last-Modified` |
| Resume overhead — 8-segment 8 MiB resumed with 4/8 segments completed | `< 1 segment` overhead | **0 extra bytes** (`4` range reqs, `4,194,304 B` requested, `45.23 ms`) | `NOT MEASURED` | Completed segments skipped via `segment_offsets` & `completed` |
| Queue responsiveness — enqueue 50 items | Responsive UI/queue | **0.395 ms** | `NOT MEASURED` | In-memory priority heap insertion |
| Queue responsiveness — claim 8 concurrent items | Responsive UI/queue | **0.054 ms** (`8` claimed) | `NOT MEASURED` | Bounded concurrency admission |
| Queue responsiveness — pause / requeue / cancel | Responsive UI/queue | **0.097 ms** | `NOT MEASURED` | Lifecycle transitions |
| UI frame rate during 8 parallel downloads | `60 fps` | `NOT MEASURED` | `NOT MEASURED` | Requires desktop display + Windows/Linux GUI runner |

## 3. Methodology Notes & Pitfalls Observed

- **Why Python loopback throughput is ~93–100 MiB/s vs 306 MiB/s raw reference:** In `src/krb_downloader/engine/downloader.py:489-501`, `_single()` calls `output.flush()`, `os.fsync()`, and `save_state()` (which itself calls `os.fsync()` on file + directory) on **every 256 KiB chunk** — 32 fsync pairs per 8 MiB! That is strong crash safety on spinning/slow disks, but caps local loopback throughput at ~30% of raw socket rate. In Rust, buffering writes and checkpointing every 1–4 MiB with `sync_data()` (matching `RESUME_CHECKPOINT_INTERVAL = 4 MiB` already in `rust/src/main.rs:305`) plus positioned `write_at`/`seek_write` should beat Python substantially — **once actually measured on the same machine**.
- **Fair-comparison rule for Rust 2.x:** Before claiming any Rust speed or memory win over Python, run BOTH the Python `0.2.0` CLI/engine and Rust `2.0.0` binary on the **exact same machine** using the same loopback fixture payload sizes (8 MiB and 256 MiB) and GUI profiler, and replace every `NOT MEASURED` cell above with raw measured output + hardware specs.
