# Phase 4 — Complete GUI polish and accessibility

## Objective
Finish the remaining desktop usability and accessibility features.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/UX_GUIDELINES.md, docs/THEMES.md, docs/TRANSLATING.md and all UI modules.

## Remaining tasks
- Add optional system tray and native notifications using licence-compatible dependencies.
- Add safe drag/drop URL/file-list support.
- Add simple/advanced modes and settings for per-download speed, queue concurrency, scheduling and categories.
- Add HiDPI handling, keyboard navigation, accessible labels/focus/contrast and screen-reader-friendly status.
- Review first-run wizard, clipboard opt-in and all locales.
- Bundle a Devanagari font only after exact file and OFL licence verification; otherwise rely on system fonts.

## Required tests
Graph data, tray lifecycle, clipboard opt-in, drop validation, wizard persistence, locale parity, accessibility checklist and Windows UI checks where possible.

## Definition of done
All implemented features have tests and are documented; unsupported native features remain explicit release blockers.
