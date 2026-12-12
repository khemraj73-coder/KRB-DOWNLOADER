# Decisions

## 2026-12-12 — standard library first
The HTTP engine, threading, persistence and CLI use the Python standard library. This reduces runtime dependencies and improves compatibility. urllib verifies TLS by default. Retry, Range and resume correctness remain our responsibility.

## 2026-12-12 — CustomTkinter desktop shell
CustomTkinter is an optional GUI dependency; the HTTP engine and CLI remain importable without it. UI work is isolated under `ui/`.

## 2026-12-12 — cx_Freeze instead of PyInstaller
Use cx_Freeze (PSF licence) plus Inno Setup for Windows packaging. This aligns with the project's no-GPL/LGPL-bundles policy. The freezer build script is isolated from normal setuptools installation.

## 2026-12-12 — protocol boundaries
FTP plaintext requires explicit opt-in; FTPS uses certificate validation and protected data connections. HLS is restricted to finite, unencrypted media playlists. Master, live, byte-range, init-map, low-latency and encrypted/DRM playlists are refused rather than partially downloaded.

## 2026-12-12 — browser handoff security
The browser extension acts only on a user-selected link context-menu item. It does not inspect pages or intercept navigation. The desktop listener binds to 127.0.0.1, authenticates a fresh in-memory bearer token and requires an exact extension-origin allowlist.

## 2026-12-12 — sensitive URL and header handling
Persistent resume state stores URL and request-header hashes, not raw URLs or header values. Resume across sessions requires a remote ETag or Last-Modified validator. URLs with query strings, fragments or embedded credentials are excluded from local history. Headers, proxy credentials and pairing tokens are not stored in settings. Authorization, Cookie and Proxy-Authorization headers are stripped on cross-origin redirects.

## Deferred
System tray, native notifications, drag/drop, first-run wizard, advanced settings, credential manager and richer authentication UI remain deferred. Noto Sans Devanagari will be bundled only after the OFL licence and exact font files are verified.
