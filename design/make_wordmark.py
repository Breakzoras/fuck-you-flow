"""The wordmark, FU FLOW, as outlines: the lettering of the film (Consolas Bold).

Outlines, because a visitor without Consolas would otherwise see other letters.
Written to src/wordmark.json, which the app (src/Wordmark.tsx) and the site
(site/brand.py) both read, so the two cannot drift apart. FU takes the text
colour, FLOW the green of the theme it stands on.
Run from the project root on Windows: python design/make_wordmark.py
"""
import json

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

PITCH = .66     # letters a little wider apart than the font sets them
font = TTFont("C:/Windows/Fonts/consolab.ttf")
glyphs, chars = font.getGlyphSet(), font.getBestCmap()
em, cap = font["head"].unitsPerEm, font["OS/2"].sCapHeight


def word(text, x):
    out = ""
    for c in text:
        pen = SVGPathPen(glyphs, lambda v: f"{v:.0f}")
        glyphs[chars[ord(c)]].draw(TransformPen(pen, (1, 0, 0, -1, x, cap)))
        out += pen.getCommands()
        x += PITCH * em
    return out, x


fu, x = word("FU", 0)
flow, x = word("FLOW", x + .42 * PITCH * em)
box = f"0 -40 {x - (PITCH - .55) * em:.0f} {cap + 80}"
with open("src/wordmark.json", "w", encoding="utf-8", newline="\n") as f:
    json.dump({"box": box, "fu": fu, "flow": flow}, f, indent=1)
    f.write("\n")
print(box, len(fu) + len(flow))
