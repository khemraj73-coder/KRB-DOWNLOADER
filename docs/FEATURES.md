# Feature inventory

## Implemented core
- Direct HTTP/HTTPS downloads, bounded 1–32 range workers, strict range validation and single-stream fallback.
- Validator-backed partial resume, atomic sidecar state, safe redirects, Retry-After/429, SHA-256, custom headers, proxy support and truthful progress/speed/ETA.
- Priority queue, bounded concurrency, pause/resume/cancel, graceful shutdown recovery, global speed limiter and local start/stop schedule.
- Extension-based categories, SQLite history with migrations and sensitive URL purge, atomic JSON settings and portable mode.
- Nepali-first CustomTkinter app, English/Hindi, dark/light themes, queue cards, progress bars, graph, first-run flow, settings, About, keyboard shortcuts and opt-in clipboard confirmation.
- Optional FTP/verified FTPS and finite unencrypted HLS; unsupported/DRM features are refused.
- Optional authenticated loopback browser handoff for explicitly selected direct links.
- CLI, cx_Freeze executable build, Inno Setup installer and Windows CI/release workflow.

## Deferred enhancements
System tray, native notifications, drag/drop, simple/advanced modes, editable category rules, per-download speed limits, dynamic segment work stealing and full accessibility certification.

## Release status
Pre-release. See docs/PROGRESS.md and docs/RELEASE_CHECKLIST.md. Automated CI and manual Windows/browser/security/licence review are required before v1.0.
