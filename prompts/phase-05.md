# Phase 5 — FTP/FTPS and plain HLS verification

## Objective
Keep protocol adapters safe and verify byte-exact transfers for ordinary FTP/FTPS files and finite unencrypted HLS media playlists.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/LEGAL_AND_COMPLIANCE.md, protocol adapters and tests.

## Current implementation
FTP with explicit plaintext opt-in, certificate-verified FTPS with protected data channel, finite plain HLS, bounded playlist size/segment count, safe redirects and conflict handling. Encrypted/DRM, master, live, byte-range, init-map and unsupported low-latency playlists are refused.

## Remaining tasks
- Maintain local fake FTP/FTPS transfer tests and HLS local-server byte-exact tests.
- Validate interoperability with independent FTP/FTPS servers and a rights-cleared finite HLS sample.
- Verify resume expectations, retry behavior, conflict policy, size checks and safe filenames.
- Keep refusing unsupported HLS features; never silently produce partial/misleading output.
- Do not add site-specific code, extractors or scrapers.

## Definition of done
Protocol boundaries are documented and tested; real-server interoperability review is recorded; no partial or misleading media output.
