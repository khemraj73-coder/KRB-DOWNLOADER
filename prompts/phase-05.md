# Phase 5 — FTP/FTPS and plain HLS
Objective: ordinary FTP/FTPS and unencrypted non-DRM HLS.
Read CLAUDE.md, PROGRESS, LEGAL_AND_COMPLIANCE, protocol interfaces/tests.
Tasks: FTP/FTPS with TLS validation; parse/download plain HLS only if unencrypted and no DRM. Refuse DRM-protected streams. No site-specific code or extractors.
Tests: local FTP/HLS fixtures, encrypted/DRM refusal, TLS.
Done: isolated protocols, safety checks and tests.
Stop after Phase 5 and report.
