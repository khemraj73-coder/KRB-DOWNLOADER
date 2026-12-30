# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic file-category rules; user rules override built-in defaults."""
from __future__ import annotations

from pathlib import Path

DEFAULT_RULES: dict[str, list[str]] = {
    "Documents": [".pdf", ".doc", ".docx", ".odt", ".txt", ".rtf", ".xls", ".xlsx", ".ppt", ".pptx"],
    "Images": [".jpg", ".jpeg", ".png", ".gif", ".webp", ".svg", ".bmp", ".tiff"],
    "Video": [".mp4", ".mkv", ".mov", ".avi", ".webm"],
    "Audio": [".mp3", ".wav", ".flac", ".m4a", ".ogg"],
    "Archives": [".zip", ".7z", ".rar", ".tar", ".gz", ".bz2"],
    "Programs": [".exe", ".msi", ".msix", ".dmg", ".deb", ".rpm"],
}


def categorise(filename: str, rules: dict[str, list[str]] | None = None) -> str:
    suffix = Path(filename).suffix.lower()
    for category, extensions in (rules or DEFAULT_RULES).items():
        if suffix in {extension.lower() for extension in extensions}:
            return category
    return "Other"
