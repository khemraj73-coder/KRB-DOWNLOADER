# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic tests for scripts/verify_local_protocols.py."""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/verify_local_protocols.py"

sys.path.insert(0, str(ROOT / "scripts"))
import verify_local_protocols as vlp  # noqa: E402


def test_local_protocol_security_and_privacy_suite_passes_all_checks() -> None:
    report = vlp.run_local_protocol_suite()
    assert report["overall_status"] == "PASSED"
    assert len(report["checks"]) >= 13
    for item in report["checks"]:
        assert item["status"] == "PASSED", f"Check failed: {item}"
    assert "open external release gates" in report["external_manual_gates_note"]


def test_local_protocol_cli_json_output_succeeds() -> None:
    proc = subprocess.run(  # noqa: S603
        [sys.executable, str(SCRIPT), "--json"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr + proc.stdout
    data = json.loads(proc.stdout)
    assert data["overall_status"] == "PASSED"
