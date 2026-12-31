# Installation & Migration

## Installation
Download the appropriate native installer from GitHub Releases and verify its checksum against `SHA256SUMS-<platform>.txt`:
- Windows: `.exe` (NSIS) or `.msi`
- macOS: `.dmg`
- Linux: `.AppImage`, `.deb`, or `.rpm`
- Android: `.apk` (direct) or `.aab` (Play Store)
- Web: Deploy `apps/web` static assets over HTTPS.

## Migrating from Python v0.5.0

```bash
krb-downloader migrate-python --python-data-dir "/path/to/old/KRB DOWNLOADER"
```

The legacy Python `history.db` is opened strictly **read-only** and is never modified. Unsafe or query-signed URLs are skipped, legacy free-form error text is dropped to prevent secret leaks, and a pre-migration backup of the v2 database is created automatically.
