# KRB DOWNLOADER — Rust + Tauri 2 edition

**Khemraj Bhattarai · KRB — Developer • Builder • Innovator**
*Dream • Code • Build • Share — Turning Ideas into Digital Reality.*

This folder is the next generation of KRB DOWNLOADER. The Python v0.5.x app in
`../src` stays the stable release until this edition reaches parity
(see [../docs/MIGRATION_RUST.md](../docs/MIGRATION_RUST.md) and
[../docs/PROGRESS.md](../docs/PROGRESS.md)).

| Part | What it is |
| --- | --- |
| `krb-core/` | Download engine library: segmented multi-connection, pause/resume across restarts, retry with backoff, SHA-256 verify, speed limit, queue + scheduler, history (SQLite), cookies/headers, update check |
| `krb-core/src/bin/krb-downloader-cli.rs` | Headless CLI on the same engine |
| `app/` | Tauri 2 desktop app (Windows/macOS/Linux; Android best-effort) with a TypeScript UI in Nepali, English and Hindi |

## Build

```bash
# engine + CLI
cd rust && cargo test -p krb-core && cargo run -p krb-core --bin krb-downloader-cli -- https://example.com/file.iso -o ~/Downloads

# desktop app (needs Node 20+, and on Linux: libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev)
cd rust/app && npm ci && npx tauri build
```

UI checks: `npm run test:ui` (translations) and `npm run test:ui-smoke`
(Playwright at 360/412/768/1366 px, online and offline).

## Privacy

No telemetry, no accounts, no ads. The only automatic network call is an
anonymous update check to the public GitHub Releases API (can be turned off).
Cookies you import stay in memory on your device; URLs with credentials or
query tokens are never written to history, and resume files store only a hash
of the URL.

Copyright (c) 2026 Khemraj Bhattarai. All rights reserved. See [../LICENSE](../LICENSE).
