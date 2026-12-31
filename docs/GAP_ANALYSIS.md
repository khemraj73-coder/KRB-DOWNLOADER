# Gap Analysis — honest status (2026-12-31, parity run)

**KRB** · Developer • Builder • Innovator
**Khemraj Bhattarai** · Founder & Independent Software Developer
*Building Innovative Digital Experiences*

This codebase is an engineering alpha, not a signed production release.
Verified locally: Rust tests (excl. desktop), web tests, web + desktop
frontend builds. Evidence is recorded in `docs/FINAL_REPORT.md`.

## Implemented in the parity run (with tests)
- Priority-ordered queue scheduling: central dispatcher claims High >
  Normal > Low, FIFO within priority, bounded by `max_concurrent`.
- Pause/resume/cancel with state persisted to SQLite; desktop startup
  requeues persisted queued/connecting/downloading/paused jobs
  (`restore_persisted`). Resume passes saved ETag/Last-Modified validators
  into the transfer. Pause remains cooperative cancellation of the
  in-flight transfer (`.krbpart` kept), not an in-place freeze.
- Scheduler window consumer: `schedule_start_at`/`schedule_stop_at` gate
  dispatch (start <= now < stop, local time). Running downloads are not
  interrupted at the stop time (Python parity).
- Update checker: version parse/compare (incl. prerelease ordering),
  GitHub release JSON parse, draft/prerelease rejection, per-platform
  asset picking restricted to this repo's github.com URLs, one anonymous
  API GET. Check-only: no auto-install of unverified releases, by design.
- Clipboard URL detection helper: extracts/dedupes validated download
  URLs from arbitrary text (prose punctuation stripped, credentials
  rejected, plain FTP opt-in). Exposed as a desktop command + CLI
  `detect-urls`. Reading the OS clipboard / polling UI is not wired.
- Shutdown-after-complete consumer: fires once when the opt-in flag is on,
  at least one download completed this session, and nothing is
  queued/active/paused. Injectable hook (tests); default is the OS
  shutdown command. No countdown/cancel UI yet.
- Media auto-add on completion: Video/Audio completions are upserted into
  the media library when `auto_add_to_library` is on (deduped by path).
  No ffprobe metadata enrichment on auto-add yet.
- Desktop enqueue routing: HTTP/HTTPS segmented, FTP (explicit opt-in
  only), FTPS, and finite HLS (.m3u8 -> .ts) all go through the queue;
  priority + plain-FTP opt-in are desktop command parameters. FTP/HLS
  transfers are cooperatively cancellable (per chunk / per segment).

## Wired in completion run (2026-12-31)
- System tray (Show/Quit, left-click restore), close-to-tray so downloads
  keep running, completion/failure OS notifications (deduped), and OS
  clipboard polling (2s, only when `clipboard_monitor` is enabled) that
  prompts before enqueueing a copied download URL.
- Original Python interface restored as default: single window 920x700
  (min 740x560), header/toolbar (Add, Browser handoff, Settings,
  clipboard toggle, language नेपाली/English/हिन्दी, theme, About), speed
  graph, download cards with pause/resume/cancel, footer disclaimer,
  first-run wizard, folder browse, Ctrl+N. Extra Rust features (player,
  library, converter, 8 themes) remain as additional toolbar views.
- Release: existing `.github/workflows/release.yml` builds desktop
  Windows x64 / macOS arm64 / Linux x64 (NSIS/MSI/DMG/AppImage/DEB/RPM
  per tauri.conf) on `v*` tag or manual dispatch, draft release +
  checksums. The GitHub App used here cannot edit workflow files, so
  Android/iOS/Web jobs could not be added to that workflow from here;
  see `docs/RELEASE.md`.

## Known gaps (do not claim otherwise)
- Only history-safe URLs (no credentials/query/fragment) are persisted, so
  query-signed jobs cannot be restored after restart. Custom headers and
  per-job segment counts are not persisted either.
- Desktop Tauri Rust binary not compiled in this VM (missing gdk-3.0 /
  WebKitGTK system libraries); desktop frontend builds, and the new
  desktop commands follow existing patterns, but they are not
  compile-verified here. CI on a desktop-capable runner must verify.
- No Tauri updater plugin, signing, notarisation, or store publication;
  update checker is check-only until releases are signed/verified.
- Android/iOS are native helper shells, not buildable full apps.
- Web PWA hands downloads to the browser; it cannot do segmented downloads.
- Release workflow needs SHA-pinned actions and artifact-upload fixes
  before a public release; no remote repository was overwritten.
