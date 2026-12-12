# Test plan

- Local Range-capable HTTP server and generated fixtures only.
- Cover ranges/fallback, byte equality, redirects, Content-Disposition, Retry-After/429, dropped/slow connections, wrong lengths, resume validators, pause/cancel, disk space and safe names.
- Speed meter uses a simulated clock.
- Phase 2 adds queue/scheduler/limiter tests; Phases 3–4 add i18n/theme/UI tests.
- CI runs pytest, Ruff, dependency notice check and Python matrix.
- Never include copyrighted download links in tests/docs.
