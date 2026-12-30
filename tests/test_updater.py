# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
from __future__ import annotations

import io
import json

from krb_downloader import updater

BASE = "https://github.com/khemraj73-coder/KRB-DOWNLOADER/releases/download/v9.0.0/"


def _release(**over):
    data = {
        "tag_name": "v9.0.0", "draft": False, "prerelease": False,
        "html_url": "https://github.com/khemraj73-coder/KRB-DOWNLOADER/releases/tag/v9.0.0",
        "body": "Notes here\n\n---\nauto notes",
        "assets": [
            {"name": "KRB-DOWNLOADER-Setup.exe", "browser_download_url": BASE + "KRB-DOWNLOADER-Setup.exe"},
            {"name": "KRB-DOWNLOADER.dmg", "browser_download_url": BASE + "KRB-DOWNLOADER.dmg"},
            {"name": "KRB-DOWNLOADER-x86_64.AppImage", "browser_download_url": BASE + "KRB-DOWNLOADER-x86_64.AppImage"},
        ],
    }
    data.update(over)
    return data


def test_version_compare() -> None:
    assert updater.is_newer("v0.5.1", "0.5.0")
    assert updater.is_newer("1.0.0", "0.9.9")
    assert not updater.is_newer("0.5.0", "0.5.0")
    assert not updater.is_newer("garbage", "0.5.0")
    assert not updater.is_newer("v0.4.9", "0.5.0")


def test_platform_asset_selection_is_direct_file() -> None:
    assets = _release()["assets"]
    assert updater.pick_asset(assets, "win32")[0] == "KRB-DOWNLOADER-Setup.exe"
    assert updater.pick_asset(assets, "darwin")[0] == "KRB-DOWNLOADER.dmg"
    assert updater.pick_asset(assets, "linux")[0].endswith(".AppImage")
    evil = [{"name": "x.exe", "browser_download_url": "https://evil.example/x.exe"}]
    assert updater.pick_asset(evil, "win32") == ("", "")


def test_parse_release_rules() -> None:
    info = updater.parse_release(_release(), "0.5.0", "win32")
    assert info and info.version == "9.0.0" and info.notes == "Notes here"
    assert updater.parse_release(_release(draft=True), "0.5.0") is None
    assert updater.parse_release(_release(prerelease=True), "0.5.0") is None
    assert updater.parse_release(_release(tag_name="v0.5.0"), "0.5.0") is None
    assert updater.parse_release(_release(html_url="https://evil.example/"), "0.5.0", "win32").page_url == updater.RELEASES_PAGE


def test_check_sends_only_user_agent_and_survives_errors() -> None:
    seen = {}

    class Resp(io.BytesIO):
        def __enter__(self):
            return self

        def __exit__(self, *exc):
            return False

    def opener(request, timeout):
        seen["headers"] = dict(request.header_items())
        seen["timeout"] = timeout
        return Resp(json.dumps(_release()).encode())

    info = updater.check_for_update("0.5.0", opener=opener)
    assert info and info.version == "9.0.0"
    assert set(seen["headers"]) <= {"Accept", "User-agent"}
    assert 0 < seen["timeout"] <= 10

    def offline(request, timeout):
        raise OSError("no network")

    assert updater.check_for_update("0.5.0", opener=offline) is None
    assert updater.check_for_update("0.5.0", opener=lambda r, timeout: Resp(b"not json")) is None
