# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""JSON-based translations with Nepali default and English fallback."""
from __future__ import annotations

import json
from pathlib import Path

LOCALE_DIR = Path(__file__).resolve().parent.parent / "locales"
SUPPORTED = ("ne", "en", "hi")


class Translator:
    def __init__(self, language: str = "ne", locale_dir: Path | None = None) -> None:
        self.locale_dir = locale_dir or LOCALE_DIR
        self.language = language if language in SUPPORTED else "ne"
        self._english = self._load("en")
        self._current = self._load(self.language)

    def _load(self, language: str) -> dict[str, str]:
        path = self.locale_dir / f"{language}.json"
        if not path.exists():
            return {}
        with path.open(encoding="utf-8") as stream:
            values = json.load(stream)
        if not isinstance(values, dict) or not all(
            isinstance(key, str) and isinstance(value, str) for key, value in values.items()
        ):
            raise ValueError(f"Invalid locale file: {path}")
        return values

    def set_language(self, language: str) -> None:
        if language not in SUPPORTED:
            raise ValueError(f"Unsupported language: {language}")
        self.language = language
        self._current = self._load(language)

    def gettext(self, key: str, **values: object) -> str:
        template = self._current.get(key, self._english.get(key, key))
        return template.format(**values)
