# KRB DOWNLOADER — Maintainer instructions

## Summary
Privacy-first general-purpose download manager. Windows 10/11 first; Python 3.12+; headless engine; CustomTkinter planned for GUI.

## Before work
Read `docs/PROGRESS.md` and the current first-unfinished phase prompt. If CLAUDE.md and PROGRESS.md exist, do not redo Step 0. Complete that phase only, update docs, stop and report.

## After work
Update PROGRESS.md, CHANGELOG.md, DECISIONS.md. Never start a later phase before the current one is done.

## Conventions
Python 3.12+, type hints, pathlib, pytest, Ruff, small modules, tests first, local-only generated fixtures, atomic state, TLS verification, no downloaded-file execution, Conventional Commits. Keep engine headless and UI non-blocking.

## Branding
Branding is defined in `src/krb_downloader/_meta.py`. Never change it without being asked.

## Legal-safety rules
No torrent/magnet, yt-dlp, site extractors/scrapers, website-specific code, DRM circumvention, paywall/login/captcha/rate-limit bypass. Refuse DRM streams. Honour Retry-After/429; default 8 segments; honest KRB-DOWNLOADER/<version> User-Agent. No GPL/LGPL bundles. No telemetry. Update checks opt-in/off. Disclaimers in README, first-run and About. Users responsible for copyright/licences/site terms. Never execute downloaded files.

## Commands
Install: `python -m pip install -e ".[dev]"`
Tests: `python -m pytest`
Lint: `python -m ruff check .`
Licence check: `python scripts/check_licenses.py`
CLI: `python -m krb_downloader --help`

Branding is defined in _meta.py. Never change it without being asked.
