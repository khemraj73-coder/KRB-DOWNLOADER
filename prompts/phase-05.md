# Phase 5 — FTP/FTPS and plain HLS

## Objective
Add ordinary FTP/FTPS and unencrypted, non-DRM HLS support.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/LEGAL_AND_COMPLIANCE.md, protocol interfaces and current tests.

## Tasks
Implement FTP/FTPS with appropriate TLS verification. Parse/download plain HLS only when segments are unencrypted and no DRM is present. Clearly refuse DRM-protected/encrypted streams. Do not add site-specific code, extractors or scrapers.

## Required tests
Local FTP fixture where available, local plain HLS fixture, encrypted/DRM refusal tests and TLS tests.

## Definition of done
Protocols are isolated, safety rules are enforced, tests/lint pass and documentation is updated.

## Stop and report
Complete Phase 5 only, update docs, stop and report. Do not begin Phase 6.
