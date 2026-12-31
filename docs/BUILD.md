# Build Instructions

## Prerequisites
- Rust Stable `1.85+` (`rustup default stable`)
- Node.js `20+` and npm
- FFmpeg / ffprobe (runtime tool for media probing and conversion)
- Linux desktop builds: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`

## Build Commands

```bash
# Rust workspace check & tests
cargo check --workspace --all-targets
cargo test --workspace --exclude krb-downloader-desktop
cargo build --release -p krb-cli

# Web PWA unit tests
node --test apps/web/src/engine.test.mjs

# Desktop installers (Windows/macOS/Linux)
npm --workspace=apps/desktop install
npm --workspace=apps/desktop run tauri build
```
