# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Validated JSON theme loader."""
from __future__ import annotations

import json
from pathlib import Path
from typing import Any

THEME_DIR = Path(__file__).resolve().parent


def load_theme(name: str, directory: Path | None = None) -> dict[str, Any]:
    if not name or Path(name).name != name or name in {".", ".."}:
        raise ValueError("Invalid theme name")
    path = (directory or THEME_DIR) / f"{name}.json"
    with path.open(encoding="utf-8") as stream:
        theme = json.load(stream)
    required = {"background", "surface", "text", "muted", "accent", "accent_hover", "border"}
    if not isinstance(theme, dict) or not isinstance(theme.get("colors"), dict):
        raise ValueError("Theme must contain a colors object")
    if set(theme["colors"]) != required or theme.get("appearance") not in {"dark", "light", "system"}:
        raise ValueError("Theme schema is invalid")
    if not all(isinstance(value, str) and value.startswith("#") and len(value) == 7
               for value in theme["colors"].values()):
        raise ValueError("Theme colors must be #RRGGBB values")
    return theme
