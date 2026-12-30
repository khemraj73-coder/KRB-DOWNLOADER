# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic tests for scripts/collect_release_evidence.py."""
from __future__ import annotations

import hashlib
import importlib
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/collect_release_evidence.py"

sys.path.insert(0, str(ROOT / "scripts"))
import collect_release_evidence as collector  # noqa: E402


def test_parse_sha256sums_supports_standard_and_binary_marker_lines() -> None:
    a = "a" * 64
    b = "B" * 64
    text = (
        "# release checksums\n"
        f"{a}  KRB-DOWNLOADER-Setup.exe\n"
        f"{b} *./KRB-DOWNLOADER-windows.zip\n"
        "not-a-valid-line\n"
    )
    parsed = collector.parse_sha256sums(text)
    assert parsed == {
        "KRB-DOWNLOADER-Setup.exe": a,
        "KRB-DOWNLOADER-windows.zip": b.lower(),
    }


def test_verify_installer_checksum_matches_and_detects_tampering(tmp_path: Path) -> None:
    installer = tmp_path / "KRB-DOWNLOADER-Setup.exe"
    payload = b"MZ-fake-installer-payload-for-unit-test"
    installer.write_bytes(payload)
    digest = hashlib.sha256(payload).hexdigest()

    sums = tmp_path / "SHA256SUMS.txt"
    sums.write_text(f"{digest}  KRB-DOWNLOADER-Setup.exe\n", encoding="utf-8")

    ok = collector.verify_installer_checksum(installer, sums)
    assert ok["status"] == "VERIFIED_MATCH"
    assert ok["computed_sha256"] == digest
    assert ok["expected_sha256"] == digest
    assert ok["size_bytes"] == len(payload)

    installer.write_bytes(payload + b"-tampered")
    bad = collector.verify_installer_checksum(installer, sums)
    assert bad["status"] == "MISMATCH"
    assert bad["computed_sha256"] != bad["expected_sha256"]


def test_release_evidence_keeps_manual_legal_and_rust_gates_honestly_pending(tmp_path: Path) -> None:
    gates_json = tmp_path / "gates.json"
    gates_json.write_text(
        json.dumps(
            {
                "gates": [
                    {"name": "check_docs", "status": "PASSED", "returncode": 0, "duration_s": 0.01, "summary": "ok"},
                    {"name": "check_licenses", "status": "PASSED", "returncode": 0, "duration_s": 0.01, "summary": "ok"},
                ]
            }
        ),
        encoding="utf-8",
    )
    installer = tmp_path / "KRB-DOWNLOADER-Setup.exe"
    installer.write_bytes(b"installer-bytes")
    digest = hashlib.sha256(b"installer-bytes").hexdigest()
    sums = tmp_path / "SHA256SUMS.txt"
    sums.write_text(f"{digest}  KRB-DOWNLOADER-Setup.exe\n", encoding="utf-8")

    report = collector.collect_release_evidence(
        repo_root=ROOT,
        installer_path=installer,
        checksums_path=sums,
        run_gates=False,
        gates_json_path=gates_json,
    )
    assert report["metadata"]["app_version"] == importlib.import_module("krb_downloader._meta").__version__
    assert report["installer_verification"]["status"] == "VERIFIED_MATCH"
    assert report["summary"]["automated_all_passed"] is True
    assert report["summary"]["installer_checksum_verified"] is True
    assert report["summary"]["manual_and_legal_all_approved"] is False
    assert report["summary"]["release_ready"] is False

    by_id = {g["id"]: g["status"] for g in report["manual_and_external_gates"]}
    assert by_id["windows_10_clean_vm_qa"] == "PENDING_MANUAL"
    assert by_id["windows_11_clean_vm_qa"] == "PENDING_MANUAL"
    assert by_id["rust_2x_compile_audit_and_benchmarks"] == "UNVERIFIED / NOT MEASURED"
    assert by_id["trademark_clearance_krb_downloader"] == "PENDING_LEGAL"
    assert by_id["qualified_legal_and_privacy_review"] == "PENDING_LEGAL"

    md = collector.render_markdown_evidence(report)
    assert "- [ ] `windows_10_clean_vm_qa`" in md
    assert "- [ ] `rust_2x_compile_audit_and_benchmarks`" in md
    assert "Release ready:** `NO" in md


def test_cli_release_evidence_emits_files_rejects_mismatch_and_never_leaks_secrets(
    tmp_path: Path,
) -> None:
    out_json = tmp_path / "evidence.json"
    out_md = tmp_path / "evidence.md"
    env = dict(**__import__("os").environ, KRB_TEST_SECRET_TOKEN="super-secret-value-12345")
    proc = subprocess.run(  # noqa: S603
        [sys.executable, str(SCRIPT), "--out-json", str(out_json), "--out-md", str(out_md)],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    raw_json = out_json.read_text(encoding="utf-8")
    raw_md = out_md.read_text(encoding="utf-8")
    assert "super-secret-value-12345" not in raw_json
    assert "super-secret-value-12345" not in raw_md
    parsed = json.loads(raw_json)
    assert parsed["summary"]["release_ready"] is False

    bad_installer = tmp_path / "KRB-DOWNLOADER-Setup.exe"
    bad_installer.write_bytes(b"corrupt")
    bad_sums = tmp_path / "SHA256SUMS.txt"
    bad_sums.write_text(f"{'0' * 64}  KRB-DOWNLOADER-Setup.exe\n", encoding="utf-8")
    bad_proc = subprocess.run(  # noqa: S603
        [sys.executable, str(SCRIPT), "--installer", str(bad_installer), "--checksums", str(bad_sums)],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    assert bad_proc.returncode == 1
    assert "MISMATCH" in bad_proc.stdout
