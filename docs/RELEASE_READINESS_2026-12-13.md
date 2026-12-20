# Release readiness snapshot — 2026-12-13 (updated)

This snapshot records GitHub automation evidence checked on 2026-12-13. It is not a v1.0 release approval.

## Repository state

- Repository: `khemraj73-coder/KRB-DOWNLOADER`
- Default branch: `main`
- Release gate issue: [#1 — Windows, browser, security and legal verification](https://github.com/khemraj73-coder/KRB-DOWNLOADER/issues/1)
- Security workflow: [Security audit](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/workflows/security.yml)
- CI run 560: [completed successfully](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49027999494) on commit `0def97462c613aaf9612923d13ecf472d8c592d0`.
- Security run 2: [completed successfully](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49028003282) on commit `dae939a34e9e818a5e32c6b0d921a8f25666d59c`.
- CI run 561: [completed successfully](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49028003444) on commit `dae939a34e9e818a5e32c6b0d921a8f25666d59c` (all five jobs, including the Windows build).
- CI run 563: [completed successfully](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49028334713) on commit `6051ea72e46c4bac0233e170fa20ef687660f13f`; Security audit run 4 also [completed successfully](https://github.com/khemraj73-coder/KRB-DOWNLOADER/actions/runs/49028334724) on the same commit.
- No v1.0 release or tag is authorized by this snapshot.

## What automation currently proves

CI run 560 completed all five jobs successfully: Python 3.12, 3.13, 3.14, 3.15 and Windows build. The workflow includes pytest, Ruff, dependency-notice checks, documentation checks, Windows executable packaging, Inno Setup installer compilation and SHA-256 manifest generation.

Security run 2 completed successfully. CodeQL security-extended analysis and `pip-audit` of installed direct and transitive Python dependencies both passed for the commit scanned.

Automated browser-extension tests verify Manifest V3 and a limited permission set (contextMenus, storage and loopback-only host permission), and assert that the extension does not use tabs or webRequest page interception. These are static/unit checks, not browser interoperability certification.

A successful dependency audit only reports known advisories detectable by the audit database at scan time. A successful CodeQL run is not an independent penetration test or proof of vulnerability-free software. Findings still require human triage.

## Required human release gates

The following remain open and must not be marked complete based on CI alone:

1. Windows 10 and Windows 11 clean-VM installation, launch, local fixture download, pause/resume/cancel, restart, upgrade and uninstall.
2. Nepali/English/Hindi rendering, Devanagari glyphs, HiDPI scaling, keyboard navigation and accessibility review.
3. Queue recovery, schedule, speed limit, portable mode, data retention and no-auto-execution checks on Windows.
4. Chrome, Edge and Firefox extension pairing, permission review, wrong-token/origin rejection and user-selected link handoff.
5. Independent FTP/FTPS interoperability and FTPS certificate/data-channel verification.
6. Rights-cleared finite HLS interoperability test; confirm unsupported/encrypted media is refused.
7. Human security/privacy review, including secrets and signed-URL persistence, installer behavior and loopback authentication.
8. Complete direct/transitive dependency and bundled-asset licence review, trademark clearance, privacy/legal review and maintainer sign-off.
9. Verify the installer file SHA-256 against the included `SHA256SUMS.txt`; inspect package contents, locales, themes and TLS certificates.
10. Capture genuine screenshots from manually tested Windows builds and complete the release checklist with evidence.

See [Manual QA Guide](MANUAL_QA_GUIDE.md), [Release Checklist](RELEASE_CHECKLIST.md), and [Security & Legal Review](SECURITY_LEGAL_REVIEW.md).

## Release decision

**Status: PRE-RELEASE — NOT APPROVED FOR v1.0 DISTRIBUTION.**

Do not create a v1.0 tag or publish the installer until every required gate has evidence, critical findings are resolved or formally accepted, and the maintainer signs off on the exact release commit. No manual test, independent security approval, legal opinion or trademark clearance is claimed by this snapshot.
