# Phase 6 — Finish browser handoff

## Objective
Verify secure user-initiated browser-to-desktop handoff for ordinary direct file links.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/LEGAL_AND_COMPLIANCE.md, SECURITY.md, browser-extension/README.md and loopback server code.

## Remaining tasks
- Test Chrome and Edge MV3; investigate Firefox support without broadening permissions.
- Review exact extension-origin allowlisting, Host checks, token lifecycle, request limits and malformed JSON.
- Confirm listener binds only to 127.0.0.1 and stops cleanly.
- Verify no page scanning, media sniffing, navigation interception, scraping or remote service calls.
- Document extension ID retrieval, pairing and re-pairing after app restart.

## Required tests
Origin allowlist, authentication/token lifecycle, loopback binding, malformed payloads, invalid schemes/credentials, extension permission audit and browser end-to-end test.

## Definition of done
Only explicit context-menu link actions can queue downloads; browser handoff remains optional/off until paired.
