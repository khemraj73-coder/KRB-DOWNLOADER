# KRB DOWNLOADER — Maintainer instructions

## Summary
Privacy-first general-purpose download manager. Windows 10/11 first; Python 3.12+; direct HTTP/HTTPS engine, bounded queue, Nepali-first CustomTkinter desktop app, optional FTP/FTPS, finite plain HLS and user-initiated browser handoff.

## Before work
Read docs/PROGRESS.md, docs/DECISIONS.md, docs/MASTER_PLAN.md and the relevant phase prompt. Read docs/RELEASE_CHECKLIST.md before preparing any release. Preserve completed work; do not redo Step 0. Follow the current user's explicit scope and keep progress documentation accurate.

## After work
Update docs/PROGRESS.md, CHANGELOG.md and docs/DECISIONS.md after substantive work. Add/update deterministic local tests. Keep fixtures local and generated. Do not claim tests passed unless the current commit's CI or a local run confirms it. Do not claim Windows GUI/browser/installer manual testing unless those environments were actually used.

## Conventions
Python 3.12+, type hints, pathlib, pytest, Ruff, small modules, local-only fixtures, atomic state, TLS verification, no downloaded-file execution, Conventional Commits. Keep engine headless and UI non-blocking. Use CustomTkinter only in UI modules. _meta.py is the single version/identity source.

## Branding
Branding is defined in src/krb_downloader/_meta.py. Never change it without being asked.

## Legal-safety rules
No torrent/magnet, yt-dlp, site extractors/scrapers, website-specific code, DRM circumvention, paywall/login/captcha/rate-limit bypass. Refuse encrypted/DRM HLS. HLS support is finite unencrypted media playlists only, with bounded playlist size and segment count. Plain FTP requires explicit opt-in; FTPS verifies certificates and protects the data channel. Honour Retry-After/429; default 8 HTTP range workers; honest KRB-DOWNLOADER/<version> User-Agent. No GPL/LGPL bundles. No telemetry. Updates remain off unless explicitly implemented and opted into. Disclaimers in README, first-run and About. Users are responsible for copyright/licences/site terms. Never execute downloaded files.

## Privacy and security
- Never write raw URL query strings, URL credentials, cookies, Authorization headers or proxy credentials to history/state/logs. Reject proxy URLs containing embedded credentials.
- Resume state stores URL/header fingerprints, validators and byte offsets; require ETag or Last-Modified before resuming across sessions.
- Query/fragment/credential-bearing/malformed URLs are excluded from persistent history; purge legacy sensitive rows.
- HTTPS-to-HTTP redirects are blocked; cross-origin redirects strip sensitive headers. HTTP/HLS requests require identity content encoding.
- Refuse symlinked, directory and hard-linked partial output paths before writing.
- Browser handoff is opt-in, binds only to 127.0.0.1, uses a fresh in-memory bearer token and exact extension-origin allowlist.
- Clipboard monitoring is opt-in/off by default and requires confirmation before adding a link.
- Explicit cancellation removes partial files after the worker stops; pause and graceful shutdown preserve resumable partial data.

## Commands
Install development + GUI: python -m pip install -e ".[dev,gui]"
Tests: python -m pytest
Lint: python -m ruff check .
Licence check: python scripts/check_licenses.py
CLI: python -m krb_downloader --help
Windows package: python -m pip install -e ".[gui,build]" then python freeze.py build_exe; compile installer/krb_downloader.iss with Inno Setup.
