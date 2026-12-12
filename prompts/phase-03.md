# Phase 3 — GUI foundation

## Objective
Build the Nepali-first CustomTkinter desktop shell and connect it to the engine without blocking the UI.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/UX_GUIDELINES.md, docs/ARCHITECTURE.md, engine APIs, docs/THEMES.md and docs/TRANSLATING.md.

## Tasks
Implement main window, sidebar, download rows, Add URL dialog, clipboard prefill, thread-safe event queue polled at 5–10 Hz, JSON theme loader, and ne/en locale loader with English fallback. Every user-facing string must use i18n.

## Required tests
Locale completeness/fallback, theme schema, event controller/polling tests and UI smoke test where a display is available.

## Definition of done
Nepali default, English switch, live theme switching without restart, no network work on UI thread, tests/lint pass and docs updated.

## Stop and report
Complete Phase 3 only, update docs, stop and report. Do not begin Phase 4.
