# Decisions

## 2026-12-12 — standard library first
Phase 1 uses Python standard library for HTTP, threading, persistence, CLI and tests. This avoids third-party runtime dependencies and improves odds of Python 3.15 compatibility. urllib verifies TLS by default. Trade-off: low-level retry/range handling is our responsibility.

## Deferred
CustomTkinter, tray, drag/drop, credential store, FTP/HLS, packaging and browser extension stay in their assigned phases. Noto Sans Devanagari will be bundled only after OFL licence and font file are verified.
