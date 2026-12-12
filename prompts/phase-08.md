# Phase 8 — Hardening and audit

## Objective
Complete security, performance, accessibility, recovery, privacy and licence review.

## Files to read
Read CLAUDE.md, docs/PROGRESS.md, docs/LEGAL_AND_COMPLIANCE.md, SECURITY.md, PRIVACY.md, all tests and third-party notices.

## Tasks
- Review URL/path safety, HTTP redirect behaviour, proxy handling, FTP credentials, FTPS certificate checks and HLS refusal paths.
- Audit crash/power-loss recovery, partial file cleanup, atomic state and disk exhaustion.
- Benchmark 1–32 segments, queue concurrency, speed limits and memory use on generated local files.
- Review accessibility, translation completeness, Devanagari rendering and keyboard navigation.
- Inventory direct/transitive dependencies and bundled assets; confirm only allowed licences.
- Verify privacy: no telemetry, no secret persistence, no raw query/credentials in state/history/logs.
- Record unresolved human-review items honestly.

## Required tests
Full Python/platform matrix, fault injection, static analysis, dependency licence scan, package inspection, accessibility checklist and Windows manual QA.

## Definition of done
Automated gates green; human review checklist complete or explicitly marked release-blocking; docs updated.
