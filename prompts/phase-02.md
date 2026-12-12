# Phase 2 — Queue and persistence

## Objective
Add a prioritized download queue, concurrency controls, scheduler, speed limits, categories, history and settings.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/MASTER_PLAN.md, docs/ARCHITECTURE.md, the complete current engine and its tests.

## Tasks
Implement queue states and priorities, maximum simultaneous tasks, scheduled start/stop and completion actions, global/per-download token-bucket speed limits, editable category rules, SQLite history and atomic JSON settings. Never store credentials in plaintext.

## Required tests
Queue ordering/concurrency, scheduler with injected clock, limiter behaviour, category rules, SQLite persistence/migrations and settings atomicity.

## Definition of done
All Phase 2 requirements implemented, tests and lint pass, migration/setting behaviour documented, PROGRESS/CHANGELOG/DECISIONS updated.

## Stop and report
Complete Phase 2 only. Update docs, stop and report. Do not begin Phase 3.
