# KRB DOWNLOADER — Rust + Tauri 2 migration

Owner approval: Khemraj Bhattarai, 2026-12-30. Branch: `rust/tauri2`.
Python/CustomTkinter v0.5.x remains the supported stable release until the Rust
edition reaches feature parity (see [PROGRESS.md](PROGRESS.md)).

## Why a new branch instead of draft PR #2 (`rust-v2-rewrite`)

PR #2 was reviewed before starting. It was not used as the base because:

1. It is based on `main` from 2026-12-21, five releases behind (v0.3.0–v0.5.0
   added the auto-update popup, web PWA, icons and direct installer files).
2. Its desktop UI is egui (`eframe`), while the approved target is Tauri 2 with a
   web UI that can be shared by desktop and mobile.
3. Most logic sits in two monolithic files (`main.rs` 2 437 lines, `gui.rs`
   1 845 lines) and its head commit has no CI checks.

PR #2 stays open as a reference (its HLS/FTP/FFmpeg work is the starting point
for those parity items). Nothing in it was overwritten.

## Architecture

```
rust/
  Cargo.toml            workspace (version 0.9.0-beta.1)
  krb-core/             pure-Rust engine, no UI, fully unit/integration tested
    engine.rs           probe → segment plan → parallel ranged GETs → verify → atomic rename
    manager.rs          queue, concurrency, scheduler window, events, queue.json, history
    history.rs          SQLite (rusqlite, bundled) — same table as Python v0.x
    settings.rs         settings.json — same keys as Python v0.x, unknown keys preserved
    limiter.rs          global token-bucket speed limit
    retry.rs            exponential backoff with jitter, honours Retry-After
    checksum.rs         SHA-256 + SHA256SUMS parsing
    cookies.rs          Netscape cookies.txt import + per-site header rules
    schedule.rs         start/stop window (local time)
    update.rs           GitHub Releases check, semver compare, platform asset choice
    legacy.rs           one-time backup of v0.x data before first write
    util.rs             URL/filename/header validation, clipboard URL extraction
  app/                  Tauri 2 shell (desktop + mobile)
    src/lib.rs          narrow #[tauri::command] surface over krb-core
    ui-src/*.ts         TypeScript UI (compiled by tsc, no bundler, no CDN)
    ui-src/locales/     ne (default), en, hi — carried over from v0.x + new keys
    ui/                 static HTML/CSS + compiled JS (offline, bundled in the binary)
```

### Engine behaviour

- **Multi-connection**: `Range: bytes=0-0` probe; files ≥ 1 MiB are split into up
  to `segments` parts (min 512 KiB each), each on its own connection.
- **Pause/resume across restarts**: progress per segment is saved every second to
  `<file>.krbstate.json` (stores a SHA-256 of the URL, never the URL). Data goes to
  `<file>.krbpart`, renamed atomically on success. Resume re-validates size,
  ETag and Last-Modified; if the remote file changed it restarts cleanly.
- **Retry**: transient errors (network, 408/425/429/5xx) retry with exponential
  backoff + jitter, `Retry-After` honoured; 4xx fail fast. Progress resets the
  retry budget.
- **Verify**: SHA-256 is always computed; an expected hash rejects and deletes a
  mismatching file.
- **Speed limit**: one token bucket shared by all connections, changeable live.
- **Queue**: max concurrent (1–16), FIFO, pause/resume/cancel/retry/remove,
  pause-all/resume-all, persisted in `queue.json`; interrupted downloads continue
  after restart.
- **Scheduler**: no new download starts before `schedule_start_at` or after
  `schedule_stop_at` (running ones continue), re-checked every 5 s.
- **Clipboard capture**: opt-in; only links copied *after* enabling are offered.
- **Proxy**: `http://`, `https://`, `socks5://`.
- **Cookies/headers**: Netscape `cookies.txt` (kept in memory; only the path is
  remembered) and per-site header rules; validated, no CR/LF, no hop-by-hop
  headers. reqwest drops `Authorization`/`Cookie` on cross-host redirects.
- **Categories**: same rules as v0.x plus user rules; optional per-category folders.
- **History**: SQLite; URLs with credentials or query strings are never stored
  (same privacy rule as v0.x, including purging legacy rows).

### UI

Tauri 2 webview, TypeScript, Nepali by default with English and Hindi; dark,
light and system themes; glass panels with light depth/tilt on hover that switch
off for `prefers-reduced-motion` or the in-app setting; fluid layout from 360 px
phones to desktop (CSS grid/flex, `clamp()`, safe-area insets, no horizontal
scroll). Everything is bundled — no CDN, no web fonts, works offline.

### Updates

1. **In-app check (shipping now)**: on start (after a short delay) and every 6 h,
   one anonymous GET to the public Releases API; 10 s timeout; offline is silent.
   The popup shows the version, release notes, *Update now / Later / Skip this
   version*. *Update now* downloads the installer for this OS/arch, verifies it
   against the release's `SHA256SUMS` and opens it with the OS installer (the OS
   asks the user; no silent install is claimed). No SHA256SUMS → it refuses and
   opens the release page. macOS (unsigned) and iOS open the release page.
2. **Tauri signed updater (prepared, not enabled)**: needs a minisign key pair
   whose private key exists only as the Actions secret
   `TAURI_SIGNING_PRIVATE_KEY` (+ `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). The Hark
   GitHub App cannot write repository secrets, so the owner must:
   `npx @tauri-apps/cli signer generate -w krb-updater.key`, add the private key
   as that secret, put the public key in `tauri.conf.json → plugins.updater.pubkey`.
   Until then the release workflow does not produce updater signatures.

### Mobile

`lib.rs` has the `mobile_entry_point`; data lives in the app data folder on
Android/iOS. CI attempts an Android APK (`tauri android build`); it is
best-effort and only attached when it builds. iOS needs Apple signing, which is a
paid account — only an unsigned build could be offered, clearly labelled.

## Data migration from Python v0.x

The Rust edition uses the **same data folder and formats**:

| Item | Location (unchanged) | Handling |
| --- | --- | --- |
| Data folder | `portable.flag` beside the exe → `data/`; else `%LOCALAPPDATA%\KRB DOWNLOADER` or `~/.local/share/KRB DOWNLOADER` | identical rule |
| `settings.json` | data folder | same keys; new keys added; unknown keys preserved |
| `history.sqlite3` | data folder | same `downloads` table; adds nullable `path`, `sha256` columns (v0.x ignores them) |
| new `queue.json` | data folder | Rust only |

Before the first write, `backup-v0/` receives a copy of `settings.json` and
`history.sqlite3` (once, marker `.rust-migrated`). Tested in
`legacy.rs`, `settings.rs` and `history.rs`.

## Rollback plan

- v0.5.x Python releases stay published and are not deleted or edited.
- The Python app stays in this repository (`src/`) and its CI/release workflows
  keep running unchanged until the cut-over; at v1.0.0 it moves to `legacy/`.
- Rust pre-releases are published as **pre-release** so `/releases/latest` (used by
  v0.5.x's update popup) keeps pointing at the stable Python build.
- To roll back a machine: uninstall the Rust build, install v0.5.x; it reads the
  same `settings.json`/`history.sqlite3`. If anything looks wrong, copy the files
  from `backup-v0/` back into the data folder.

## Cut-over criteria (v1.0.0)

All rows in the parity table of [PROGRESS.md](PROGRESS.md) are done, CI is green
on Windows/macOS/Linux, the installers launch in the CI smoke test, and the owner
has tried a pre-release.
