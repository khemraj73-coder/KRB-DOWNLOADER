# Phase 2 — Finish queue, scheduler and persistence

## Objective
Complete queue orchestration and reliable restart recovery.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/MASTER_PLAN.md, docs/ARCHITECTURE.md, engine modules and all queue/storage tests.

## Remaining tasks
- Test queue restoration after process interruption, including paused, queued, downloading, failed and cancelled states.
- Finish start/stop scheduling semantics and queue completion actions.
- Add per-download speed limits alongside the global token bucket.
- Add category-rule editing and complete settings/history controls in the desktop UI.
- Verify concurrent pause/resume/cancel races and bounded concurrency.
- Ensure history never stores query strings, URL credentials, cookies, Authorization or proxy credentials.

## Required tests
Injected-clock scheduler and limiter tests; concurrency, stable-ID restoration, cancellation races, SQLite schema/migration and atomic settings tests.

## Definition of done
Queue state and persistence are deterministic, secrets remain local/non-persistent, tests and Ruff pass, docs are updated.
