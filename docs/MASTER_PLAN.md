# Master plan

## Vision
An original, privacy-first general-purpose download manager: “Paste a link, press one button, watch it fly.” Windows 10/11 is the first desktop target; Nepali is the default UI language.

## Product principles
- Direct links supplied by the user; no site-specific integrations.
- Truthful progress, speed and ETA; unknown size must remain unknown.
- Resume only when local state and server validators match.
- Respect HTTP 429 and Retry-After; default to 8 range workers.
- TLS verification on; plaintext FTP only after explicit opt-in.
- No telemetry, silent clipboard capture, automatic execution or credential persistence.
- User-owned content, local-only fixtures and licence-compatible dependencies/assets.

## Supported scope
- HTTP/HTTPS direct file downloads with range segmentation, single-stream fallback, retries, validator-backed resume, checksum, custom headers and HTTP/HTTPS proxies.
- Bounded queue, pause/resume/cancel, priority, global speed limiting, local start/stop schedule, categories, SQLite history and local settings.
- Nepali-first CustomTkinter desktop app, English/Hindi locales, dark/light themes, progress graph, first-run flow, About and opt-in clipboard confirmation.
- Optional FTP/verified FTPS and finite, unencrypted HLS media playlists.
- Optional browser handoff for an explicitly selected direct link through a loopback-authenticated desktop endpoint.
- cx_Freeze executable, Inno Setup installer and portable data mode.

## Explicit non-goals
No torrents/magnets, yt-dlp, site extractors/scrapers, website-specific code, streaming-service targeting, DRM circumvention, paywall/login/captcha/rate-limit bypass, content hosting/indexing, automatic downloaded-file execution or telemetry.

## Architecture
- `_meta.py` is the single source of product identity/version.
- HTTP engine is headless and uses Python standard library networking, TLS, threading and atomic sidecar state.
- Queue/manager isolate concurrency, scheduling, global bandwidth and lifecycle.
- SQLite history and JSON settings stay local; signed/query/credential URLs are excluded from persistent history.
- CustomTkinter is an optional UI dependency; all network work runs outside the UI thread.
- FTP/FTPS/HLS adapters are isolated from the HTTP engine.
- Browser extension is optional and user-initiated; desktop listener binds only to 127.0.0.1 and requires exact origin + ephemeral token.
- Windows packaging uses cx_Freeze and Inno Setup to avoid GPL/LGPL bundles.

## Phases and exit criteria

### 1. HTTP/HTTPS engine
Byte-exact segmented/single-stream downloads, strict Content-Range checks, validator-backed partial resume, atomic state, retry/Retry-After, safe redirects, SHA-256, custom headers/proxy validation, speed/ETA, cancellation and fault-injection tests. Dynamic work stealing is a post-v1.0 optimization, not a release gate.

### 2. Queue and local persistence
Bounded priority queue, pause/resume/cancel race handling, graceful shutdown, global token bucket, local start/stop schedule, categories, SQLite migrations and settings. Desktop settings expose concurrency, global speed, schedule and download folder. Editable category rules remain a possible follow-up.

### 3. Desktop foundation
Nepali-first app, Add URL, queue cards, progress bars, history, locale/theme switching, first-run disclaimer/folder flow, About, non-blocking UI and keyboard shortcuts. Manual Windows testing is required.

### 4. Desktop polish
Live speed graph, Hindi, opt-in clipboard confirmation and themes are in place. Tray, notifications, drag/drop, simple/advanced modes and full accessibility are optional enhancements; do not block v1.0 unless user testing identifies a critical need.

### 5. Protocol adapters
FTP with explicit plaintext opt-in, certificate-verified FTPS, finite plain HLS only, clear refusal for unsupported/encrypted features and local byte-exact tests. Real-server interoperability review remains.

### 6. Browser handoff
Optional Chromium/Firefox extension, user-selected context-menu action, exact origin allowlist, ephemeral bearer token and authenticated loopback service. Real browser E2E and permissions review remain.

### 7. Windows packaging
Reproducible cx_Freeze executable, Inno Setup installer, CI/release workflow, portable data directory, clean-VM install/upgrade/uninstall checks and signing review.

### 8. Hardening and audit
Current-head CI green, fault-injection and package inspection, privacy/security audit, dependency/asset licence review, accessibility and performance checks. Human review items must be signed off or explicitly block release.

### 9. Community and v1.0
Contributor docs, issue templates, translations, release notes, screenshots from a tested UI, artifact hashes and install/rollback guidance. Do not tag v1.0 until all critical automated and human gates pass.

## Release gates
1. Current-head Python 3.12–3.15 CI green (pytest, Ruff and licence notices).
2. Windows executable and installer built from the release candidate.
3. Manual Windows 10/11 launch, Devanagari rendering, portable mode, install/upgrade/uninstall and data retention verified on a clean VM.
4. Chrome/Edge/Firefox extension pairing and loopback security reviewed.
5. Direct/transitive dependency and bundled asset licence inventory reviewed.
6. Trademark, privacy, security and legal disclaimers reviewed.
7. No critical open security, data-loss or correctness issue.

## Source of truth
The maintainer release checklist is [docs/RELEASE_CHECKLIST.md](RELEASE_CHECKLIST.md). Read `CLAUDE.md`, `docs/PROGRESS.md`, `docs/DECISIONS.md` and the relevant `prompts/phase-N.md` before continuing. Update progress, changelog and decisions after substantive changes. The repository, not a chat transcript, is the durable project record.
