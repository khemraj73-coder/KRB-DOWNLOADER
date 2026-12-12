# Phase 7 — Windows packaging verification

## Objective
Produce reproducible Windows executable and installer using cx_Freeze and Inno Setup.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, freeze.py, build scripts, installer configuration, CI and release workflow.

## Current implementation
cx_Freeze build script, Inno Setup installer, Windows CI/release workflow and portable.flag data-directory mode.

## Remaining tasks
- Verify current-head Windows CI build and installer compilation.
- Test launch, install, upgrade, uninstall and data preservation/removal on a clean Windows VM.
- Verify bundled CustomTkinter assets, locales, themes, TLS certificates and runtime dependencies.
- Verify version metadata is sourced from _meta.py; sign artifacts only when a legitimate certificate is available.
- Confirm portable mode writes only beside the executable and normal mode writes to per-user data.

## Definition of done
Reproducible build artifacts, correct metadata, documented install/uninstall and all known blockers recorded. A CI build is not a substitute for clean-VM manual QA.
