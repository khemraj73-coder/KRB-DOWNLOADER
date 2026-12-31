# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic local tests for CI workflows, dependency notices and supply-chain checks."""
from __future__ import annotations

import ast
import importlib
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS_DIR = ROOT / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import audit_dependencies  # noqa: E402
import check_licenses  # noqa: E402
import check_workflows  # noqa: E402


def test_repository_licence_notices_pass():
    assert check_licenses.check_notices() == []


def test_licence_notices_detects_missing_dependency_and_forbidden_gpl():
    project = 'dev = ["examplepkg>=1.0"]\n'
    notices = (
        "| Component | Licence | Source | Purpose |\n"
        "|---|---|---|---|\n"
        "| Python | PSF | https://example.test | runtime |\n"
        "| BadLib | GPL-3.0 | https://example.test | forbidden |\n"
    )
    errors = check_licenses.check_notices(project, notices)
    assert any("examplepkg>=1.0" in err for err in errors)
    assert any("Prohibited copyleft" in err and "GPL-3.0" in err for err in errors)


def test_repository_workflows_and_dependabot_pass():
    assert check_workflows.check_workflows() == []


def test_workflow_validator_rejects_unpinned_and_deprecated_actions(tmp_path):
    workflow = tmp_path / "bad.yml"
    workflow.write_text(
        "name: Bad\n"
        "on: push\n"
        "jobs:\n"
        "  test:\n"
        "    runs-on: ubuntu-latest\n"
        "    steps:\n"
        "      - uses: actions/checkout@v4\n",
        encoding="utf-8",
    )
    errors = check_workflows.validate_workflow_file(workflow, workflow.read_text(encoding="utf-8"))
    assert any("permissions" in err for err in errors)
    assert any("timeout-minutes" in err for err in errors)
    assert any("deprecated Node.js 20" in err for err in errors)
    assert any("pinned to a 40-char commit SHA" in err for err in errors)


def test_dependency_licence_classifier_enforces_no_gpl_bundles():
    assert audit_dependencies.classify_package("CustomTkinter") == "runtime-gui"
    assert audit_dependencies.classify_package("cx-Freeze") == "build"
    assert audit_dependencies.classify_package("pip-audit") == "ci-audit"
    assert audit_dependencies.classify_package("krb-downloader") == "project"

    assert audit_dependencies.is_forbidden_bundled_licence("GPL-3.0-or-later", "runtime-gui") is True
    assert audit_dependencies.is_forbidden_bundled_licence("LGPL-2.1", "build") is True
    assert audit_dependencies.is_forbidden_bundled_licence("AGPL-3.0", "transitive") is True
    assert audit_dependencies.is_forbidden_bundled_licence("MIT", "runtime-gui") is False
    assert audit_dependencies.is_forbidden_bundled_licence("Apache-2.0 OR BSD-2-Clause", "runtime-gui") is False
    assert audit_dependencies.is_forbidden_bundled_licence("GPL-3.0-or-later", "build-linux-only") is False
    assert audit_dependencies.is_forbidden_bundled_licence("LGPL-2.1-or-later", "build-windows-only") is False
    assert audit_dependencies.is_forbidden_bundled_licence("LGPL-2.1-or-later", "build") is True
    assert audit_dependencies.is_forbidden_bundled_licence("LGPL-2.1-or-later", "runtime-gui") is True
    assert audit_dependencies.is_forbidden_bundled_licence("MPL-2.0", "ci-audit") is False


def test_dependency_inventory_collects_clean_summary(tmp_path):
    out = tmp_path / "inventory.json"
    exit_code = audit_dependencies.main(["--strict-licenses", "--output", str(out)])
    assert exit_code == 0
    payload = json.loads(out.read_text(encoding="utf-8"))
    assert payload["package_count"] >= 1
    assert payload["forbidden_bundled_licences"] == []
    names = [audit_dependencies._normalise_name(pkg["name"]) for pkg in payload["packages"]]
    assert names == sorted(names)


def test_headless_modules_do_not_import_customtkinter_or_tkinter():
    src_path = str(ROOT / "src")
    code = (
        f"import sys; sys.path.insert(0, {src_path!r}); "
        "import krb_downloader.cli, krb_downloader.engine.downloader, "
        "krb_downloader.engine.manager, krb_downloader.engine.queue, "
        "krb_downloader.engine.storage, krb_downloader.protocols.ftp, "
        "krb_downloader.protocols.hls, krb_downloader.integrations.loopback, "
        "krb_downloader.ui.links; "
        "assert 'customtkinter' not in sys.modules; "
        "assert 'tkinter' not in sys.modules"
    )
    env = {**os.environ, "PYTHONPATH": src_path}
    completed = subprocess.run(  # noqa: S603 - fixed interpreter and literal flags
        [sys.executable, "-S", "-c", code],
        env=env,
        check=False,
        capture_output=True,
        text=True,
    )
    assert completed.returncode == 0, completed.stderr


def test_cli_version_matches_meta():
    from krb_downloader._meta import __version__

    env = {**os.environ, "PYTHONPATH": str(ROOT / "src")}
    completed = subprocess.run(  # noqa: S603 - fixed interpreter and literal flags
        [sys.executable, "-m", "krb_downloader", "--version"],
        env=env,
        check=False,
        capture_output=True,
        text=True,
    )
    assert completed.returncode == 0, completed.stderr
    assert __version__ in completed.stdout


def test_freeze_script_declares_required_bundled_packages_and_assets():
    source = (ROOT / "freeze.py").read_text(encoding="utf-8")
    tree = ast.parse(source)
    found_packages: set[str] = set()
    include_files_text = ""
    for node in ast.walk(tree):
        if isinstance(node, ast.keyword) and node.arg == "options":
            include_files_text = ast.unparse(node.value)
    for pkg in ("krb_downloader", "customtkinter", "darkdetect", "packaging"):
        assert f"'{pkg}'" in include_files_text or f'"{pkg}"' in include_files_text
        found_packages.add(pkg)
    assert found_packages == {"krb_downloader", "customtkinter", "darkdetect", "packaging"}
    assert "locales" in include_files_text
    assert "themes" in include_files_text
    assert importlib.import_module("krb_downloader._meta").__version__ == "0.5.0"
