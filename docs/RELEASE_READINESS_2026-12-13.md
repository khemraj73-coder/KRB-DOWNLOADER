# Release readiness snapshot — 2026-12-13

This snapshot records verified GitHub automation evidence. It is not a v1.0 release approval.

## Repository state

- Repository: `khemraj73-coder/KRB-DOWNLOADER`
- Default branch: `main`
- Verified head commit: `07554c942437b89a2cc880b669f7da527195459d`
- Latest verified CI run: [Run 558](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49026568137)
- CI result: success; all five jobs completed successfully (Python 3.12, 3.13, 3.14, 3.15 and Windows build).
- Windows build: executable and Inno Setup installer compilation succeeded.
- Integrity output: CI generated `Output/SHA256SUMS.txt`.
- Artifact: `KRB-DOWNLOADER-Windows-CI`, 26,655,724 bytes; GitHub artifact digest `sha256:9f9f1bd5afc629b15a75ce4876cb546b5da9c907f944b2a8ce0b27450d0f12eb`; expires 2027-03-12.
- Pull requests: none open at the time of inspection.
- Published releases: none; no v1.0 tag/release was created.

## What the automation proves

The latest run passed the Python 3.12–3.15 test, lint, dependency-notice and documentation checks. The Windows job passed tests, lint, dependency-notice and documentation checks, built the Windows executable, compiled the Inno Setup installer, generated the installer checksum and uploaded the artifact.

This does not prove the installer has been manually installed or exercised on a clean Windows machine. The artifact archive digest is not the installer file's SHA-256; verify the installer against the included `SHA256SUMS.txt` after downloading and extracting it.

## Required human release gates

These remain open and must not be marked complete based on CI alone:

1. Windows 10 and Windows 11 clean-VM install, launch, download, upgrade and uninstall tests.
2. Nepali/English/Hindi rendering, Devanagari glyphs, HiDPI scaling, keyboard navigation and accessibility review.
3. Queue recovery, schedule, speed limit, portable mode and user-data retention checks on Windows.
4. Chrome, Edge and temporary Firefox extension pairing and permission review.
5. Independent FTP/FTPS interoperability and FTPS certificate/data-channel verification.
6. Rights-cleared finite HLS interoperability test; confirm unsupported/encrypted media is refused.
7. Human security/privacy review, including secrets and signed-URL persistence.
8. Direct/transitive dependency and bundled-asset licence review, trademark clearance, privacy/legal review and maintainer sign-off.
9. Verify the installer file SHA-256 against the included checksum manifest; confirm package contents, locales, themes and TLS certificates.
10. Capture genuine screenshots from the manually tested Windows build and complete the release checklist.

## Release decision

**Status: PRE-RELEASE — NOT APPROVED FOR v1.0 DISTRIBUTION.**

Do not create a v1.0 tag or publish the installer until every required gate in `docs/RELEASE_CHECKLIST.md` has evidence and the maintainer signs off. No manual test, legal review or security approval is claimed by this snapshot.
