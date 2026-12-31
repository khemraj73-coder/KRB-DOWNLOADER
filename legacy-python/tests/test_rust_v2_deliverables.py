# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Verify integrity and safety invariants of Rust 2.x audit deliverables."""
from __future__ import annotations

import hashlib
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
    assert not data["licenses"].get("clarify"), "deny.toml must not carry unverified license-file clarify hashes"
    denied_crates = {entry["name"] for entry in data["bans"]["deny"]}
    assert {"openssl", "openssl-sys", "native-tls", "aws-lc-sys"}.issubset(denied_crates)
    assert {"MIT", "Apache-2.0", "Unlicense", "0BSD", "OFL-1.1"}.issubset(allowed)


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


def test_milestones_0_to_4_patches_and_verified_ofl_font_present() -> None:
    expected_patches = [
        "01-harden-rust-workflows.patch",
        "02-fix-security-and-parity-gaps.patch",
        "03-milestone1-engine-and-parity.patch",
        "04-milestone2-protocols-and-media.patch",
        "05-milestone3-power-tools-ux-reliability.patch",
        "06-integration-bins-benchmarks-and-fuzz.patch",
        "07-compile-security-msrv-and-parity-fixes.patch",
        "08-rust-ci-verification-and-benchmark-gate.patch",
        "09-sync-workflows-and-rust-ci-hardening.patch",
    ]
    for name in expected_patches:
        patch_file = PATCH_DIR / name
        assert patch_file.is_file(), f"Missing prepared patch: {name}"
        assert patch_file.stat().st_size > 1000

    font_ttf = PATCH_DIR / "fonts/NotoSansDevanagari-Regular.ttf"
    font_ofl = PATCH_DIR / "fonts/OFL.txt"
    assert font_ttf.is_file()
    assert font_ofl.is_file()
    raw_font = font_ttf.read_bytes()
    assert len(raw_font) == 219_212
    assert raw_font[:4] == b"\x00\x01\x00\x00"
    assert (
        hashlib.sha256(raw_font).hexdigest()
        == "385e78e6359a9d88a0f243d53b1209d7548361ba2194e2b9ec779bcaa7e8949d"
    )
    assert "SIL OPEN FONT LICENSE" in font_ofl.read_text(encoding="utf-8")


def test_m1_m2_cargo_additions_valid_and_copyleft_free() -> None:
    text = (PATCH_DIR / "cargo-additions-m1-m2.toml").read_text(encoding="utf-8")
    cleaned = "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("#"))
    parsed = tomllib.loads(cleaned)
    deps = parsed["dependencies"]
    all_dep_names = set(deps)
    assert {
        "egui",
        "ed25519-dalek",
        "rustybuzz",
        "russh",
        "russh-sftp",
        "quick-xml",
        "keyring",
        "rustls",
        "webpki-roots",
    }.issubset(all_dep_names)
    assert "openssl" not in all_dep_names
    assert "openssl-sys" not in all_dep_names
    assert "libtorrent-sys" not in all_dep_names
    assert "proptest" not in all_dep_names


def test_milestones_1_to_3_preserve_security_and_legal_boundaries() -> None:
    p03 = (PATCH_DIR / "03-milestone1-engine-and-parity.patch").read_text(encoding="utf-8", errors="ignore")
    p04 = (PATCH_DIR / "04-milestone2-protocols-and-media.patch").read_text(encoding="utf-8", errors="ignore")
    p05 = (PATCH_DIR / "05-milestone3-power-tools-ux-reliability.patch").read_text(encoding="utf-8", errors="ignore")
    p07 = (PATCH_DIR / "07-compile-security-msrv-and-parity-fixes.patch").read_text(encoding="utf-8", errors="ignore")
    assert "127.0.0.1" in p03 and "constant_time_eq" in p03
    assert "NotoSansDevanagari-Regular.ttf" in p03
    assert "ContentProtection" in p04 and "cenc:" in p04 and "russh_sftp" in p04
    assert "confirmed_by_user" in p05 and "strip_secrets_from_json" in p05
    assert "verify_strict" in p07 and "BCryptGenRandom" in p07
    for content in (p03, p04, p05, p07):
        assert "librqbit" not in content
        assert "libtorrent" not in content


def test_apply_all_script_refuses_non_rust_branch_and_lists_all_nine_patches(tmp_path: Path) -> None:
    script = PATCH_DIR / "apply_all_on_rust_branch.sh"
    assert script.is_file()
    script_text = script.read_text(encoding="utf-8")
    for idx in range(1, 10):
        assert f"0{idx}-" in script_text
    git_bin = shutil.which("git")
    bash_bin = shutil.which("bash")
    assert git_bin is not None
    assert bash_bin is not None
    repo = tmp_path / "other-repo-all"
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


def test_patch_08_and_execution_runbook_present_and_safe() -> None:
    p08 = (PATCH_DIR / "08-rust-ci-verification-and-benchmark-gate.patch").read_text(encoding="utf-8")
    assert "rust-verify.yml" in p08
    assert "bootstrap_lockfile_and_fmt" in p08
    assert "compare_benchmarks.py" in p08
    assert "git push" not in p08
    runbook = (ROOT / "docs/RUST_V2_EXECUTION_RUNBOOK.md").read_text(encoding="utf-8")
    assert "UNVERIFIED" in runbook or "NOT MEASURED" in runbook
    assert "cargo generate-lockfile" in runbook
    assert "compare_benchmarks.py" in runbook


def test_patch_09_fixes_rust_yml_linux_headers_and_syncs_hardened_workflows() -> None:
    p09 = (PATCH_DIR / "09-sync-workflows-and-rust-ci-hardening.patch").read_text(encoding="utf-8")
    assert ".github/workflows/rust.yml" in p09
    for pkg in ("libx11-dev", "libxcursor-dev", "libxrandr-dev", "libxi-dev", "libgl1-mesa-dev"):
        assert pkg in p09
    assert "HTTP_PROXY:" in p09
    for wf in (".github/workflows/ci.yml", ".github/workflows/release.yml", ".github/workflows/security.yml"):
        assert wf in p09


def test_pr_and_issue_templates_include_verification_and_privacy_guidance() -> None:
    pr_tpl = (ROOT / ".github/PULL_REQUEST_TEMPLATE.md").read_text(encoding="utf-8")
    assert "check_workflows.py" in pr_tpl
    assert "check_parity_matrix.py" in pr_tpl
    assert "verify_local_protocols.py" in pr_tpl
    bug_tpl = (ROOT / ".github/ISSUE_TEMPLATE/bug_report.yml").read_text(encoding="utf-8")
    assert "signed URLs" in bug_tpl
    assert "privacy" in bug_tpl.lower()
    feat_tpl = (ROOT / ".github/ISSUE_TEMPLATE/feature_request.yml").read_text(encoding="utf-8")
    assert "licence" in feat_tpl.lower() or "license" in feat_tpl.lower()
