# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""Verify integrity and safety invariants of Rust 2.x audit deliverables."""
from __future__ import annotations

import re
import shutil
import subprocess
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PATCH_DIR = ROOT / "docs/rust-v2-patches"


def test_cargo_deny_toml_valid_and_forbids_copyleft() -> None:
    data = tomllib.loads((PATCH_DIR / "cargo-deny.toml").read_text(encoding="utf-8"))
    allowed = set(data["licenses"]["allow"])
    forbidden_tokens = ("GPL", "AGPL", "LGPL")
    assert not any(
        token in lic for lic in allowed for token in forbidden_tokens
    ), f"Copyleft licence found in allow list: {allowed}"
    denied_crates = {entry["name"] for entry in data["bans"]["deny"]}
    assert {"openssl", "openssl-sys"}.issubset(denied_crates)


def test_rust_workflow_patch_pins_actions_to_sha_and_avoids_eol_actions() -> None:
    patch_text = (PATCH_DIR / "01-harden-rust-workflows.patch").read_text(encoding="utf-8")
    assert "rustsec/audit-check" not in patch_text
    assert "rustfmt-autofix.yml" in patch_text
    added_uses = [
        line.split("uses:", 1)[1].strip().split()[0]
        for line in patch_text.splitlines()
        if line.startswith("+") and "uses:" in line
    ]
    assert added_uses, "Expected SHA-pinned uses: lines in 01-harden-rust-workflows.patch"
    sha_ref = re.compile(r"^[^@]+@[0-9a-f]{40}$")
    for ref in added_uses:
        assert sha_ref.match(ref), f"Unpinned GitHub Action in Rust workflow patch: {ref}"


def test_apply_script_refuses_non_rust_branch(tmp_path: Path) -> None:
    script = PATCH_DIR / "apply_on_rust_branch.sh"
    assert script.is_file()
    git_bin = shutil.which("git")
    bash_bin = shutil.which("bash")
    assert git_bin is not None
    assert bash_bin is not None
    repo = tmp_path / "other-repo"
    repo.mkdir()
    subprocess.run([git_bin, "init", "-q", "-b", "main"], cwd=repo, check=True)  # noqa: S603
    subprocess.run([git_bin, "config", "user.name", "Test"], cwd=repo, check=True)  # noqa: S603
    subprocess.run([git_bin, "config", "user.email", "test@local"], cwd=repo, check=True)  # noqa: S603
    (repo / "README.md").write_text("test\n", encoding="utf-8")
    subprocess.run([git_bin, "add", "README.md"], cwd=repo, check=True)  # noqa: S603
    subprocess.run([git_bin, "commit", "-q", "-m", "init"], cwd=repo, check=True)  # noqa: S603

    proc = subprocess.run(  # noqa: S603
        [bash_bin, str(script), "--dry-run"],
        cwd=repo,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode != 0
    assert "Refusing to run on branch 'main'" in proc.stderr


def test_benchmarks_doc_marks_unmeasured_rust_results_honestly() -> None:
    text = (ROOT / "docs/BENCHMARKS.md").read_text(encoding="utf-8")
    assert "NOT MEASURED" in text
    assert "scripts/benchmark_baseline.py" in text
