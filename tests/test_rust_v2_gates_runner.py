# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic tests for scripts/run_rust_v2_gates.py."""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/run_rust_v2_gates.py"

sys.path.insert(0, str(ROOT / "scripts"))
import run_rust_v2_gates as runner  # noqa: E402


def test_parse_rustc_version() -> None:
    assert runner.parse_rustc_version("rustc 1.85.1 (4eb161250 2025-03-18)") == (1, 85, 1)
    assert runner.parse_rustc_version("rustc 1.86.0-nightly") == (1, 86, 0)
    assert runner.parse_rustc_version("not a compiler") is None


def test_dry_run_is_honest_and_marks_unexecuted_rust_gates_not_measured(tmp_path: Path) -> None:
    out_json = tmp_path / "report.json"
    out_md = tmp_path / "report.md"
    proc = subprocess.run(  # noqa: S603
        [
            sys.executable,
            str(SCRIPT),
            "--dry-run",
            "--out-json",
            str(out_json),
            "--out-md",
            str(out_md),
        ],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    data = json.loads(out_json.read_text(encoding="utf-8"))
    assert data["overall_status"] in {"INCOMPLETE_UNVERIFIED", "FAILED"}
    by_name = {g["name"]: g for g in data["gates"]}
    assert "cargo_clippy_deny_warnings" in by_name
    assert "cargo_test_all_targets" in by_name
    assert "cargo_audit" in by_name
    assert "cargo_deny" in by_name
    assert "same_machine_benchmarks" in by_name
    assert "windows_installer_check" in by_name
    assert data["overall_status"] != "ALL_GATES_PASSED"
    md = out_md.read_text(encoding="utf-8")
    assert "NOT MEASURED" in md or "SKIPPED" in md or "UNAVAILABLE" in md


def test_apply_patches_refuses_when_not_on_rust_v2_rewrite() -> None:
    report = runner.run_rust_v2_gates(
        repo_root=ROOT,
        dry_run=True,
        apply_patches=True,
    )
    by_name = {g["name"]: g for g in report["gates"]}
    if report["environment"]["branch"] != "rust-v2-rewrite":
        assert by_name["apply_patches_01_to_08"]["status"] == "FAILED"
        assert "rust-v2-rewrite" in by_name["apply_patches_01_to_08"]["summary"]
        assert report["overall_status"] == "FAILED"
