# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Pure URL validation and metadata helpers shared by the desktop UI."""
from __future__ import annotations

from pathlib import Path
from urllib.parse import unquote, urlsplit

from krb_downloader.engine.categories import categorise
from krb_downloader.engine.downloader import DownloadError, safe_filename


def download_metadata(url: str) -> tuple[str, str]:
    """Validate a direct HTTP(S) URL and return a safe filename and category."""
    try:
        parsed = urlsplit(url)
        _ = parsed.port
    except (TypeError, ValueError) as exc:
        raise DownloadError("Invalid download URL.") from exc
    if (parsed.scheme.lower() not in {"http", "https"} or not parsed.hostname
            or parsed.username is not None or parsed.password is not None):
        raise DownloadError("Use a credential-free direct HTTP/HTTPS URL.")
    name = Path(unquote(parsed.path)).name or parsed.hostname or "download"
    name = safe_filename(name)
    return name, categorise(name)
