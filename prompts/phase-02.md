# Phase 2 — Queue and persistence
Objective: prioritized queue, concurrency, scheduler, speed limits, categories, history and settings.
Read CLAUDE.md, PROGRESS, MASTER_PLAN, ARCHITECTURE and current engine/tests.
Tasks: queue states/priorities, max concurrent tasks, scheduled start/stop and completion actions, global/per-task token bucket, editable category rules, SQLite history and atomic JSON settings. Never persist plaintext credentials.
Tests: queue order/concurrency, injected-clock scheduler, limiter, categories, migrations/settings.
Done: tests/lint pass and docs updated.
Stop after Phase 2 and report.
