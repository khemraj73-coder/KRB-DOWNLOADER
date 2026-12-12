# Master plan

## Vision
Original, beginner-friendly, privacy-first download manager: “Paste a link, press one button, watch it fly.” Windows 10/11 first.

## Scope
Direct HTTP/HTTPS files, segmented and validator-backed resumable downloads, queue, live speed/ETA/graph, Nepali-first desktop UI, optional FTP/FTPS, plain finite non-DRM HLS, and opt-in browser handoff for ordinary user-selected direct file links.

## Non-goals
Explicitly excluded: torrents/magnets, site extractors/scrapers, yt-dlp, website-specific integrations, streaming-service targeting, DRM circumvention, login/paywall/captcha/rate-limit bypass, hosting/indexing content, executing downloads.

## Success criteria
Byte-perfect downloads; safe recovery after interrupted segments; polite retries; responsive UI; truthful unknown-size handling; no telemetry; verified TLS; no persistent raw credentials or signed URLs; local-only tests; honest Python compatibility; reproducible Windows installer.

## Phases and exit criteria
1. HTTP engine, segmentation/fallback, validator-backed partial resume, atomic state, speed, retry, SHA-256, headers/proxy, CLI; fault-injection tests green.
2. Queue, bounded concurrency, pause/resume/cancel, schedule, global limiter, categories, SQLite history, settings and restart recovery; deterministic tests.
3. GUI shell, Add URL, queue rows, live progress, Nepali/English, themes; UI responsive and testable.
4. Speed graph, Hindi, clipboard opt-in, keyboard, tray, notifications, drag/drop, first-run wizard, advanced settings and accessibility.
5. FTP/FTPS and finite plain HLS; local protocol tests and DRM refusal.
6. Authenticated loopback browser handoff for ordinary user-selected links; exact origin allowlist and browser integration tests.
7. cx_Freeze, Inno Setup, Windows CI and release workflow; clean-VM install/upgrade/uninstall.
8. Security, performance, accessibility, recovery, licence and privacy audit; all release gates green.
9. Community docs, screenshots, good-first-issues and v1.0 release checklist.
