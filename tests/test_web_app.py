# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Static and Node-based checks for the shared web/PWA app (no browser needed)."""
from __future__ import annotations

import json
import re
import shutil
import subprocess
from pathlib import Path

import pytest

from krb_downloader._meta import __version__

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / "web"


def test_web_version_matches_application() -> None:
    assert f'WEB_VERSION = "{__version__}"' in (WEB / "engine.js").read_text(encoding="utf-8")
    assert f'krb-web-{__version__}' in (WEB / "sw.js").read_text(encoding="utf-8")


def test_manifest_icons_exist_and_include_maskable() -> None:
    manifest = json.loads((WEB / "manifest.webmanifest").read_text(encoding="utf-8"))
    purposes = {icon["purpose"] for icon in manifest["icons"]}
    assert {"any", "maskable"} <= purposes
    for icon in manifest["icons"]:
        assert (WEB / icon["src"]).is_file(), icon["src"]
    for name in ("apple-touch-icon.png", "favicon-32.png", "ios-1024.png", "android-foreground-1024.png"):
        assert (WEB / "icons" / name).is_file(), name


def test_web_strings_have_nepali_and_english_parity() -> None:
    text = (WEB / "i18n.js").read_text(encoding="utf-8")
    blocks = re.findall(r"\n  (ne|en): \{(.*?)\n  \}", text, re.S)
    keys = {lang: set(re.findall(r"(\w+):\s*\"", body)) for lang, body in blocks}
    assert set(keys) == {"ne", "en"}
    assert keys["ne"] == keys["en"]


def test_html_has_no_inline_script_and_strict_csp() -> None:
    html = (WEB / "index.html").read_text(encoding="utf-8")
    assert "script-src 'self'" in html and "style-src 'self'" in html
    assert not re.search(r"<script(?![^>]*src=)", html)
    for forbidden in ("google-analytics", "gtag(", "sentry", "mixpanel"):
        assert forbidden not in html.lower()
    assert "Khemraj Bhattarai" in (WEB / "i18n.js").read_text(encoding="utf-8")


@pytest.mark.skipif(shutil.which("node") is None, reason="Node.js is not installed")
def test_web_engine_node_checks() -> None:
    result = subprocess.run(  # noqa: S603
        [shutil.which("node") or "node", str(WEB / "engine.test.mjs")],
        capture_output=True, text=True, timeout=60, check=False,
    )
    assert result.returncode == 0, result.stdout + result.stderr
    assert "all checks passed" in result.stdout
