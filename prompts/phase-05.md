# Phase 5 — Finish FTP/FTPS and plain HLS

## Objective
Complete protocol adapters for ordinary FTP/FTPS files and finite unencrypted HLS media playlists.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/LEGAL_AND_COMPLIANCE.md, protocol adapters and tests.

## Remaining tasks
- Add local FTP and FTPS integration fixtures; verify TLS certificate validation and protected data channels.
- Verify resume, retries, conflict policy, size checks and safe filename handling.
- Add local HLS end-to-end fixtures for relative/absolute segment URLs, empty/invalid playlists and interruption.
- Continue refusing encrypted/DRM, master, live, byte-range, init-map and low-latency playlists until fully supported safely.
- Do not add site-specific code, extractors or scrapers.

## Required tests
Local protocol servers only, TLS verification tests, HLS parser and byte-exact output tests, refusal tests for all unsupported features.

## Definition of done
Protocol boundaries and security behaviour are tested and documented; no partial or misleading media output.
