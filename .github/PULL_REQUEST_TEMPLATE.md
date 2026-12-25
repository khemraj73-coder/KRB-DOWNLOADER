## Summary

## Phase / issue

## Tests
- [ ] `pytest`
- [ ] `ruff check .`
- [ ] `python scripts/check_licenses.py`
- [ ] `python scripts/check_workflows.py --workflows-dir .github/workflows`
- [ ] `python scripts/check_docs.py`
- [ ] `python scripts/check_parity_matrix.py`
- [ ] `python scripts/verify_local_protocols.py`
- [ ] Confirm `src/krb_downloader/` runtime logic is untouched unless explicitly scoped (Python `main` remains the stable app and rollback path)

## Compliance
- [ ] No site extraction, DRM bypass or copyrighted test links
- [ ] New dependencies/assets have approved licences and notices
- [ ] No telemetry or plaintext credentials
