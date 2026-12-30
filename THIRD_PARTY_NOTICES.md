# Third-party notices

The core engine and CLI use only the Python standard library (PSF License) and have zero third-party runtime dependencies. CustomTkinter, darkdetect and packaging are optional GUI runtime dependencies; cx-Freeze, wheel and setuptools are build-only. Development and CI audit dependencies are not part of the source-only CLI install.

## Python packages

| Component | Licence | Source | Purpose |
|---|---|---|---|
| Python standard library | PSF | https://docs.python.org/3/license.html | HTTP, threading, JSON, SQLite, CLI |
| CustomTkinter | MIT | https://github.com/TomSchimansky/CustomTkinter | Optional desktop UI (6.0.0 metadata also carries CC0-1.0 public-domain dedication) |
| darkdetect | BSD-3-Clause | https://github.com/albertosottile/darkdetect | Optional GUI appearance detection dependency |
| packaging | Apache-2.0 OR BSD-2-Clause | https://github.com/pypa/packaging | Transitive GUI runtime and build metadata helper |
| cx-Freeze | PSF | https://github.com/marcelotduarte/cx_Freeze | Windows application packaging (build only; pulls in freeze-core MIT, packaging, and Windows build tools lief Apache-2.0, striprtf BSD-3-Clause, python-msilib, and cabarchive LGPL-2.1-or-later — none of these build-only tools are bundled into `KRB DOWNLOADER.exe` or the Inno Setup installer) |
| freeze-core | MIT | https://github.com/marcelotduarte/freeze-core | Transitive cx-Freeze build backend (build only) |
| wheel | MIT | https://github.com/pypa/wheel | Build-time wheel packaging helper (build only) |
| setuptools | MIT | https://github.com/pypa/setuptools | Build backend (build only) |
| pytest | MIT | https://github.com/pytest-dev/pytest | Test runner (development only; transitive: iniconfig MIT, pluggy MIT, Pygments BSD-2-Clause) |
| iniconfig | MIT | https://github.com/pytest-dev/iniconfig | Transitive pytest configuration parser (development only) |
| pluggy | MIT | https://github.com/pytest-dev/pluggy | Transitive pytest plugin manager (development only) |
| Pygments | BSD-2-Clause | https://github.com/pygments/pygments | Transitive pytest syntax highlighter (development only) |
| Ruff | MIT | https://github.com/astral-sh/ruff | Linting and security static rules (development only) |
| pip-audit | Apache-2.0 | https://github.com/pypa/pip-audit | CI dependency vulnerability audit (CI only, never bundled) |

## CI and release automation actions

GitHub Actions used in `.github/workflows/` are pinned to immutable commit SHAs and are not bundled in distributed executables:

| Component | Licence | Source | Purpose |
|---|---|---|---|
| actions/checkout | MIT | https://github.com/actions/checkout | Repository checkout in CI/release/security workflows |
| actions/setup-python | MIT | https://github.com/actions/setup-python | Python runtime setup in CI/release/security workflows |
| actions/upload-artifact | MIT | https://github.com/actions/upload-artifact | Build, installer, checksum and dependency-inventory artifact upload |
| github/codeql-action | MIT | https://github.com/github/codeql-action | CodeQL security-extended static analysis (CI only) |
| softprops/action-gh-release | MIT | https://github.com/softprops/action-gh-release | GitHub Release asset publishing with digest verification (release only) |

## Policy

Future runtime dependencies, fonts and icon sets must use MIT, BSD, Apache-2.0, PSF, ISC, OFL or CC0-1.0 licences, must not introduce GPL/LGPL bundles, and must be listed here. CI and release workflows run `scripts/check_licenses.py` and `scripts/audit_dependencies.py` to verify declared and installed dependency notices; bundled Windows installer contents and transitive licences still require human release-gate review.

## Rust + Tauri 2 edition (`rust/`)

Main direct dependencies bundled into the Rust edition's binaries and UI. Their
full transitive tree is pinned in `rust/Cargo.lock` and `rust/app/package-lock.json`;
`cargo audit` and `npm audit` run in CI.

| Component | Licence | Source | Purpose |
|---|---|---|---|
| Tauri 2 + plugins (dialog, opener, clipboard-manager, notification) | MIT OR Apache-2.0 | https://github.com/tauri-apps/tauri | Desktop/mobile shell |
| tokio | MIT | https://github.com/tokio-rs/tokio | Async runtime |
| reqwest / hyper | MIT OR Apache-2.0 | https://github.com/seanmonstar/reqwest | HTTP client |
| rustls / ring | ISC AND MIT | https://github.com/rustls/rustls | TLS (no OpenSSL) |
| rusqlite | MIT | https://github.com/rusqlite/rusqlite | SQLite bindings |
| SQLite (bundled) | blessing | https://sqlite.org/copyright.html | History database (public-domain dedication) |
| serde / serde_json | MIT OR Apache-2.0 | https://github.com/serde-rs/serde | Settings/state files |
| sha2 | MIT OR Apache-2.0 | https://github.com/RustCrypto/hashes | SHA-256 |
| chrono, url, percent-encoding, futures-util, thiserror | MIT OR Apache-2.0 | https://crates.io | Utilities |
| Noto Sans Devanagari (subset, `rust/app/ui/fonts`) | OFL-1.1 | https://github.com/notofonts/devanagari | Offline Nepali/Hindi text rendering; licence in `rust/app/ui/fonts/OFL.txt` |
| TypeScript | Apache-2.0 | https://github.com/microsoft/TypeScript | UI build only (not shipped) |
| Playwright | Apache-2.0 | https://github.com/microsoft/playwright | UI tests only (not shipped) |
