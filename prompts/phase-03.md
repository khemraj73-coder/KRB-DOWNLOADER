# Phase 3 — Desktop foundation verification

## Objective
Verify and polish the Nepali-first desktop UI foundation and responsive engine/UI integration.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/UX_GUIDELINES.md, docs/ARCHITECTURE.md, engine APIs, docs/THEMES.md and docs/TRANSLATING.md.

## Current implementation
CustomTkinter shell, Add URL, queue cards, progress bars, speed graph, Nepali/English/Hindi, dark/light themes, local history, first-run disclaimer/folder wizard, About dialog, settings and browser handoff cards.

## Remaining tasks
- Verify queued/downloading/paused/resumed/completed/failed/cancelled and restored-history events.
- Keep all networking off the UI thread; verify progress coalescing and responsive polling.
- Improve filename/conflict feedback and translation consistency.
- Run native Windows 10/11 GUI smoke tests, HiDPI checks and Nepali text rendering review when a real Windows desktop is available.

## Required tests
Locale completeness, theme schema, queue/controller events, malformed URL validation and headless import tests. Distinguish automated CI from manual GUI checks.

## Definition of done
Nepali default, English/Hindi switching, non-blocking UI, no secret persistence, automated checks green, and Windows manual checklist accurately recorded.
