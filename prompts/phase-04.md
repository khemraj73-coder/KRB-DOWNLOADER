# Phase 4 — Desktop polish and accessibility backlog

## Objective
Add optional desktop polish without destabilising the v1.0 core.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/UX_GUIDELINES.md, docs/THEMES.md, docs/TRANSLATING.md and all UI modules.

## Implemented
Speed graph, live dark/light themes, Nepali/English/Hindi, keyboard shortcuts, opt-in clipboard confirmation, first-run wizard, About and basic settings.

## Deferred enhancements
- Optional system tray and native notifications.
- Safe drag/drop URL/file-list support.
- Simple/advanced modes and editable category rules.
- Per-download speed limits.
- Full keyboard-navigation, screen-reader and accessibility certification.
- Bundle a Devanagari font only after exact font file and OFL licence verification.

## Required tests for any new enhancement
Feature-specific deterministic tests, locale parity, theme validation, accessibility checklist and Windows UI checks where possible.

## Definition of done
No optional feature is claimed complete without tests and documentation. Do not block v1.0 on deferred enhancements unless user testing reveals a critical need.
