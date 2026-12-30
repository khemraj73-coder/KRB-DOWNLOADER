# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Release update check: one anonymous GET to the public GitHub Releases API.

No account, identifier or telemetry is sent (only the User-Agent product/version).
Every failure (offline, timeout, bad JSON) is swallowed so startup never waits on
the network: callers run :func:`check_for_update` in a background thread.
"""
from __future__ import annotations

import json
import re
import sys
import urllib.request
from dataclasses import dataclass

from ._meta import __version__

LATEST_API = "https://api.github.com/repos/khemraj73-coder/KRB-DOWNLOADER/releases/latest"
RELEASES_PAGE = "https://github.com/khemraj73-coder/KRB-DOWNLOADER/releases/latest"
TIMEOUT_SECONDS = 6
RECHECK_MS = 6 * 60 * 60 * 1000
MAX_NOTES = 600
_ALLOWED_HOSTS = ("https://github.com/khemraj73-coder/KRB-DOWNLOADER/", "https://api.github.com/")


@dataclass(frozen=True)
class UpdateInfo:
    version: str
    notes: str
    page_url: str
    asset_name: str = ""
    asset_url: str = ""


def parse_version(text: str) -> tuple[int, ...] | None:
    match = re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)", (text or "").strip())
    return tuple(int(part) for part in match.groups()) if match else None


def is_newer(candidate: str, current: str = __version__) -> bool:
    new, old = parse_version(candidate), parse_version(current)
    return bool(new and old and new > old)


def preferred_suffixes(platform: str | None = None) -> tuple[str, ...]:
    platform = platform or sys.platform
    if platform.startswith("win"):
        return ("-setup.exe", ".exe")
    if platform == "darwin":
        return (".dmg",)
    return (".appimage", ".deb")


def pick_asset(assets: list[dict], platform: str | None = None) -> tuple[str, str]:
    """Return (name, url) of the direct installer for this platform, or ('', '')."""
    for suffix in preferred_suffixes(platform):
        for asset in assets:
            name = str(asset.get("name", ""))
            url = str(asset.get("browser_download_url", ""))
            if name.lower().endswith(suffix) and url.startswith(_ALLOWED_HOSTS[0]):
                return name, url
    return "", ""


def parse_release(payload: dict, current: str = __version__, platform: str | None = None) -> UpdateInfo | None:
    if not isinstance(payload, dict) or payload.get("draft") or payload.get("prerelease"):
        return None
    tag = str(payload.get("tag_name", ""))
    if not is_newer(tag, current):
        return None
    page = str(payload.get("html_url", ""))
    if not page.startswith(_ALLOWED_HOSTS[0]):
        page = RELEASES_PAGE
    notes = str(payload.get("body") or "").split("\n\n---", 1)[0].strip()
    name, url = pick_asset(payload.get("assets") or [], platform)
    return UpdateInfo(tag.lstrip("v"), notes[:MAX_NOTES], page, name, url)


def check_for_update(current: str = __version__, opener=urllib.request.urlopen) -> UpdateInfo | None:
    """Return the newer release, or None when up to date, offline or on any error."""
    request = urllib.request.Request(
        LATEST_API,
        headers={"Accept": "application/vnd.github+json", "User-Agent": f"KRB-DOWNLOADER/{current}"},
    )
    try:
        with opener(request, timeout=TIMEOUT_SECONDS) as response:
            payload = json.loads(response.read(512_000).decode("utf-8"))
    except Exception:  # noqa: BLE001 - offline/slow/invalid must never disturb the app
        return None
    return parse_release(payload, current)
