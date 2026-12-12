# Architecture

- `_meta.py`: product identity and version source.
- `engine/downloader.py`: direct HTTP/HTTPS segmented engine, resume, retries, speed and events.
- `engine/queue.py` and `engine/manager.py`: priority queue, concurrency, scheduling gate, global bandwidth limiter and worker lifecycle.
- `engine/storage.py`: local SQLite history and atomic JSON settings.
- `engine/categories.py`: extension-based category rules.
- `protocols/`: isolated FTP/FTPS and plain finite HLS adapters.
- `integrations/loopback.py`: authenticated 127.0.0.1 browser handoff endpoint; only exact extension origins are accepted.
- `cli.py` / `gui.py`: headless CLI and CustomTkinter desktop entry points.
- `ui/`: desktop shell; all downloads execute in worker threads and UI updates are polled from a thread-safe event queue.
- `i18n/`, `locales/`, `themes/`: Nepali, English and Hindi locale resources plus validated JSON themes.
- `browser-extension/`: optional user-initiated link context-menu extension; no page scanning or automatic interception.
- `tests/`: local-only generated HTTP fixtures and protocol/security tests.

All application state is local. No telemetry is included. HTTP(S) uses urllib with TLS verification enabled. FTP is plaintext only with explicit caller opt-in; FTPS uses a verified SSL context. HLS support is restricted to finite, unencrypted media playlists; encrypted, DRM, master, live and byte-range playlists are refused.

Windows packaging uses cx_Freeze and an Inno Setup script. CI validates Python 3.12–3.15 on Linux and builds the Windows package separately. A successful CI build is not a substitute for manual Windows 10/11 GUI and clean-VM installer testing.
