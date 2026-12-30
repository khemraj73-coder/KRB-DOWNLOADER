# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Dev-only: rasterize ``web/icons/icon.svg`` (Chromium via Playwright) and write every icon size.

Playwright is a development tool only and is never shipped. Usage::

    PLAYWRIGHT_BROWSERS_PATH=... python scripts/make_icons.py
"""
from __future__ import annotations

import io
import re
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SVG = ROOT / "web" / "icons" / "icon.svg"
WEB = ROOT / "web" / "icons"
DESK = ROOT / "src" / "krb_downloader" / "assets" / "icons"
BG = '<rect x="40" y="40" width="944" height="944" rx="230" fill="url(#bg)"/>'


def render(html: str, transparent: bool) -> Image.Image:
    from playwright.sync_api import sync_playwright

    with sync_playwright() as p:
        browser = p.chromium.launch()
        page = browser.new_page(viewport={"width": 1024, "height": 1024})
        page.set_content(html)
        png = page.screenshot(omit_background=transparent)
        browser.close()
    return Image.open(io.BytesIO(png)).convert("RGBA")


def main() -> None:
    svg = SVG.read_text(encoding="utf-8")
    css = "<style>html,body{margin:0;background:transparent}svg{display:block;width:1024px;height:1024px}</style>"
    master = render(css + svg, True)
    inner = re.sub(r"</?svg[^>]*>", "", svg).replace(BG, "")
    inner = inner.replace('<g clip-path="url(#sq)">', "<g>")
    inner = re.sub(r'<rect[^>]*fill="url\(#gloss\)"[^>]*/>|<rect[^>]*stroke-width="6"[^>]*/>', "", inner)
    mask_html = (
        "<style>html,body{margin:0}</style>"
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">'
        + re.search(r"<defs>.*?</defs>", svg, re.S).group(0)  # type: ignore[union-attr]
        + '<rect width="1024" height="1024" fill="url(#bg)"/>'
        + '<g transform="translate(512 512) scale(.8) translate(-512 -512)">'
        + re.sub(r"<defs>.*?</defs>", "", inner, flags=re.S)
        + "</g></svg>"
    )
    maskable = render(mask_html, False)
    WEB.mkdir(parents=True, exist_ok=True)
    for size in (16, 32, 48, 180, 192, 512):
        name = {180: "apple-touch-icon.png", 192: "icon-192.png", 512: "icon-512.png"}.get(size, f"favicon-{size}.png")
        master.resize((size, size), Image.LANCZOS).save(WEB / name, optimize=True)
    for size in (192, 512):
        maskable.convert("RGB").resize((size, size), Image.LANCZOS).save(WEB / f"icon-maskable-{size}.png", optimize=True)
    master.resize((512, 512), Image.LANCZOS).save(DESK / "krb-app-512.png", optimize=True)
    master.resize((256, 256), Image.LANCZOS).save(DESK / "krb-app-256.png", optimize=True)
    master.save(DESK / "krb.ico", sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
    master.resize((1024, 1024)).save(DESK / "krb.icns")
    # Android adaptive foreground (432dp-style canvas, art in the centre 66%) and iOS 1024 (opaque).
    fg = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    fg.paste(master.resize((676, 676), Image.LANCZOS), (174, 174))
    fg.save(WEB / "android-foreground-1024.png", optimize=True)
    flat = Image.new("RGB", (1024, 1024), "#0A1020")
    flat.paste(master, mask=master.split()[3])
    flat.save(WEB / "ios-1024.png", optimize=True)
    print("icons written")


if __name__ == "__main__":
    main()
