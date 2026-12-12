# Phase 7 — Finish Windows packaging

## Objective
Produce reproducible Windows executable and installer using cx_Freeze and Inno Setup.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, freeze.py, build scripts, installer configuration, CI and release workflow.

## Remaining tasks
- Verify current-head Windows CI build and installer compilation.
- Add portable mode with clearly defined data directory behaviour.
- Test launch, update/upgrade, uninstall and preservation/removal of user data on a clean Windows VM.
- Verify bundled CustomTkinter assets, locales, themes, TLS certificates and runtime dependencies.
- Verify version metadata is sourced from _meta.py; sign release artifacts only when a legitimate certificate is available.

## Required tests
Windows build CI, executable launch smoke test, installer compilation, clean VM install/upgrade/uninstall and portable data tests.

## Definition of done
Reproducible build artifacts, correct metadata, documented install/uninstall and all known blockers recorded.
