# KRB DOWNLOADER — Maintainer instructions

## Summary
Privacy-first general-purpose download manager. Windows 10/11 first; Python 3.12+; direct HTTP/HTTPS engine, bounded queue, Nepali-first CustomTkinter desktop app, optional FTP/FTPS, plain finite HLS and user-initiated browser handoff.

## Before work
Read `docs/PROGRESS.md`, `docs/DECISIONS.md` and the relevant phase prompt. Preserve completed work; do not redo Step 0. Follow the current user's explicit scope and keep progress documentation accurate.

## After work
Update PROGRESS.md, CHANGELOG.md and DECISIONS.md when architecture or policy changes. Keep tests local-only and generated. Do not claim a Windows GUI test was performed unless a real Windows desktop was used.

## Conventions
Python 3.12+, type hints, pathlib, pytest, Ruff, small modules, local-only fixtures, atomic state, TLS verification, no downloaded-file execution, Conventional Commits. Keep engine headless and UI non-blocking. Use CustomTkinter only in UI modules.

## Branding
Branding is defined in `src/krb_downloader/_meta.py`. Never change it without being asked.

## Legal-safety rules
No torrent/magnet, yt-dlp, site extractors/scrapers, website-specific code, DRM circumvention, paywall/login/captcha/rate-limit bypass. Refuse encrypted/DRM HLS. HLS support is finite unencrypted media playlists only. Plain FTP requires explicit opt-in; FTPS verifies certificates. Honour Retry-After/429; default 8 segments; honest `KRB-DOWNLOADER/<version>` User-Agent. No GPL/LGPL bundles. No telemetry. Update checks opt-in/off. Disclaimers in README, first-run and About. Users are responsible for copyright/licences/site terms. Never execute downloaded files.

## Privacy and security
- Never write raw URL query strings, URL credentials, cookies, Authorization headers or proxy credentials to history/state/logs. Reject proxy URLs containing embedded credentials.
- Resume state stores URL/header fingerprints, validators and byte offsets; require ETag or Last-Modified before resuming across sessions.
- Query/fragment/credential-bearing URLs are excluded from persistent history.
- Browser handoff is opt-in, binds only to 127.0.0.1, uses a fresh in-memory bearer token and exact extension-origin allowlist.
- Clipboard monitoring is opt-in/off by default and requires confirmation before adding a link.

## Commands
Install development + GUI: `python -m pip install -e ".[dev,gui]"`
Tests: `python -m pytest`
Lint: `python -m ruff check .`
Licence check: `python scripts/check_licenses.py`
CLI: `python -m krb_downloader --help`
Windows package: `python -m pip install -e ".[gui,build]"` then `python freeze.py build_exe`; compile `installer/krb_downloader.iss` with Inno Setup.
