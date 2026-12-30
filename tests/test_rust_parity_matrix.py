# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic tests for scripts/check_parity_matrix.py and docs/RUST_PARITY_MATRIX.md."""
from __future__ import annotations

from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/check_parity_matrix.py"

sys.path.insert(0, str(ROOT / "scripts"))
import check_parity_matrix as cpm  # noqa: E402


def test_parity_matrix_covers_all_python_cli_settings_columns_locales_and_extension() -> None:
    errors = cpm.check_parity_matrix(ROOT, ROOT / "docs/RUST_PARITY_MATRIX.md")
    assert errors == []


def test_parity_checker_detects_missing_entries_in_incomplete_matrix(tmp_path: Path) -> None:
    bad = tmp_path / "BAD_MATRIX.md"
    bad.write_text("# Incomplete matrix\nNothing mapped here.\n", encoding="utf-8")
    errors = cpm.check_parity_matrix(ROOT, bad)
    assert len(errors) >= 5


def test_parity_checker_cli_exits_zero_on_repo() -> None:
    proc = subprocess.run(  # noqa: S603
        [sys.executable, str(SCRIPT)],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    assert "verified" in proc.stdout
