# /// script
# requires-python = ">=3.10"
# dependencies = ["fonttools[woff]==4.63.0"]
# ///
"""Generates the bundled Iosevka faces from the web app's copy.

The web app serves Iosevka 400 and 500 from `@fontsource/iosevka`
(`ui-kit/src/styles/app.css`). This script converts those faces to TTF,
keeps the characters and features code needs (Latin, Greek, Cyrillic,
punctuation, arrows, maths, box drawing and symbols, with ligatures and
kerning; the cvXX/ssXX variants and hinting go) and writes two families:

- "Iosevka": code blocks, tool output and paths.
- "Iosevka Inline": the same glyphs drawn at 0.9 of the font size, for
  inline code in prose. The web sets inline `code` at `font-size: 0.9em`, but
  GPUI shapes a line at one size, so the smaller size lives in the font:
  `unitsPerEm` grows by 1/0.9 and every glyph, advance and metric shrinks
  with it.

Iosevka's license declares no Reserved Font Name; the faces stay under the
OFL with the same copyright and license file
(`assets/fonts/Iosevka-LICENSE.txt`), and the name table says how they were
made.

Run from the repository root after `pnpm install`, or after updating
`@fontsource/iosevka`:

    uv run packages/desktop-gpui/scripts/bundle-iosevka.py

The output is deterministic: the same inputs give byte-identical files.
"""

from __future__ import annotations

import shutil
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[3]
SOURCE = ROOT / "packages" / "ui-kit" / "node_modules" / "@fontsource" / "iosevka"
FONTS = Path(__file__).resolve().parent.parent / "assets" / "fonts"
WEIGHTS = {"Regular": 400, "Medium": 500}
# The web's inline `code { font-size: 0.9em }` (Markdown.svelte).
INLINE_SCALE = 0.9
RANGES = [
    (0x0020, 0x007E),  # Basic Latin
    (0x00A0, 0x024F),  # Latin-1, Latin Extended-A and -B
    (0x0370, 0x03FF),  # Greek
    (0x0400, 0x04FF),  # Cyrillic
    (0x2000, 0x206F),  # General punctuation
    (0x20A0, 0x20CF),  # Currency
    (0x2100, 0x214F),  # Letterlike symbols
    (0x2190, 0x21FF),  # Arrows
    (0x2200, 0x22FF),  # Mathematical operators
    (0x2300, 0x23FF),  # Miscellaneous technical
    (0x2500, 0x25FF),  # Box drawing, blocks, geometric shapes
    (0x2600, 0x27BF),  # Symbols and dingbats
]
FEATURES = ["calt", "liga", "ccmp", "locl", "kern", "mark", "mkmk"]


def load(weight: int) -> TTFont:
    font = TTFont(
        SOURCE / "files" / f"iosevka-latin-{weight}-normal.woff2",
        recalcTimestamp=False,
    )
    font.flavor = None
    cmap = font.getBestCmap()
    options = subset.Options()
    options.layout_features = FEATURES
    options.name_IDs = ["*"]
    options.name_languages = ["*"]
    options.notdef_outline = True
    options.hinting = False
    subsetter = subset.Subsetter(options)
    subsetter.populate(
        unicodes=[c for start, end in RANGES for c in range(start, end + 1) if c in cmap]
    )
    subsetter.subset(font)
    return font


def note(font: TTFont, text: str) -> None:
    name = font["name"]
    original = name.getDebugName(10) or ""
    name.setName(f"{original} {text}".strip(), 10, 3, 1, 0x409)


def make_inline(font: TTFont, weight: str) -> None:
    head = font["head"]
    head.unitsPerEm = round(head.unitsPerEm / INLINE_SCALE)
    family = "Iosevka Inline"
    full = family if weight == "Regular" else f"{family} {weight}"
    postscript = f"IosevkaInline-{weight}"
    name = font["name"]
    for name_id, value in {
        1: full,
        3: f"{name.getDebugName(3)};NERVE;{postscript}",
        4: full,
        6: postscript,
        16: family,
        21: family,
    }.items():
        if name_id in (16, 21) and name.getName(name_id, 3, 1, 0x409) is None:
            continue
        name.setName(value, name_id, 3, 1, 0x409)
    name.names = [r for r in name.names if r.platformID == 3]
    note(
        font,
        f"Drawn at {INLINE_SCALE} of the font size for inline code "
        "(packages/desktop-gpui/scripts/bundle-iosevka.py).",
    )


def main() -> None:
    for weight, number in WEIGHTS.items():
        font = load(number)
        note(font, "Subset by packages/desktop-gpui/scripts/bundle-iosevka.py.")
        out = FONTS / f"Iosevka-{weight}.ttf"
        font.save(out)
        print(f"{out.name}: {out.stat().st_size} bytes")

        font = load(number)
        make_inline(font, weight)
        out = FONTS / f"IosevkaInline-{weight}.ttf"
        font.save(out)
        print(f"{out.name}: {out.stat().st_size} bytes")
    shutil.copyfile(SOURCE / "LICENSE", FONTS / "Iosevka-LICENSE.txt")


if __name__ == "__main__":
    main()
