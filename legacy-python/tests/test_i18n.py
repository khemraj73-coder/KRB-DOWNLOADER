# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import json

from krb_downloader.i18n import Translator, LOCALE_DIR


def test_nepali_is_default_and_english_fallback():
    translator = Translator()
    assert translator.gettext("add_url") == "लिङ्क थप्नुहोस्"
    assert translator.gettext("app_title") == "KRB DOWNLOADER"
    assert translator.gettext("missing_key") == "missing_key"


def test_english_switch():
    translator = Translator("ne")
    translator.set_language("en")
    assert translator.gettext("add_url") == "Add URL"


def test_ne_and_en_locale_keys_match():
    nepali = json.loads((LOCALE_DIR / "ne.json").read_text(encoding="utf-8"))
    english = json.loads((LOCALE_DIR / "en.json").read_text(encoding="utf-8"))
    hindi = json.loads((LOCALE_DIR / "hi.json").read_text(encoding="utf-8"))
    assert nepali.keys() == english.keys() == hindi.keys()


def test_theme_json_files_are_valid():
    theme_dir = LOCALE_DIR.parent / "themes"
    for path in theme_dir.glob("*.json"):
        data = json.loads(path.read_text(encoding="utf-8"))
        assert set(data["colors"]) == {
            "background", "surface", "text", "muted", "accent", "accent_hover", "border"
        }

def test_theme_loader_validates_schema():
    from krb_downloader.themes import load_theme

    assert load_theme("dark")["appearance"] == "dark"


def test_theme_loader_rejects_path_traversal():
    import pytest
    from krb_downloader.themes import load_theme

    with pytest.raises(ValueError):
        load_theme("../dark")
