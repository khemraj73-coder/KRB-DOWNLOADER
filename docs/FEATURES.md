# Features

- **Download Engine**: HTTP, HTTPS, FTP (explicit opt-in), verified FTPS, finite unencrypted HLS/M3U8, custom headers, proxy validation, pause/resume/cancel, priority queue, duplicate detection, speed limiter (`TokenBucket`), streaming SHA-256 verification, exponential backoff with jitter.
- **Security & Privacy**: Credential redaction, Windows reserved-name filename sanitization, symlink refusal, HTTPS-to-HTTP redirect downgrade refusal, cross-origin sensitive header stripping, opt-in `127.0.0.1` CSPRNG Bearer token browser handoff.
- **Media Player & Tools**: Dark-cinema Svelte 5 player (`play`/`pause`, frame stepping, playback speed `0.5x–2.0x`, A-B repeat, loop, subtitle delay control, PiP, screenshot capture), `ffprobe` metadata inspection, cancellable `ffmpeg` conversion/trimming/audio extraction/thumbnails, SRT parsing & sync.
- **Localization & Themes**: Nepali (`ne`), English (`en`), Hindi (`hi`); Dark, Light, System, Midnight Black, Arctic White, Ocean Blue, Emerald, Aurora, Sunset, Graphite, and Glass Fluent themes; `prefers-reduced-motion` support.
- **Backward Compatibility**: Read-only migration from legacy Python v0.5 `history.db` and `settings.json`.
