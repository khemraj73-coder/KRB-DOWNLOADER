# KRB DOWNLOADER — Rust rewrite

This directory contains the isolated Rust 2.x migration. The existing Python application remains intact on `main`; this branch is not yet a replacement for the stable application.

## Current alpha scope

- Native desktop preview launched with `krb-downloader --gui` (or `cargo run --release -- --gui`). It uses the same Rust CLI engine in a child process and supports direct HTTP(S) downloads, pasted multi-URL batches, saved queue recovery, queue reordering/removal, concurrency preferences, Light/Dark/System appearance, partial English/Nepali/Hindi translations, recent SQLite history, live byte progress, and cooperative Cancel/Pause/Resume controls. Pause suspends active HTTP stream reads and stops new queue admissions; Resume continues the streams. The desktop remains an alpha preview: full translation review, file-picker integration, accessibility/HiDPI testing, history/settings migration from Python, and full feature parity remain outstanding.

- Rust 2024 / Tokio asynchronous command-line downloader.
- HTTP(S) streaming with TLS verification through rustls.
- URL validation rejects unsupported schemes and embedded credentials.
- Bounded request timeout, redirect limit, and HTTPS-to-HTTP downgrade protection.
- Sanitized URL-derived filenames and destination conflict protection.
- Temporary-file output with atomic no-overwrite finalization.
- Typed download lifecycle states: queued, connecting, downloading, finalizing, completed, failed, and cancelled.
- Byte-accurate progress accounting, percentage calculation when the server provides a known non-zero length, and remaining-byte calculation.
- Graceful Ctrl-C cancellation while streaming: syncs completed bytes, retains the partial file only when resumable metadata exists, and discards non-resumable temporary data.
- Bounded request retry policy for connection/time-out failures and transient HTTP statuses (408, 425, 429, 500, 502, 503, 504), with capped exponential backoff and a maximum of three total attempts. Numeric and HTTP-date `Retry-After` response values are honored up to the configured 8-second cap; invalid dates fall back to exponential backoff, while past dates trigger an immediate retry.
- Unit tests for URL validation, filename handling, state transitions, progress accounting, retry limits, transient status classification, capped exponential backoff, and bounded numeric plus HTTP-date `Retry-After` handling.

- Bounded asynchronous FIFO worker execution is integrated with the real HTTP(S) download engine through `--queue-file`. It launches up to the saved or per-run concurrency limit, uses each worker's normal retry/resume/history flow, releases slots after success or failure, and continues later jobs after an individual failure. When `--history-db` is enabled, the queue order, concurrency and safe job descriptors are persisted atomically and checkpointed as workers start and finish; without that option, the batch is in-memory only.
- Deterministic FIFO queue core with validated 1–16 worker limit, duplicate/empty ID rejection, explicit lifecycle transitions, safe runtime limit changes without preempting active workers, and unit tests for concurrency ceiling, failure isolation, FIFO order and slot release.

- Typed persistent preferences: validated theme (system/light/dark), language (Nepali/English/Hindi), concurrent-download limit, retry count, and optional bandwidth cap are stored as one SQLite setting. The CLI now loads these preferences when `--history-db` is supplied: retry attempts control request and stream-resume retries, the concurrency setting controls queue workers, and one shared bandwidth scheduler applies the configured aggregate bytes-per-second cap across all queue workers. Without a history database, safe defaults apply. Theme and language are persisted for the future desktop UI.
- Optional SQLite download history via `--history-db <path>`; records are created before the HTTP request, byte progress and server-reported total size are saved at durable checkpoints, and terminal states are recorded on completion, cancellation, stream failure, and initial/resume request failure. SQLite work runs on Tokio's blocking thread pool. The history stores only URL origin/path (never credentials, query parameters or fragments), destination, byte counts, status and completion time. Omitting the option keeps the CLI stateless and creates no database.
- Initial HTTP resume protocol core: builds `Range` / `If-Range` requests and validates `206 Partial Content`, `Content-Range`, content length, resource size, and ETag / Last-Modified consistency before append.
- Resume protocol unit tests reject ignored ranges, wrong offsets, malformed Content-Range values, incorrect segment lengths, weak/malformed ETags, changed ETag/Last-Modified validators, and changed resource sizes; request tests verify Range and If-Range headers.
- Local TCP/HTTP integration tests exercise real Reqwest requests against mock servers, verify `Range` / `If-Range` headers, accept valid `206` responses, and reject a server that ignores the range and returns `200`.
- CLI integration tests use local HTTP servers to verify successful resume/finalization, refusal to append when a server ignores a Range request, refusal to append when the remote ETag changes, recovery after an interrupted transfer, automatic same-run resume after a dropped response body, and retry after a transient HTTP 503 response. Both same-run and next-run recovery validate the saved offset and server validator before appending. Automated signal-driven cancellation coverage is still pending.
- Resume metadata now supports validated JSON serialization/deserialization, checks that the on-disk partial-file length matches its saved offset, and stores a SHA-256 URL fingerprint rather than persisting potentially sensitive signed URLs or query tokens.
- Resume metadata can verify that a requested URL matches the saved fingerprint without exposing the original URL.
- The CLI now attempts to resume an existing partial download using its sidecar metadata, validates URL identity and the server's `206 Partial Content` response before appending, and persists byte offsets only after syncing the partial file. Durable checkpoints are batched at 4 MiB intervals instead of forcing a disk sync for every network chunk; cancellation and interrupted streams sync and save a final safe checkpoint when the server supports validated resume.
- Resume sidecar updates use a unique, create-new staging file and atomic replacement (including the Windows `MoveFileExW` replace-existing path), avoiding a Windows-only failure when advancing metadata across multiple chunks. A regression test verifies that an existing sidecar can be updated.
- If a crash leaves extra bytes beyond the last persisted offset, the CLI truncates only that uncommitted tail before requesting the remaining range. A partial file without valid metadata, a mismatched URL, or an invalid server response is rejected rather than appended unsafely.
- Resume is available only when the server provides a usable strong ETag or Last-Modified validator and a known total length. Servers without these validators can still complete a fresh download, but interrupted downloads are not resumable.
- Large fresh downloads (16 MiB or larger) use up to four parallel HTTP byte-range requests when a HEAD response advertises `Accept-Ranges: bytes`, a known content length, and a strong ETag or Last-Modified validator. Every segment must return the exact requested `206 Content-Range`, expected length, and matching validator before the output is finalized. Unsupported servers continue through the normal single-stream path. A failed segmented transfer is discarded rather than assembled from unverified bytes; segmented partials are not yet resumable, while the single-stream resume path remains available for subsequent runs.


## Batch queue

Run several HTTP(S) downloads from a UTF-8 text file, one URL per line. Blank lines and lines beginning with `#` are ignored. The scheduler runs downloads concurrently using the saved `max_concurrent_downloads` preference (default 3, maximum 16). Use `--max-concurrent` to override the limit for one queue run. Each item uses the normal safe temporary-file, resume, retry, and optional SQLite history flow.

```sh
krb-downloader --queue-file downloads.txt
krb-downloader --queue-file downloads.txt --max-concurrent 5
krb-downloader --queue-file downloads.txt --history-db "$HOME/.local/share/krb-downloader/history.sqlite3"
# After an interruption, restore unfinished jobs:
krb-downloader --resume-queue --history-db "$HOME/.local/share/krb-downloader/history.sqlite3"
# Remove the saved queue:
krb-downloader --clear-queue --history-db "$HOME/.local/share/krb-downloader/history.sqlite3"
```

Queue files do not accept a shared `--output` path; each URL determines its own sanitized filename. If two URLs resolve to the same destination filename, the existing destination-conflict protection prevents overwriting. When `--history-db` is supplied, the CLI now saves queue order, concurrency and matching job descriptors together in one SQLite setting. The scheduler checkpoints after worker admission and each terminal transition, so a process restart can restore unfinished jobs in FIFO order and rely on the download engine's validator-checked partial-file resume. Use `--resume-queue --history-db <path>` to continue the saved queue, or `--clear-queue --history-db <path>` to discard it. Query-bearing/signed URLs are still downloaded normally, but that entire queue is deliberately excluded from restart persistence so access tokens are never stored. The desktop GUI also restores the saved queue on launch, exposes reorder/remove actions for queued items, and can resume the saved work.

## SHA-256 verification

For a single direct HTTP(S) download, provide the expected SHA-256 digest to verify the completed temporary file before it is atomically published:

```sh
krb-downloader "https://example.test/archive.zip" --output archive.zip --expected-sha256 b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9
```

The digest must be exactly 64 hexadecimal characters. Verification reads the temporary file in bounded 1 MiB chunks rather than loading the whole download into memory. A mismatch discards the unverified temporary file and marks the history entry as failed; the destination is never published. Segmented multi-connection mode is bypassed when an expected digest is supplied so verification runs against one complete temporary file. The desktop GUI exposes a digest field for a single new download; queue-wide verification is currently available in the CLI.

For a queue, create a checksum manifest with one entry per non-comment URL line in the queue file, in the same order. Each entry must be a 64-character SHA-256 digest, or a single hyphen (`-`) when that item should not be checked:

```text
b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9
-
2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824
```

Run the queue with:

```sh
krb-downloader --queue-file urls.txt --queue-sha256-file checksums.txt
```

The manifest entry count must exactly match the queue job count. The same option works with `--resume-queue --history-db <path>`; in that case, entries must match the currently pending restored jobs in their saved FIFO order. Checksum manifests are read at run time and are never stored in SQLite. A mismatch discards that item's unverified temporary download and marks the item failed; other queue workers continue normally.

## Custom HTTP headers and proxy

For direct HTTP(S) downloads, the CLI and desktop Home screen accept repeatable custom request headers and an optional HTTP/HTTPS proxy. The CLI options also apply to every item in a new queue or a restored queue:

```sh
krb-downloader "https://example.test/archive.zip" --header "Authorization: Bearer YOUR_TOKEN" --header "X-Client: krb"
krb-downloader "https://example.test/archive.zip" --proxy "http://127.0.0.1:8080"\nkrb-downloader --queue-file urls.txt --header "X-Client: krb" --proxy "http://127.0.0.1:8080"
```

Header values are validated and never written to SQLite history or resume metadata. Reserved transport headers (including Host, Range, If-Range and Content-Length) are rejected. Because arbitrary custom headers may contain credentials, redirects to a different origin are blocked whenever custom headers are configured; HTTPS-to-HTTP redirects remain blocked in all cases. Use care when passing secrets on command lines because the operating system may expose process arguments.

Proxy URLs must use HTTP or HTTPS and cannot contain embedded credentials, query parameters or fragments. Proxy URLs and headers are not persisted. These options are available in the CLI and desktop Home screen for single downloads, new queues and restored queues. GUI fields are session-only and are not saved to SQLite; when restoring a saved queue after restarting the app, re-enter any required headers and proxy settings. The CLI receives secret values as process arguments, so avoid long-lived credentials on shared systems.

## SQLite history

History is opt-in. Example:

```sh
krb-downloader "https://example.test/archive.zip" --output archive.zip --history-db "$HOME/.local/share/krb-downloader/history.sqlite3"
```

The CLI creates the parent directory and database on first use. It records the queued download, periodically updates byte progress at durable resume checkpoints, and records a terminal status. History reads/writes use Tokio's blocking thread pool so SQLite work does not block the async runtime. The database stores only URL origin and path; credentials, query parameters and fragments are omitted. The storage API also exposes safe retention pruning: callers may remove completed, failed, and cancelled entries whose finish time is at or before a cutoff timestamp (falling back to creation time when no finish time exists), while queued and downloading records are preserved. The current alpha exposes history persistence through the CLI flag and Rust storage API; a user-facing history browser, retention controls, import/export and settings UI are not yet implemented.


## FTP / explicit FTPS (CLI preview)

A standalone FTP transfer command is available for one remote file:

```sh
# Secure explicit FTPS (recommended)
cargo run --release --bin krb-downloader-ftp -- \
  "ftps://username:password@ftp.example.test/path/archive.zip" \
  --output "archive.zip"

# Plain FTP is blocked unless deliberately enabled:
cargo run --release --bin krb-downloader-ftp -- \
  "ftp://ftp.example.test/pub/archive.zip" \
  --output "archive.zip" --allow-plaintext
```

The FTP module streams binary data to a temporary file, checks the server-reported size when available, and publishes with a no-overwrite hard-link operation. Explicit FTPS uses the operating system's native TLS verifier; certificate validation is not disabled. Plain FTP requires the explicit `--allow-plaintext` flag because both credentials and content are unencrypted. The command currently runs as a standalone blocking worker and is not yet integrated into the desktop queue, history, pause/resume, scheduler, or browser handoff. Avoid putting passwords in shell history or process arguments; credential UI/secure storage remains to be implemented.

## Finite HLS media playlist (CLI preview)

A separate HLS command is available for direct, finite, unencrypted media playlists:

```sh
cargo run --release --bin krb-downloader-hls -- \
  "https://media.example.test/video/index.m3u8" \
  --output "video.ts"
```

The Rust HLS module resolves relative segment URLs, streams segments sequentially,
limits playlist size to 5 MiB, caps playlists at 10,000 segments and output at 20 GiB,
blocks HTTPS-to-HTTP redirects/downgrades, and never overwrites an existing output.
It rejects live playlists, master playlists, encryption/DRM, byte ranges, initialization
maps, and low-latency extensions. It currently produces a concatenated transport-stream
style output; it is not yet integrated into the desktop queue, history, pause/resume,
or per-segment progress UI. The standalone CLI and parser tests must pass CI before use.

## Native desktop preview

A first native desktop preview is available through the `--gui` flag:

```sh
krb-downloader --gui
```

The current eframe/egui window supports a single HTTP(S) download or a pasted multi-URL batch, configurable worker count, saved Light/Dark/System theme, partial English/Nepali/Hindi translations, live byte progress, activity output, saved-queue restore/reorder/remove, Pause/Resume and safe Cancel controls, and recent SQLite history with refresh and confirmed clear actions. Pause suspends active HTTP response-stream consumption and prevents new queue jobs from starting; Resume continues the active stream, while cancellation syncs a validated resumable checkpoint when available. It delegates transfers to the same CLI engine and stores its default history database under `.krb-downloader/history.sqlite3` in the current working directory. This remains an alpha preview: file-picker integration, accessibility review, deeper per-item live controls, and real Windows install/uninstall QA remain outstanding.

## SHA-256 verification

For a single HTTP(S) download, provide the expected 64-character SHA-256 digest:

```sh
krb-downloader "https://example.test/archive.zip" --output archive.zip --expected-sha256 B94D27B9934D3E08A52E52D7DA7DABFAC484EFE37A5380EE9088F7ACE2EFCDE9
```

The digest is case-insensitive. After the transfer completes, the CLI hashes the temporary file incrementally (1 MiB read buffer) before finalizing it. A matching digest is required to publish the destination file; on mismatch, the temporary download and resume sidecar are discarded. This option is currently limited to one new download. The desktop GUI exposes a digest field; batch-queue verification is not yet exposed.

## Build and test

```sh
cd rust
cargo fmt --check
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release
```

## Not yet at feature parity

The bounded FIFO queue and batch CLI are implemented, including saved concurrency, retry and aggregate bandwidth preferences, per-item history, and CLI restart recovery for non-secret HTTP(S) URLs. The scheduler persists queue state as workers start and finish; `--resume-queue` restores unfinished work and `--clear-queue` removes the saved snapshot. Signed/query-bearing URLs are not persisted. The GUI can restore, reorder and remove saved queue items; Pause suspends active HTTP stream consumption at chunk boundaries and stops new queue admissions until Resume. Large fresh files can use four validator-checked parallel HTTP ranges when the server supports them; segmented partials are not yet resumable. A per-user Inno Setup Windows x64 installer and tag-triggered prerelease workflow are defined. The Windows packaging workflow and real Windows install/uninstall QA must pass before any release is published. Live per-item transfer state, FTP/FTPS, finite HLS, browser handoff, browser extensions, full localization, and full security/manual QA remain outstanding. Do not publish this alpha as a stable release.

See [the migration plan](../docs/RUST_MIGRATION_PLAN.md).


Windows packaging uses a per-user install under `%LOCALAPPDATA%\\Programs\\KRB DOWNLOADER` and keeps the SQLite user-data directory separate from the application binaries so uninstall does not remove download history or preferences.


## Import data from the Python edition

The migration utility imports the legacy settings.json and history.sqlite3 into a new Rust SQLite database. **Close the Python app first.** It creates a timestamped backup folder beside the Python data directory before writing anything to the Rust database. It never deletes the Python source files.

From the repository root:

\`\`\`sh
cd rust
cargo run --release --bin krb-import-python -- "<PYTHON_DATA_DIRECTORY>" "<RUST_HISTORY_DATABASE>"
\`\`\`

For example, on Windows, the Python data directory is normally %LOCALAPPDATA%\\KRB DOWNLOADER; if portable.flag is beside the Python executable, use the adjacent data directory instead. Select the Rust history database path used by the new installation as the second argument.

The importer preserves the complete safe settings object under legacy.python_settings, maps supported language/theme/concurrency/bandwidth preferences into app.preferences, and archives legacy history rows in legacy_download_history with their original string IDs, category, state and timestamp strings. Rust's normal history table remains separate because its numeric IDs and schema differ. Credentials, signed/query URLs and fragment-bearing URLs are skipped; free-form error text is not imported because it may contain secrets. The import fingerprint prevents importing the same source snapshot twice. A changed source snapshot can be imported as a new batch.

This is an initial data-preservation migration, not yet a UI history merge. The legacy history archive is retained in SQLite for later display/export work. Always keep the generated backup until the Rust app has been verified with the migrated database.
