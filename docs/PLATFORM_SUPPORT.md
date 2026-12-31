# Platform Support Matrix

| Platform | Runtime / Stack | Packaging Targets | Key Limitations |
|---|---|---|---|
| Windows 10/11 (x64) | Rust + Tauri 2 + Svelte 5 | NSIS `.exe`, `.msi`, CLI `.exe` | Signing requires EV/OV cert secrets |
| macOS (Apple Silicon / Intel) | Rust + Tauri 2 + Svelte 5 | `.dmg`, CLI | Notarization requires Apple Developer ID |
| Linux (Ubuntu/Debian/Fedora) | Rust + Tauri 2 + Svelte 5 | `.AppImage`, `.deb`, `.rpm`, CLI | Requires WebKitGTK 4.1 |
| Android | Kotlin `DownloadService` + Rust core | `.apk`, `.aab` | Subject to Android `dataSync` foreground service limits |
| iOS / iPadOS | Swift `BackgroundDownloadManager` + Rust core | Xcode project / `.ipa` | Subject to Apple `URLSession` background limits; requires macOS + Xcode to build |
| Web (Chrome/Edge/Firefox/Safari) | Svelte 5 + TypeScript + ESM | Static PWA | Browser sandbox restricts raw filesystem/FTP/parallel socket control |
