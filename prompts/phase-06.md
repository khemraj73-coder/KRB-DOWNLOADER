# Phase 6 — Browser handoff verification

## Objective
Verify secure, optional, user-initiated browser-to-desktop handoff for ordinary direct file links.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/LEGAL_AND_COMPLIANCE.md, SECURITY.md, browser-extension/README.md and loopback server code.

## Current implementation
Chromium Manifest V3 and temporary Firefox manifests, context-menu link action, exact extension-origin pairing, fresh bearer token, authenticated 127.0.0.1 service and UI queue integration.

## Remaining tasks
- Test Chrome, Edge and Firefox on actual browsers; temporary Firefox add-ons are removed on browser restart.
- Review exact origin allowlisting, Host checks, token lifecycle, request limits, malformed JSON and URL validation.
- Confirm listener binds only to 127.0.0.1 and stops cleanly.
- Verify no page scanning, media sniffing, navigation interception, scraping or remote service calls.
- Document permanent store/signing requirements only if distribution is later pursued.

## Definition of done
Only explicit context-menu actions can queue links; browser handoff remains optional and unpaired by default; browser permission and security review is recorded.
