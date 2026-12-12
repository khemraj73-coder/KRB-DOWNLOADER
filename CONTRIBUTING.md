# Contributing

Thank you for considering a contribution to KRB DOWNLOADER.

## Before you start

- Read [the project status](docs/PROGRESS.md), [master plan](docs/MASTER_PLAN.md), [architecture](docs/ARCHITECTURE.md) and the relevant phase prompt in `prompts/`.
- Check [security boundaries](SECURITY.md) and [legal/compliance rules](docs/LEGAL_AND_COMPLIANCE.md).
- Keep the project privacy-first and direct-link-only. Do not add torrent/magnet support, site extractors, scraping, DRM circumvention, login/paywall/captcha bypass, telemetry or automatic execution of downloaded files.
- Do not add a dependency, font, icon or other asset until its licence is verified and recorded in `THIRD_PARTY_NOTICES.md`.

## Development setup

Python 3.12 or newer:

```bash
python -m pip install -e ".[dev,gui]"
```

Run the desktop app with:

```bash
python -m krb_downloader
```

Run the CLI help:

```bash
python -m krb_downloader --help
```

## Tests and checks

```bash
python -m pytest
python -m ruff check .
python scripts/check_licenses.py
```

Use local HTTP fixtures, generated files and local protocol test doubles only. Never use copyrighted third-party media or live production accounts in tests. Add deterministic regression tests for bug fixes.

## Pull requests

- Keep changes focused and explain the user-visible impact and security/privacy implications.
- Use type hints, `pathlib`, small modules and Conventional Commit messages.
- Keep the engine headless and non-blocking; isolate CustomTkinter code under `src/krb_downloader/ui/`.
- Add translations for every new user-facing string in Nepali, English and Hindi; preserve placeholders and locale-key parity.
- Update `docs/PROGRESS.md`, `CHANGELOG.md` and `docs/DECISIONS.md` after substantive changes.
- Do not claim Windows GUI, installer, browser or real-server validation unless it was actually performed. Record manual checks separately from CI.

## Community standards

Contributors are expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md). Report security vulnerabilities privately using the process in [SECURITY.md](SECURITY.md), not in a public issue.
