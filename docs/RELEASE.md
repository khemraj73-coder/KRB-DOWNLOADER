# Release Process

Release artifacts are built via `.github/workflows/release.yml` on tag pushes (`v*`):
- **Windows**: NSIS installer (`.exe`), MSI installer (`.msi`), standalone CLI binary (`krb-downloader.exe`)
- **macOS**: `.dmg` bundle + standalone CLI
- **Linux**: `.AppImage`, `.deb`, `.rpm` + standalone CLI
- **Checksums**: `SHA256SUMS-<platform>.txt`

No platform binary or app store submission is claimed as published until built, signed, and approved with real credentials/runners.

## Completion run (2026-12-31)
- Tagging `v2.2.0` triggers the existing Release workflow: desktop
  Windows/macOS/Linux installers + CLI + SHA-256 checksums, draft release.
- Signing blockers (honest): no Windows code-signing certificate, no
  Apple Developer ID/notarization, no Android keystore, no iOS signing/
  TestFlight account in this environment — installers will be unsigned;
  macOS Gatekeeper / Windows SmartScreen will warn. Android/iOS are
  native helper shells, not full store apps; Web PWA is built locally.
- Workflow-file edits are blocked for the GitHub App integration
  (no Workflows permission); adding Android/Web jobs to release.yml
  needs the owner or a token with workflow scope.
