# Contributor starter tasks

These are suggested starter tasks, not claims that GitHub issues have already been opened.

## Documentation and localization
- Review Nepali, English and Hindi wording for clarity; preserve all locale keys and placeholders.
- Improve the Nepali quick start with screenshots only after a real Windows build has been manually tested.
- Review `README.md`, `README.ne.md`, `QUICK_START.ne.md`, and installer instructions for consistency with [RELEASE_CHECKLIST.md](RELEASE_CHECKLIST.md).

## Tests and quality
- Expand deterministic local edge-case tests for malformed HTTP metadata, unusual Content-Disposition headers, and safe filename handling without live network services.
- Expand queue recovery tests for interrupted and paused records under concurrent cancellation and shutdown without live network services.
- Add theme-schema tests for malformed colors, contrast edge cases, and missing required keys beyond the existing loader checks in `tests/test_i18n.py`.
- Add deterministic parser tests for DASH MPD profiles and MediaQueue edge cases.

## Manual validation tasks (required before v1.0)
- Test the desktop app on clean Windows 10 and Windows 11 VMs, including Devanagari fonts, HiDPI, normal vs `portable.flag` data paths, and upgrade/uninstall behavior.
- Verify Chrome, Edge, and temporary Firefox extension pairing and exact `127.0.0.1:8765` permission scope.
- Test FTP/FTPS against independent local test servers with a test certificate and document interoperability results.
- Review keyboard navigation and screen-reader behavior; record reproducible accessibility findings.
- Run `python scripts/collect_release_evidence.py --run-gates` to generate an auditable local evidence packet (installer checksum verification + unchecked manual/legal sign-off gates).

## Contribution rules
Use generated files and local fixtures. Do not test against copyrighted media or production accounts. Follow [CONTRIBUTING.md](../CONTRIBUTING.md), [SECURITY.md](../SECURITY.md) and the project's legal boundaries.
