# Phase 3 — Finish desktop GUI foundation

## Objective
Polish the desktop UI foundation and verify responsive engine/UI integration.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/UX_GUIDELINES.md, docs/ARCHITECTURE.md, engine APIs, docs/THEMES.md and docs/TRANSLATING.md.

## Remaining tasks
- Verify all UI events (queued/downloading/paused/resumed/completed/failed/cancelled) and restored history rows.
- Add a first-run welcome/disclaimer/download-folder wizard.
- Improve Add URL validation and conflict/filename feedback.
- Keep all network work off the UI thread and ensure UI polling stays responsive.
- Run a native Windows GUI smoke test and Nepali text rendering review when a real Windows desktop is available.

## Required tests
Locale completeness/fallback, theme schema, queue event/controller tests, malformed URL validation and headless import tests. Clearly distinguish automated CI from manual GUI checks.

## Definition of done
Nepali default, English/Hindi switching, no UI-thread networking, no secret persistence, tests/lint green, Windows manual checklist accurately recorded.
