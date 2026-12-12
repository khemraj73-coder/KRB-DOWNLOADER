# Phase 6 — Browser handoff

## Objective
Provide optional browser integration for ordinary direct file links only.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/LEGAL_AND_COMPLIANCE.md, SECURITY.md and the engine API.

## Tasks
Build Chrome/Edge/Firefox extension that sends explicitly selected ordinary file URLs to the desktop app over a loopback-only authenticated channel. No video-site sniffing, scraping, content extraction or automatic interception without consent. Restrict origins and validate messages.

## Required tests
Origin allowlist, authentication/token lifecycle, loopback binding, malformed payloads and extension permission audit.

## Definition of done
User-initiated only, local-only, safe defaults, tests pass and installation/security documentation is complete.

## Stop and report
Complete Phase 6 only, update docs, stop and report. Do not begin Phase 7.
