# Testing & Verification Status

## Honest Environment Boundary

Inside the build sandbox used to generate this repository:
- **Available**: Node.js `v18.20.4`, Python `3.11.2`, FFmpeg/ffprobe `5.1.9`, GCC `12.2.0`.
- **Not available**: `rustc`, `cargo`, `pnpm`, Android SDK, Xcode/iOS SDK, signing certificates, outbound network.

Therefore:
- **Passed (executed in sandbox)**:
  - Web engine ESM unit tests (`node --test apps/web/src/engine.test.mjs`)
  - Python v0.5 baseline benchmark (`scripts/benchmark_baseline.py --json`)
- **Blocked by environment (must run on GitHub Actions / local workstation)**:
  - `cargo check`, `cargo clippy -D warnings`, `cargo test --workspace`
  - `cargo audit`, `cargo deny`
  - Tauri 2 desktop bundling (NSIS/MSI/DMG/AppImage/DEB/RPM)
  - Android APK/AAB & iOS Xcode/IPA builds
  - Rust vs Python runtime benchmark comparison
