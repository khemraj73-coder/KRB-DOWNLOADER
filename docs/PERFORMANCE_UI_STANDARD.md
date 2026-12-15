# KRB DOWNLOADER 2.x — Performance and UI Standard

Status: approved engineering direction for the Rust rewrite. Targets below are acceptance goals, not measured results.

## Product goals

KRB DOWNLOADER should feel responsive, look polished, and use modest system resources. A visually rich interface must not require a browser runtime, large embedded web assets, or continuous animation.

## Desktop UI decision

Use **Slint with Rust** for the native desktop interface.

Reasons:
- Declarative Slint UI compiled ahead of time and connected directly to the Rust application core.
- Native desktop windowing without embedding Chromium/WebView.
- Small runtime and allocation-conscious component model.
- FemtoVG GPU rendering for polished graphics, with the software renderer retained as a fallback where supported.
- Keep the renderer feature set narrow: do not add Skia, Qt, or experimental Vello unless measured evidence justifies the extra footprint.
- Review Slint's current licensing and attribution requirements before shipping; include the required About/attribution experience when using its royalty-free application license.

References:
- https://slint.dev/
- https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/
- https://docs.slint.dev/latest/docs/rust/slint/docs/cargo_features/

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
- Default concurrency: 4 tasks, user-configurable with a safe upper bound.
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

- [ ] Slint prototype builds on Windows, Linux, and macOS in CI.
- [ ] Dark and light themes work without restarting.
- [ ] Nepali/Devanagari, English, and Hindi text render correctly.
- [ ] Keyboard navigation, focus indication, screen-reader labels, and contrast are reviewed.
- [ ] Large download history remains responsive without rendering every row at once.
- [ ] UI remains responsive during multiple transfers and disk activity.
- [ ] No network or blocking disk operation runs on the UI thread.
- [ ] Memory and performance budgets are measured on release builds.
- [ ] Slint license and attribution obligations are documented and satisfied.
