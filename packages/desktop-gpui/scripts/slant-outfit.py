# /// script
# requires-python = ">=3.10"
# dependencies = ["fonttools==4.63.0"]
# ///
"""Generates the bundled Outfit and Iosevka italic faces from the upright ones.

(Iosevka: the web serves only the upright 400/500 faces, so its comments are
the browser's synthetic oblique too; only the 400 face is slanted, which is
all the code editor's italic comments need.)

Outfit has no italic design, so the web app gets the browser's synthetic
oblique (Chromium skews by 1/4, about 14 degrees). GPUI's text systems do not
synthesise one, so this script bakes the same skew into a slanted copy of each
bundled weight, named and flagged as the italic style of the "Outfit" family.
The Outfit license declares no Reserved Font Name, so the modified faces may
keep the name; they stay under the OFL with the same copyright and license
file (`assets/fonts/Outfit-LICENSE.txt`), and the name table says how they
were made.

Run from the repository root after changing the upright faces:

    uv run packages/desktop-gpui/scripts/slant-outfit.py

The output is deterministic: the same inputs give byte-identical files.
"""

from __future__ import annotations

import math
from pathlib import Path

from fontTools.misc.transform import Transform
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.ttLib.tables import otTables

FONTS = Path(__file__).resolve().parent.parent / "assets" / "fonts"
FAMILIES = {
    "Outfit": ["Regular", "Medium", "SemiBold"],
    "Iosevka": ["Regular"],
}
# Chromium's synthetic oblique (SkFont fake italic: skewX = 1/4, ~14.04°).
SKEW = 0.25
ANGLE = math.degrees(math.atan(SKEW))


def skew_x(x: float, y: float) -> int:
    return round(x + SKEW * y)


def slant_glyphs(font: TTFont) -> None:
    glyf = font["glyf"]
    hmtx = font["hmtx"]
    order = font.getGlyphOrder()
    # Components with a scale or flip do not commute with the skew, so those
    # glyphs are redrawn as plain outlines; translated components keep their
    # reference and only move their offset.
    decompose = {
        name
        for name in order
        if glyf[name].isComposite()
        and any(hasattr(c, "transform") for c in glyf[name].components)
    }
    redrawn = {}
    for name in decompose:
        pen = TTGlyphPen(font.getGlyphSet())
        glyf[name].draw(TransformPen(pen, Transform(1, 0, SKEW, 1, 0, 0)), glyf)
        redrawn[name] = pen.glyph()
    for name in order:
        glyph = glyf[name]
        if name in redrawn:
            glyf[name] = redrawn[name]
        elif glyph.isComposite():
            for component in glyph.components:
                component.x = skew_x(component.x, component.y)
        elif glyph.numberOfContours > 0:
            coords = glyph.coordinates
            for i, (x, y) in enumerate(coords):
                coords[i] = (skew_x(x, y), y)
    for name in order:
        glyph = glyf[name]
        glyph.recalcBounds(glyf)
        advance, _ = hmtx[name]
        hmtx[name] = (
            advance,
            getattr(glyph, "xMin", 0) if glyph.numberOfContours else 0,
        )


def slant_anchors(font: TTFont) -> None:
    """Moves mark attachment points with the outlines they sit on."""
    seen: set[int] = set()

    def walk(value: object) -> None:
        if id(value) in seen:
            return
        seen.add(id(value))
        if isinstance(value, otTables.Anchor):
            value.XCoordinate = skew_x(value.XCoordinate, value.YCoordinate)
        elif isinstance(value, list):
            for item in value:
                walk(item)
        elif isinstance(value, otTables.BaseTable):
            for item in vars(value).values():
                walk(item)

    if "GPOS" in font:
        walk(font["GPOS"].table)


def rename(font: TTFont, base: str, weight: str) -> None:
    family = base if weight == "Regular" else f"{base} {weight}"
    style = "Italic" if weight == "Regular" else f"{weight} Italic"
    postscript = f"{base}-Italic" if weight == "Regular" else f"{base}-{weight}Italic"
    name = font["name"]
    # STAT only describes the upright weight axis; a static italic needs none.
    if "STAT" in font:
        del font["STAT"]
    name.names = [record for record in name.names if record.nameID < 256]
    for name_id, value in {
        1: family,
        2: "Italic",
        3: f"1.100;NERVE;{postscript}",
        4: f"{base} {style}",
        6: postscript,
        10: (
            f"{base} {weight} slanted by {ANGLE:.2f} degrees "
            "(packages/desktop-gpui/scripts/slant-outfit.py); "
            f"{base} has no italic design."
        ),
        16: base,
        17: style,
    }.items():
        name.setName(value, name_id, 3, 1, 0x409)


def set_italic_flags(font: TTFont) -> None:
    os2 = font["OS/2"]
    os2.fsSelection = (os2.fsSelection | 1 << 0) & ~(1 << 6)  # ITALIC, not REGULAR
    font["head"].macStyle |= 1 << 1
    font["post"].italicAngle = -ANGLE
    font["hhea"].caretSlopeRise = 1000
    font["hhea"].caretSlopeRun = round(1000 * SKEW)


def main() -> None:
    for base, weights in FAMILIES.items():
        for weight in weights:
            font = TTFont(FONTS / f"{base}-{weight}.ttf", recalcTimestamp=False)
            slant_glyphs(font)
            slant_anchors(font)
            rename(font, base, weight)
            set_italic_flags(font)
            suffix = "Italic" if weight == "Regular" else f"{weight}Italic"
            out = FONTS / f"{base}-{suffix}.ttf"
            font.save(out)
            print(f"{out.name}: {out.stat().st_size} bytes")


if __name__ == "__main__":
    main()
