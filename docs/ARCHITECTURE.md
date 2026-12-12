# Architecture

- `_meta.py`: product identity/version source.
- `engine/`: UI-independent orchestration, speed and state.
- `protocols/`: protocol adapters.
- `cli.py`: headless harness.
- `ui/`: future CustomTkinter UI; consumes events, never blocks.
- `i18n/`, `locales/`, `themes/`: future translation/theme infrastructure.
- `tests/`: local-only generated fixtures.

Phase 1 uses standard-library urllib, threads, JSON and pathlib. Segments write disjoint ranges to a temporary file. Resume requires matching ETag/Last-Modified. Non-range servers fall back to one stream.
