# Phase 1 — HTTP/HTTPS engine verification

## Objective
Keep the direct HTTP/HTTPS engine byte-correct, resilient and safe. The main implementation is present; focus on current-head validation and any defects exposed by tests.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/MASTER_PLAN.md, docs/ARCHITECTURE.md, docs/DECISIONS.md, the full engine and tests.

## Current implementation
Range workers (default 8, bounded 1–32), strict Content-Range checks, single-stream fallback, validator-backed partial resume, atomic state, fsync ordering, Retry-After, 429, safe redirects, SHA-256, custom headers, proxy support, speed/ETA, pause/resume/cancel and cancellation cleanup.

## Remaining tasks
- Run and repair current-head Python 3.12–3.15 CI.
- Review disk-full, ETag/Last-Modified mutation, corrupted state, interrupted reads, unknown-size/empty/small files, invalid ranges, redirects, header validation, proxy and cancellation coverage.
- Add deterministic tests for any uncovered correctness/security defect.
- Preserve the privacy rule: no raw query URLs, credentials or header values in state/history/logs.
- Keep all fixtures local and generated; never execute downloaded files.

## Explicitly deferred
Dynamic segment reallocation/work stealing is a post-v1.0 performance optimization. Do not add it without benchmarks and a state-format migration plan.

## Definition of done
Current-head tests/Ruff/licence checks are green; byte-exact downloads and validator-backed recovery pass; no known critical defect remains. Update PROGRESS, CHANGELOG and DECISIONS.
