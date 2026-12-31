# Release Process

Release artifacts are built via `.github/workflows/release.yml` on tag pushes (`v*`):
- **Windows**: NSIS installer (`.exe`), MSI installer (`.msi`), standalone CLI binary (`krb-downloader.exe`)
- **macOS**: `.dmg` bundle + standalone CLI
- **Linux**: `.AppImage`, `.deb`, `.rpm` + standalone CLI
- **Checksums**: `SHA256SUMS-<platform>.txt`

No platform binary or app store submission is claimed as published until built, signed, and approved with real credentials/runners.
