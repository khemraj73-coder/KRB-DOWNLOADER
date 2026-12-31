# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Security and loopback-contract tests for the MV3 browser handoff extension."""
from __future__ import annotations

import json
from pathlib import Path
import shutil
import subprocess

import krb_downloader

ROOT = Path(__file__).resolve().parents[1]
EXT_DIR = ROOT / "browser-extension"


def test_mv3_manifests_use_minimal_loopback_only_permissions_and_match_version() -> None:
    for name in ("manifest.json", "manifest.firefox.json"):
        data = json.loads((EXT_DIR / name).read_text(encoding="utf-8"))
        assert data["manifest_version"] == 3
        assert data["version"] == krb_downloader.__version__
        assert data["permissions"] == ["contextMenus", "storage"]
        assert data["host_permissions"] == ["http://127.0.0.1:8765/*"]
        assert "<all_urls>" not in data["host_permissions"]
        assert "tabs" not in data["permissions"]
        assert "webRequest" not in data["permissions"]


def test_background_handoff_targets_loopback_only_and_rejects_credentialed_urls() -> None:
    bg = (EXT_DIR / "background.js").read_text(encoding="utf-8")
    assert 'fetch("http://127.0.0.1:8765/download"' in bg
    assert "`Bearer ${token}`" in bg
    assert '"Content-Type": "application/json"' in bg
    assert '["http:", "https:"].includes(url.protocol)' in bg
    assert "url.username || url.password" in bg
    assert "chrome.runtime.openOptionsPage()" in bg
    assert "console.warn(\"KRB DOWNLOADER desktop app is not reachable.\")" in bg


def test_options_page_displays_exact_origin_and_enforces_minimum_token_length() -> None:
    opts = (EXT_DIR / "options.js").read_text(encoding="utf-8")
    assert "new URL(chrome.runtime.getURL(\"\")).origin" in opts
    assert "token.length < 32" in opts
    assert "chrome.storage.local.set({ token })" in opts


def test_browser_extension_javascript_syntax_validates_when_node_available() -> None:
    node_bin = shutil.which("node")
    if not node_bin:
        return
    for js_file in ("background.js", "options.js"):
        proc = subprocess.run(  # noqa: S603
            [node_bin, "--check", str(EXT_DIR / js_file)],
            capture_output=True,
            text=True,
            check=False,
        )
        assert proc.returncode == 0, f"node --check failed on {js_file}: {proc.stderr}"
