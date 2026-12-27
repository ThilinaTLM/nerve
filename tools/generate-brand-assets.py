# /// script
# requires-python = ">=3.12"
# dependencies = ["pyvips[binary]==3.0.0"]
# ///
"""Generates the brand images from the SVG sources in `assets/brand`.

They are the window icon of the native client, the browser client's install icons and
the website's favicons. Run from the repository root:

    uv run tools/generate-brand-assets.py
"""

from __future__ import annotations

import re
from pathlib import Path

import pyvips

ROOT = Path(__file__).resolve().parents[1]
BRAND = ROOT / "assets/brand"
WEB_ICONS = ROOT / "assets/web-icons"
WEBSITE = ROOT / "website/public"
DARK = "#0c0a09"
THEME_STYLE = """
  <style>
    :root { color: #0c0a09; }
    @media (prefers-color-scheme: dark) {
      :root { color: #fbfaf9; }
    }
  </style>"""


def png(svg: str, size: int, *paths: Path, flatten: bool = False) -> None:
    image = pyvips.Image.thumbnail_buffer(svg.encode(), size, height=size)
    if flatten:
        background = [int(DARK[i : i + 2], 16) for i in (1, 3, 5)]
        image = image.flatten(background=background)
    data = image.pngsave_buffer(compression=9, keep="none")
    for path in paths:
        path.write_bytes(data)


def main() -> None:
    icon = (BRAND / "nerve-app-icon.svg").read_text("utf8")
    mark = (BRAND / "nerve-mark.svg").read_text("utf8")
    png(icon, 256, ROOT / "assets/app-icon/256x256.png")
    png(icon, 192, WEB_ICONS / "pwa-192x192.png")
    png(icon, 512, WEB_ICONS / "pwa-512x512.png")
    png(icon, 512, WEB_ICONS / "pwa-maskable-512x512.png", flatten=True)
    touch = "apple-touch-icon.png"
    png(icon, 180, WEB_ICONS / touch, WEBSITE / touch, flatten=True)
    png(mark.replace("currentColor", DARK), 32, WEBSITE / "favicon-32.png")
    favicon = re.sub(r"<svg[^>]*>", lambda tag: tag[0] + THEME_STYLE, mark, count=1)
    (WEBSITE / "favicon.svg").write_text(favicon, "utf8", newline="")


main()
