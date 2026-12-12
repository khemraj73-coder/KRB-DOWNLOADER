# Master plan

## Vision
Original, beginner-friendly, privacy-first downloader: “Paste a link, press one button, watch it fly.” Windows 10/11 first.

## Scope
Direct HTTP/HTTPS files, segmented/resumable downloads, batch, queue, honest live speed, Nepali-first desktop UI, optional FTP/FTPS and plain non-DRM HLS, optional browser handoff for ordinary user-selected file links.

## Non-goals
Explicitly excluded: torrents/magnets, site extractors/scrapers, yt-dlp, website-specific integrations, streaming-service targeting, DRM circumvention, login/paywall/captcha/rate-limit bypass, hosting/indexing content, executing downloads.

## Success criteria
Byte-perfect downloads, safe resume, polite retries, responsive UI, truthful unknown-size handling, no telemetry, verified TLS, protected credentials, local-only tests and honest Python compatibility.

## Risks
Server Range quirks, remote mutation, interruptions, disk exhaustion, proxy/auth complexity, Python 3.15 ecosystem, Devanagari font licensing, trademark/licence review.

## Phases and exit criteria
1. HTTP engine, segmentation/fallback, resume, state, speed, retries, local tests, CLI; tests green.
2. Queue/scheduler/limits/categories/history/settings; deterministic tests.
3. GUI foundation, Add URL, themes, ne/en; responsive UI tests.
4. Graph/tray/notifications/clipboard/drop/wizard/advanced mode/hi; accessibility tests.
5. FTP/FTPS and plain non-DRM HLS; DRM refusal tests.
6. Browser handoff for ordinary links only; local-channel security tests.
7. PyInstaller, Inno Setup, portable mode, release workflow; Windows VM tests.
8. Security/performance/accessibility/recovery/licence/privacy audit; gates green.
9. Community docs/screenshots/good-first-issues/v1.0; release checklist.
