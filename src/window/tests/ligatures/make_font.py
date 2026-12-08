"""Builds RutaLigatures.ttf, the font of the ligature tests in ../ligatures.rs.

Each printable ASCII character is a box in the middle of its character cell, so no ink
reaches the edge between two cells. Two ligatures draw a bar across that edge:

- `->` through `liga`, as one glyph two character cells wide, the way a ligature
  that merges characters into one glyph works.
- `!=` through `calt`, as an empty glyph and a glyph that reaches back into the cell
  before it, the way Fira Code and JetBrains Mono build theirs.

Run it with fontTools installed: python3 make_font.py
"""

from pathlib import Path

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

UNITS_PER_EM = 1000
CELL = 600
ASCENT = 800
DESCENT = 200
FAMILY = "Ruta Ligatures Test"


def glyph(*rectangles):
    pen = TTGlyphPen(None)
    for left, bottom, right, top in rectangles:
        pen.moveTo((left, bottom))
        pen.lineTo((left, top))
        pen.lineTo((right, top))
        pen.lineTo((right, bottom))
        pen.closePath()
    return pen.glyph()


def main():
    box = (150, 0, 450, 500)
    bar_height = (200, 400)
    characters = {code: f"c{code:02x}" for code in range(0x21, 0x7F)}
    glyphs = {".notdef": glyph(box), "space": glyph()}
    glyphs.update({name: glyph(box) for name in characters.values()})
    glyphs["hyphen_greater.liga"] = glyph((50, bar_height[0], 2 * CELL - 50, bar_height[1]))
    glyphs["exclam.spacer"] = glyph()
    glyphs["exclam_equal.calt"] = glyph((50 - CELL, bar_height[0], CELL - 50, bar_height[1]))

    order = list(glyphs)
    builder = FontBuilder(UNITS_PER_EM, isTTF=True)
    builder.setupGlyphOrder(order)
    builder.setupCharacterMap({0x20: "space", **{code: name for code, name in characters.items()}})
    builder.setupGlyf(glyphs)
    advances = {name: CELL for name in order}
    advances["hyphen_greater.liga"] = 2 * CELL
    metrics = {}
    for name in order:
        bounds = glyphs[name]
        bounds.recalcBounds(builder.font["glyf"])
        metrics[name] = (advances[name], getattr(bounds, "xMin", 0))
    builder.setupHorizontalMetrics(metrics)
    builder.setupHorizontalHeader(ascent=ASCENT, descent=-DESCENT)
    builder.setupNameTable(
        {
            "familyName": FAMILY,
            "styleName": "Regular",
            "fullName": f"{FAMILY} Regular",
            "psName": "RutaLigaturesTest-Regular",
            "uniqueFontIdentifier": "RutaLigaturesTest-Regular",
            "copyright": "Copyright (c) 2026 Jan Londén",
            "licenseDescription": "This Font Software is licensed under the SIL Open Font License, Version 1.1.",
            "licenseInfoURL": "https://openfontlicense.org",
        }
    )
    builder.setupOS2(
        sTypoAscender=ASCENT,
        sTypoDescender=-DESCENT,
        sTypoLineGap=0,
        usWinAscent=ASCENT,
        usWinDescent=DESCENT,
        xAvgCharWidth=CELL,
    )
    builder.setupPost(isFixedPitch=1)
    addOpenTypeFeaturesFromString(
        builder.font,
        f"""
        languagesystem DFLT dflt;
        languagesystem latn dflt;
        feature liga {{
            sub {characters[0x2D]} {characters[0x3E]} by hyphen_greater.liga;
        }} liga;
        lookup exclam_spacer {{
            sub {characters[0x21]}' {characters[0x3D]} by exclam.spacer;
        }} exclam_spacer;
        lookup exclam_equal {{
            sub exclam.spacer {characters[0x3D]}' by exclam_equal.calt;
        }} exclam_equal;
        feature calt {{
            lookup exclam_spacer;
            lookup exclam_equal;
        }} calt;
        """,
    )
    builder.save(Path(__file__).with_name("RutaLigatures.ttf"))


main()
