# KRB DOWNLOADER

Created and maintained by Khemraj Bhattarai

**Paste a link, press one button, watch it fly.**

A privacy-first, general-purpose download manager for direct HTTP/HTTPS files. The engine is UI-independent and designed for Windows 10/11, with cross-platform support where practical.

> **Disclaimer:** Provided “as is”, without warranty. This software does not host, index, or provide content. Users are responsible for what they download and must respect copyright, licences, and site terms.

## Status

Project bootstrap is complete. Phase 1 (core HTTP/HTTPS engine) is in progress. Tests have not yet been executed in this editing environment. See [docs/PROGRESS.md](docs/PROGRESS.md) and [docs/MASTER_PLAN.md](docs/MASTER_PLAN.md).

## Quick start

Python 3.12+ is required. Python 3.15 compatibility is not yet verified; see the progress log.

\`\`\`bat
install.bat
run.bat --help
\`\`\`

For manual setup:

\`\`\`bat
python -m venv .venv
.venv\\Scripts\\activate
python -m pip install -e ".[dev]"
python -m krb_downloader --help
\`\`\`

## Contact

Khemraj Bhattarai — Khemraj73@gmail.com

---

Created and maintained by **Khemraj Bhattarai**.
