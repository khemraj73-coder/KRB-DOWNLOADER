# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Tests for scripts/verify_python_migration_compat.py."""
from __future__ import annotations

from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/verify_python_migration_compat.py"

sys.path.insert(0, str(ROOT / "scripts"))
import verify_python_migration_compat as vmc  # noqa: E402


def test_real_python_fixture_generation_and_rust_patch_schema_coverage(tmp_path: Path) -> None:
    fixture = vmc.generate_real_python_fixture(tmp_path / "pydata")
    assert Path(fixture["settings_path"]).is_file()
    assert Path(fixture["history_path"]).is_file()
    assert fixture["sqlite_user_version"] == 2
    assert "category" in fixture["sqlite_downloads_columns"]
    assert "completed_at" in fixture["sqlite_downloads_columns"]
    assert vmc.verify_rust_migration_patch_covers_python_schema(ROOT) == []


def test_live_loopback_contract_and_extension_js_syntax() -> None:
    assert vmc.verify_live_loopback_extension_contract() == []
    status, errors = vmc.verify_browser_extension_js_syntax(ROOT)
    assert status in {"PASSED", "UNAVAILABLE"}
    assert errors == []


def test_cli_script_exits_zero() -> None:
    proc = subprocess.run(  # noqa: S603
        [sys.executable, str(SCRIPT)],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr + proc.stdout
