# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
import json
from pathlib import Path


EXTENSION_DIR = Path(__file__).parents[1] / "browser-extension"


def test_chromium_extension_uses_minimal_permissions():
    manifest = json.loads((EXTENSION_DIR / "manifest.json").read_text(encoding="utf-8"))
    assert manifest["manifest_version"] == 3
    assert set(manifest["permissions"]) == {"contextMenus", "storage"}
    assert manifest["host_permissions"] == ["http://127.0.0.1:8765/*"]
    assert manifest["background"]["service_worker"] == "background.js"


def test_firefox_manifest_uses_only_user_selected_link_permissions():
    manifest = json.loads(
        (EXTENSION_DIR / "manifest.firefox.json").read_text(encoding="utf-8")
    )
    assert manifest["manifest_version"] == 3
    assert set(manifest["permissions"]) == {"contextMenus", "storage"}
    assert manifest["host_permissions"] == ["http://127.0.0.1:8765/*"]
    assert manifest["background"]["scripts"] == ["background.js"]


def test_extension_does_not_scan_or_intercept_web_pages():
    source = (EXTENSION_DIR / "background.js").read_text(encoding="utf-8")
    assert "contexts: [\"link\"]" in source
    assert "tabs" not in source
    assert "webRequest" not in source
