# Security, privacy and legal review — release gate

**Status: OPEN — no independent security audit or legal opinion is claimed.**

This document separates automated evidence from maintainer and qualified-reviewer decisions. A passing scanner is not a penetration test, legal opinion, trademark clearance or guarantee that the software is vulnerability-free.

## Automated checks configured

- Repository CI runs pytest, Ruff, dependency-notice checks and documentation checks on Python 3.12–3.15 and a Windows build runner.
- The Windows job compiles the executable and installer and generates an installer SHA-256 manifest.
- `.github/workflows/security.yml` runs CodeQL security-extended analysis and `pip-audit` against installed direct and transitive Python dependencies on pushes, pull requests, manual dispatch and a weekly schedule.
- Browser extension tests assert Manifest V3, the minimal `contextMenus`/`storage` permissions, loopback-only host permission and no tab/webRequest page interception.
- Existing tests cover redirect/header handling, FTP security, loopback origin/token controls, queue persistence and protocol input validation.
- Local automated protocol, FTPS TLS certificate rejection, HLS encrypted/DRM/live/master refusal, loopback browser-handoff security, and query/credential URL history-exclusion checks pass via `scripts/verify_local_protocols.py` and `scripts/verify_python_migration_compat.py` (strictly local `127.0.0.1` fixtures; does not replace independent external server testing or manual browser/Windows review).

## Review scope and required evidence

### Application security and privacy
- [ ] Review CodeQL alerts and resolve or document each finding.
- [ ] Review pip-audit output; upgrade, mitigate or explicitly document every advisory.
- [ ] Review HTTP redirects, proxy handling, URL parsing, filename/path safety, symlink/hard-link handling, cancellation cleanup and state recovery.
- [ ] Verify credentials, cookies, Authorization values, proxy secrets and query-signed URLs are not persisted in history, settings, logs, crash reports or resume state.
- [ ] Verify loopback listener binds only to 127.0.0.1, rejects hostile Host/Origin/token values and closes cleanly.
- [ ] Verify extension permissions and pairing flow in actual Chrome, Edge and Firefox installations.
- [ ] Review installer behavior, update path, uninstaller behavior and downloaded-file non-execution on clean Windows 10/11 VMs.
- [ ] Record reviewer, date, exact commit, evidence and disposition of each finding.

### Dependency and asset licensing
- [ ] Generate a complete installed/bundled dependency inventory, including transitive packages and cx_Freeze-bundled modules.
- [ ] Verify each package version and licence against its authoritative upstream licence text.
- [ ] Inspect every bundled font, icon, image, theme asset and other non-code resource; record provenance and licence.
- [ ] Update `THIRD_PARTY_NOTICES.md` with complete and accurate notices.
- [ ] Have a human reviewer verify the final installer payload, not only pyproject declarations.

### Legal, privacy and brand
- [ ] Review the MIT licence, copyright notices, disclaimers and attribution obligations.
- [ ] Review README and in-app statements for accurate claims about privacy, supported protocols, browser behavior and security.
- [ ] Publish a privacy notice that accurately describes local storage, clipboard opt-in, browser handoff, network requests and support contact.
- [ ] Review applicable distribution jurisdictions, consumer/warranty disclaimers and support obligations with a qualified legal reviewer.
- [ ] Search relevant trademark registers and assess clearance for “KRB DOWNLOADER”; repository ownership or an available domain is not trademark clearance.
- [ ] Confirm all sample media and test fixtures are original, public-domain or otherwise rights-cleared.

## Release decision

No legal clearance, independent security approval, trademark clearance or manual Windows/browser certification is recorded by this file. Keep v1.0 publication blocked until the checkboxes above have evidence, critical findings are resolved, and the maintainer signs the release checklist.
