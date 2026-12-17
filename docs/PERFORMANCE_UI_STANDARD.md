# KRB DOWNLOADER 2.x — Performance and UI Standard

Status: approved engineering direction for the Rust rewrite. Targets below are acceptance goals, not measured results.

## Product goals

KRB DOWNLOADER should feel responsive, look polished, and use modest system resources. A visually rich interface must not require a browser runtime, large embedded web assets, or continuous animation.

## Desktop UI decision

The current Rust 2.x implementation uses **eframe/egui** for its native desktop preview. Keep this renderer for the current migration rather than introducing a second UI framework during feature-parity work. The GUI delegates downloads to the Rust CLI child process; network transfer and persistence logic remain outside the immediate-mode UI.

Engineering rationale and constraints:
- Keep the desktop application native; do not embed Chromium or a WebView for the downloader UI.
- Prefer the existing eframe/egui architecture until measurements demonstrate a concrete limitation that justifies a migration.
- Keep UI state updates bounded and event-driven; avoid busy polling and unbounded progress/log queues.
- Revisit renderer licensing, accessibility, keyboard navigation, HiDPI behavior and platform-specific rendering before stable release.
- Any future renderer change requires a documented comparison of binary size, idle/active RAM, responsiveness, accessibility and maintenance cost, plus a tested migration plan.

The current eframe/egui implementation is an alpha preview, not a finished product UI. These performance budgets remain targets until measured on documented reference hardware.

## Visual design standard

- Premium, clean download-manager dashboard with dark and light themes.
- Clear hierarchy: URL entry and primary Download action, active downloads, queue, completed history, and settings.
- Smooth but restrained progress bars, clear status labels, readable speed and ETA, and subtle hover/focus states.
- No heavy blur, large animated backgrounds, video backgrounds, unnecessary shadows, or constant motion.
- Respect OS reduced-motion/accessibility preferences where supported.
- Nepali-first language support, with English and Hindi available; use fonts that correctly render Devanagari.
- Keep icons/vector assets optimized; avoid shipping large raster backgrounds.

## Performance budgets (release acceptance targets)

Measure on a documented Windows 11 reference machine and record OS, CPU, RAM, build profile, renderer, and test scenario.

- Idle working set: target <= 80 MiB after startup and warm-up.
- Four active HTTP downloads: target <= 160 MiB working set, excluding file-system cache attributable to the OS.
- UI interaction latency: target < 100 ms for ordinary local actions.
- UI progress refresh: 4–10 updates per second; do not redraw for every network chunk.
- Download memory: bounded streaming; never buffer a complete file in RAM.
- Default concurrency: 3 tasks in the current Rust settings; user-configurable up to the validated limit of 16.
- Runtime worker threads: explicitly bounded; do not automatically spawn one thread per CPU core without measurement.
- Idle CPU: no busy polling; event-driven updates and timers only when required.
- Release build: optimized, stripped where platform-safe, and benchmarked separately from debug builds.

These are goals to validate, not guarantees. If a target is missed, profile first and document the measured bottleneck before adding complexity.

## Engineering rules

1. Keep network, disk I/O, database work, and hashing off the UI thread.
2. Use bounded channels between the engine and UI; coalesce progress events so stale updates cannot build up in memory.
3. Use streaming I/O and bounded buffers. Never collect a whole response body in memory.
4. Batch disk synchronization and resume checkpoints using a documented durability interval; always sync the final file before atomic finalization.
5. Bound queue size, active tasks, retries, and retained history.
6. Avoid unbounded task spawning and unbounded log/event buffers.
7. Cache only small, reusable UI assets; cap and clear transient caches.
8. Benchmark single and multiple downloads with small and large files, slow networks, cancellation, resume, and long-running queues.
9. Track peak memory, idle memory, CPU, throughput, UI frame responsiveness, and binary size in CI or repeatable manual benchmark scripts.
10. Preserve correctness and crash recovery; never trade safe resume/finalization for a benchmark win.

## UI acceptance checklist

- [x] Current eframe/egui desktop preview builds as part of Rust CI on Windows, Linux, and macOS; complete manual UI QA remains outstanding.
- [ ] Dark and light themes work without restarting.
- [ ] Nepali/Devanagari, English, and Hindi text render correctly.
- [x] First-run safety and alpha notice is available in English, Nepali and Hindi.
- [ ] Keyboard navigation, focus indication, screen-reader labels, and contrast are reviewed.
- [ ] Large download history remains responsive without rendering every row at once.
- [ ] UI remains responsive during multiple transfers and disk activity.
- [ ] No network or blocking disk operation runs on the UI thread.
- [ ] Memory and performance budgets are measured on release builds.
- [ ] eframe/egui license notices and all dependency attribution obligations are documented and satisfied.
