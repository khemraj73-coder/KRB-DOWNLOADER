# Phase 1 — Core HTTP/HTTPS engine

## Objective
Build a UI-independent segmented HTTP/HTTPS downloader with safe resume, atomic state, speed metrics, retries, local test server and CLI.

## Files to read
CLAUDE.md, docs/PROGRESS.md, docs/MASTER_PLAN.md, docs/ARCHITECTURE.md, docs/DECISIONS.md, docs/TEST_PLAN.md.

## Tasks
- 1–32 byte-range segments, default 8; fallback to single stream when ranges unavailable.
- Atomic state persistence; resume only when ETag/Last-Modified match.
- Retry transient errors with exponential backoff; honour Retry-After and 429.
- Redirects, Content-Disposition, safe names, disk checks, conflict policy.
- Per-segment counters, sliding-window (~3s) and EMA speed, average and ETA; unknown total has no ETA.
- Thread-safe progress events and headless CLI.
- Local Range server and fault injection. TLS verification on; never execute downloads.

## Required tests
pytest and Ruff; exact bytes, range/fallback, resume, validators, retries, redirects, names, unknown lengths, simulated-clock speed. Localhost/self-generated fixtures only.

## Definition of done
Requirements implemented or explicitly blocked, tests/lint pass, CLI help works, Python 3.12/3.15 status recorded, docs updated.

## Stop and report
Complete Phase 1 only, then stop and report. Do not start Phase 2.
