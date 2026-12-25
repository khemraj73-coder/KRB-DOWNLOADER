# v1.0 release checklist

Do not publish a v1.0 tag or announce Windows distribution until every required item is checked by a maintainer.

## Automated gates
- [x] GitHub Actions Node.js 24-compatible action versions and Inno Setup x64-compatible architecture identifier are configured; latest-head CI validation is tracked below.
- [x] CI run 560 passed on commit `0def974` across Python 3.12–3.15 and the Windows build job, including pytest, Ruff, dependency-notice and documentation checks, executable build, Inno Setup installer compilation and checksum generation.
- [x] Security audit run 2 passed on commit `dae939a`: CodeQL security-extended analysis and `pip-audit` dependency vulnerability audit both succeeded.
- [x] CI run 561 for commit `dae939a` completed successfully (all five jobs, including the Windows build).
- [x] CI run 563 and Security audit run 4 both completed successfully on commit `6051ea7`.
- [x] `v0.2.0` release commit `5796224` passed CI run `50582861738` (Python 3.12–3.15 and Windows build), Security audit run `50582861698` and scheduled Security audit run `50795359082`, and published release assets `KRB-DOWNLOADER-Setup.exe` and `SHA256SUMS.txt` on `2026-12-20`.
- [x] CI, release and security workflows are SHA-pinned with least-privilege permissions, job timeouts, headless zero-dependency install checks, Ruff Bandit security rules (`S`), dependency/licence inventory generation (`scripts/audit_dependencies.py`), workflow policy checks (`scripts/check_workflows.py`) and `.github/dependabot.yml`; verified green on GitHub Actions commit `9ae41dc` (CI `51527666085` / `51527676078` and Security audit `51527666033` / `51527676084`, see [RUST_AND_CI_AUDIT_2026-12-24.md](RUST_AND_CI_AUDIT_2026-12-24.md)) and commit `08a1ed6` (CI `51618728398` / `51618735588` and Security audit `51618728399` / `51618735598`, PR #3 `MERGEABLE` / `CLEAN`).
- [x] Browser extension permission-scope tests, `node --check` JavaScript syntax validation, live local `127.0.0.1` loopback contract verification (`scripts/verify_python_migration_compat.py`), local HTTP/HLS/FTP/FTPS/privacy suite (`scripts/verify_local_protocols.py`), automated Python-to-Rust parity matrix check (`scripts/check_parity_matrix.py`, `docs/RUST_PARITY_MATRIX.md`), and deterministic release-evidence collector (`scripts/collect_release_evidence.py`) are included in the automated pytest and CI suites; real browser pairing, external independent servers, Windows VMs, and qualified legal/trademark review remain manual gates.
- [ ] Review CodeQL findings and retain reviewer disposition; a successful workflow is not a substitute for triage or independent penetration testing.
- [ ] Verify the published installer SHA-256 against `SHA256SUMS.txt` and confirm accurate version metadata. CI/release workflows now generate this checksum file automatically.
- [ ] Package inspection confirms required locales, themes, CustomTkinter resources and TLS certificates are bundled.
- [ ] No prohibited dependency or unlicensed bundled asset is present.

## Windows manual QA
See [Manual QA Guide](MANUAL_QA_GUIDE.md) for the full test procedure and evidence record.
- [ ] Clean Windows 10 VM: install, launch, add/download a rights-cleared local test file, close and relaunch.
- [ ] Clean Windows 11 VM: same smoke test.
- [ ] Verify Nepali/English/Hindi text, Devanagari rendering, HiDPI and dark/light themes.
- [ ] Verify pause, resume, cancel, queue recovery, schedule gate, global speed limit and history.
- [ ] Verify normal per-user data path and portable.flag data path.
- [ ] Verify upgrade from previous version, uninstall and user-data retention/removal behavior.
- [ ] Confirm no downloaded file is executed automatically.

## Protocol and browser review
- [ ] Independent FTP and FTPS interoperability review; verify certificate validation and protected data channel.
- [ ] Rights-cleared finite HLS sample; verify unsupported/encrypted features are refused.
- [ ] Chrome and Edge extension pairing and user-selected context-menu action.
- [ ] Firefox temporary extension pairing; permanent distribution is not claimed without Mozilla signing.
- [ ] Verify loopback listener, exact origin, Host validation, token lifecycle and extension permissions.

## Security, privacy and legal
- [ ] Review redirects, proxy/header handling, URL/path safety, state recovery and cancellation cleanup.
- [ ] Verify no query-signed URLs, credentials, cookies, Authorization values or proxy secrets persist in history/state/settings.
- [ ] Review direct/transitive dependency and asset licences; update THIRD_PARTY_NOTICES.md.
- [ ] Trademark search/clearance for “KRB DOWNLOADER”.
- [ ] Review privacy statement, disclaimers, support contact and distribution jurisdictions.
- [ ] No critical security, correctness, data-loss or accessibility blocker remains.

## Release metadata and community
- [ ] Update CHANGELOG.md and release notes.
- [ ] Verify README/README.ne.md install, upgrade, uninstall and portable-mode instructions.
- [ ] Confirm issue templates, contributing guide and code of conduct.
- [ ] Capture original screenshots from a manually tested release build.
- [ ] Tag only the reviewed commit; publish checksums and rollback instructions.

## Sign-off
Generate an auditable local evidence packet (including installer SHA-256 verification against `SHA256SUMS.txt` and all unchecked manual/legal sign-off gates) with:

```bash
python scripts/collect_release_evidence.py --run-gates --installer Output/KRB-DOWNLOADER-Setup.exe --checksums Output/SHA256SUMS.txt --out-json release-evidence.json --out-md release-evidence.md
```

- Maintainer: Khemraj Bhattarai
- Release version:
- Release commit:
- Date:
- Unresolved risks accepted (if any):
