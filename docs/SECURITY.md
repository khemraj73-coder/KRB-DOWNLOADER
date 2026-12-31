# Security Policy

- **TLS**: Pure-Rust `rustls` with certificate verification enabled by default. No OpenSSL/native-tls.
- **Redirects**: Max 10 redirects; blocks HTTPS->HTTP downgrades, embedded credentials, and non-HTTP(S) schemes; strips `Authorization` and `Cookie` on cross-origin redirects.
- **Filesystem**: Sanitizes Windows reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`), blocks `..` traversal, refuses symlinks on partial/destination writes, never executes downloaded files.
- **History**: Rejects query-signed, fragment, and credential-bearing URLs from SQLite persistence.
- **Browser Handoff**: Opt-in only, bound strictly to `127.0.0.1`, authenticated by a 64-hex CSPRNG Bearer token checked with constant-time equality (`subtle::ConstantTimeEq`).
- **DRM & Compliance**: Refuses encrypted/DRM (`#EXT-X-KEY` != `NONE`) and live HLS streams. No telemetry.
- **Reporting**: Contact Khemraj Bhattarai (`Khemraj73@gmail.com`).
