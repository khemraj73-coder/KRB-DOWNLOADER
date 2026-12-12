# Changelog

## Unreleased
- Added a direct HTTP/HTTPS segmented downloader with retries, HTTP-date/numeric Retry-After handling, validator-backed partial-segment recovery, speed metrics, SHA-256 verification, custom headers, proxy support and CLI.
- Resume state stores URL/header fingerprints instead of raw URLs or secrets; query/fragment/credential URLs are excluded from persistent history.
- Added a priority queue, bounded DownloadManager, shared bandwidth limiter, scheduling gate, categories, SQLite history and atomic settings.
- Added a Nepali-first CustomTkinter desktop app with live progress, 60-second speed graph, live dark/light themes, Nepali/English/Hindi languages, first-run wizard, settings dialog, keyboard shortcuts, history restoration and opt-in clipboard monitoring.
- Added optional authenticated loopback browser pairing and a user-initiated link context-menu extension.
- Added initial FTP/verified FTPS adapter and a plain finite HLS media-playlist downloader that refuses encrypted, DRM, live and master playlists.
- Added cx_Freeze Windows build, Inno Setup installer, Windows CI/release workflows and portable.flag data-directory mode.
- Added tests for queue/storage, localization/themes, Retry-After, manager execution, protocol refusal and loopback security.
- Project remains pre-release; see docs/PROGRESS.md for incomplete requirements and unverified Windows/manual checks.


## Unreleased — HTTP engine hardening
- Fixed transient metadata-probe retry handling so it uses the injected, deterministic sleep callback.
- Made segment retry backoff respect pause and cancellation controls.
- Added regression tests for metadata-probe connection failures, HTTP-date Retry-After and malformed persisted segment offsets.
