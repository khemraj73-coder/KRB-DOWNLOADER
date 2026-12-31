# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Headless tests for the KRB hover-depth colour maths and widget wiring."""
import pytest

from krb_downloader.themes import load_theme
from krb_downloader.ui import depth


def test_parse_and_format_round_trip():
    assert depth.parse_hex("#1f2937") == (31, 41, 55)
    assert depth.to_hex((31, 41, 55)) == "#1F2937"
    assert depth.to_hex((-5, 300, 12.6)) == "#00FF0D"


@pytest.mark.parametrize("bad", ["", "123456", "#12345", "#GGGGGG", "#1234567"])
def test_parse_rejects_invalid_colours(bad):
    with pytest.raises(ValueError):
        depth.parse_hex(bad)


def test_mix_clamps_and_blends():
    assert depth.mix("#000000", "#FFFFFF", 0) == "#000000"
    assert depth.mix("#000000", "#FFFFFF", 1) == "#FFFFFF"
    assert depth.mix("#000000", "#FFFFFF", 2) == "#FFFFFF"
    assert depth.mix("#000000", "#FFFFFF", 0.5) == "#808080"


def test_frames_are_eased_and_end_on_target():
    steps = depth.frames("#000000", "#FFFFFF", 6)
    assert len(steps) == 6
    assert steps[-1] == "#FFFFFF"
    values = [depth.parse_hex(step)[0] for step in steps]
    assert values == sorted(values)
    assert values[0] > 255 / 6  # ease-out moves fastest at the start
    assert depth.frames("#000000", "#FFFFFF", 1) == ["#FFFFFF"]


@pytest.mark.parametrize("theme", ["dark", "light"])
def test_depth_palette_from_shipped_themes(theme):
    colors = load_theme(theme)["colors"]
    palette = depth.depth_palette(colors)
    assert palette["rest_fg"] == colors["surface"]
    assert palette["rest_border"] == colors["border"]
    assert palette["raised_fg"] != palette["rest_fg"]
    for value in palette.values():
        depth.parse_hex(value)


class FakeCard:
    def __init__(self):
        self.config = {}
        self.bindings = {}
        self.pack = {}
        self.scheduled = []

    def configure(self, **kwargs):
        self.config.update(kwargs)

    def pack_configure(self, **kwargs):
        self.pack.update(kwargs)

    def bind(self, sequence, func, add=None):
        self.bindings.setdefault(sequence, []).append(func)

    def after(self, _ms, func, *args):
        self.scheduled.append((func, args))
        return len(self.scheduled)

    def after_cancel(self, _job):
        pass

    def winfo_pointerxy(self):
        return (-1, -1)

    def winfo_containing(self, _x, _y):
        return None

    def run_all(self):
        while self.scheduled:
            func, args = self.scheduled.pop(0)
            func(*args)


def test_attach_hover_depth_lifts_and_settles():
    colors = load_theme("dark")["colors"]
    palette = depth.depth_palette(colors)
    card = FakeCard()
    depth.attach_hover_depth(card, colors)
    assert card.config["fg_color"] == palette["rest_fg"]
    card.bindings["<Enter>"][0](None)
    card.run_all()
    assert card.config["fg_color"] == palette["raised_fg"]
    assert card.config["border_color"] == palette["raised_border"]
    assert card.pack["pady"] == (3, 9)
    card.bindings["<Leave>"][0](None)
    card.run_all()
    assert card.config["fg_color"] == palette["rest_fg"]
    assert card.pack["pady"] == (6, 6)


def test_reduce_motion_is_instant_and_rethemes_without_rebinding():
    dark = load_theme("dark")["colors"]
    light = load_theme("light")["colors"]
    card = FakeCard()
    depth.attach_hover_depth(card, dark, reduce_motion=lambda: True)
    card.bindings["<Enter>"][0](None)
    assert card.scheduled == []
    assert card.config["fg_color"] == depth.depth_palette(dark)["raised_fg"]
    depth.attach_hover_depth(card, light, reduce_motion=lambda: True)
    assert len(card.bindings["<Enter>"]) == 1
    assert card.config["fg_color"] == light["surface"]
    card.bindings["<Enter>"][0](None)
    assert card.config["fg_color"] == depth.depth_palette(light)["raised_fg"]


def test_brand_icons_are_bundled():
    from pathlib import Path

    icons = Path(depth.__file__).resolve().parents[1] / "assets" / "icons"
    for name in ("krb-logo-256.png", "krb-logo-64.png", "krb.ico", "krb.icns"):
        assert (icons / name).is_file(), name


def test_wheel_package_data_declares_runtime_resources():
    from pathlib import Path
    import tomllib

    root = Path(__file__).resolve().parents[1]
    config = tomllib.loads((root / "pyproject.toml").read_text(encoding="utf-8"))
    patterns = config["tool"]["setuptools"]["package-data"]["krb_downloader"]
    for needed in ("locales/*.json", "themes/*.json", "assets/icons/*.png"):
        assert needed in patterns
