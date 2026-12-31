# Python to Rust Migration Guide

See `crates/krb-storage/src/legacy_python.rs` for the exact migration implementation.

- **Settings migrated**: `language`, `theme`, `max_concurrent`, `segments`, `speed_limit_bps`, `download_directory`, `reduce_motion`, `clipboard_monitor`, `schedule_start_at`, `schedule_stop_at`.
- **Security upgrades applied**: `update_checks` defaults to `false` (signed opt-in updates only). Query-signed or credential-bearing URLs are never imported.
- **Rollback**: Because the Python v0.5 directory is opened strictly read-only, rolling back requires only launching the legacy Python binary in `legacy-python/`.
