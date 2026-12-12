# Contributor starter tasks

These are suggested starter tasks, not claims that GitHub issues have already been opened.

## Documentation and localization
- Review Nepali, English and Hindi wording for clarity; preserve all locale keys and placeholders.
- Improve the Nepali quick start with screenshots only after a real Windows build has been manually tested.
- Review README and installer instructions for consistency with the current release checklist.

## Tests and quality
- Add deterministic local tests for malformed HTTP metadata and safe filename edge cases.
- Expand queue recovery tests for interrupted and paused records without using live network services.
- Add theme-schema tests for malformed colors and missing required keys.

## Manual validation tasks
- Test the desktop app on clean Windows 10 and Windows 11 VMs, including Devanagari fonts and HiDPI.
- Verify Chrome, Edge and temporary Firefox extension pairing and permission scope.
- Test FTP/FTPS against independent local test servers with a test certificate and document interoperability results.
- Review keyboard navigation and screen-reader behavior; record reproducible accessibility findings.

## Contribution rules
Use generated files and local fixtures. Do not test against copyrighted media or production accounts. Follow [CONTRIBUTING.md](../CONTRIBUTING.md), [SECURITY.md](../SECURITY.md) and the project's legal boundaries.
