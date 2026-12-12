# Phase 1 — Finish and harden HTTP/HTTPS engine

## Objective
Complete the direct HTTP/HTTPS engine beyond the current implementation. Preserve validator-backed partial-segment recovery, privacy-safe URL/header fingerprints, SHA-256, custom headers and proxy support.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/MASTER_PLAN.md, docs/ARCHITECTURE.md, docs/DECISIONS.md, the full engine and tests.

## Remaining tasks
- Implement fair dynamic segment reallocation/work stealing for slow or failed segments without corrupting range boundaries.
- Complete fault injection: 429/Retry-After, redirects, dropped connections, wrong Content-Range/length, ETag/Last-Modified mutation, pause/resume/cancel, corrupted state and disk-full.
- Verify power-loss ordering: file bytes must be flushed before state offsets advance; resume only with matching URL/header fingerprints and server validators.
- Validate unknown-size, zero-byte, very small and large files; 1–32 segments; servers that ignore/change Range.
- Review checksum failure cleanup, conflict policies, custom headers, proxy errors and secret redaction.
- Keep tests localhost/self-generated only; never execute downloaded files.

## Required tests
Full pytest/Ruff and Python 3.12–3.15 CI; add deterministic tests for every remaining edge case. No network-dependent public test fixtures.

## Definition of done
Byte-exact downloads and safe resume across simulated interruptions; no raw URLs/header secrets in state; all automated checks green. Update PROGRESS, CHANGELOG and DECISIONS.
