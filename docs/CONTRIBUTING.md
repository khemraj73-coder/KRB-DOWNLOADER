# Contributing

1. Run `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
2. Run `cargo test --workspace` and `node --test apps/web/src/engine.test.mjs`.
3. Never add OpenSSL/native-tls dependencies, telemetry, DRM circumvention, or credential storage in SQLite.
4. Keep PRs focused and include tests for any security or protocol change.
