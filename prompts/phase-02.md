# Phase 2 — Queue and local persistence verification

## Objective
Finish deterministic queue lifecycle, local persistence, scheduling and bandwidth controls.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/MASTER_PLAN.md, docs/ARCHITECTURE.md, engine modules and queue/storage tests.

## Current implementation
Priority/FIFO queue, bounded concurrency, pause/resume/cancel, shutdown recovery, global token bucket, local start/stop schedule, extension-based categories, SQLite schema migration, atomic settings and history restoration.

## Remaining tasks
- Test queue restoration after process interruption for queued, downloading, paused, failed and cancelled records.
- Stress concurrent pause/resume/cancel and manager shutdown races.
- Verify schedule gate semantics at start and stop boundaries.
- Add editable category rules only if they can be persisted safely and exposed accessibly.
- Ensure history never stores query strings, URL credentials, cookies, Authorization or proxy credentials.

## Required tests
Injected-clock scheduler and limiter tests; concurrency, stable-ID restoration, cancellation cleanup, SQLite schema migration and atomic settings tests.

## Definition of done
Queue state is deterministic, paused work remains resumable after shutdown, explicit cancel cleans partial data, secrets remain non-persistent, tests/lint pass and docs are updated.
