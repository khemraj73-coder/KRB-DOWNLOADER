# Phase 6 — Browser handoff
Objective: optional Chrome/Edge/Firefox handoff for ordinary direct file links.
Read CLAUDE.md, PROGRESS, LEGAL_AND_COMPLIANCE and engine API.
Tasks: user-initiated extension sends direct file URLs over authenticated loopback-only channel. No video-site sniffing, scraping or automatic interception without consent. Restrict origins and validate payloads.
Tests: origin allowlist, token lifecycle, loopback binding, malformed payloads, permissions.
Done: local-only, consent-first and documented.
Stop after Phase 6 and report.
