"""Parody icon: Wispr Flow's bars, rearranged into a hand giving the finger.

The finger is green, like FLOW in the wordmark (site/brand.py, src/Wordmark.tsx).
Written by this script, all 1024 x 1024 with a transparent margin:
  design/icon-fu-dark.png    white hand, green finger, black tile: the app icon,
                             ready for `pnpm tauri icon design/icon-fu-dark.png`
  design/icon-fu-light.png   black hand, dark green finger, white tile
  design/hand.png            the hand alone, for pictures that are already black
Run from the project root: python design/make_icon_fu.py
"""
from PIL import Image, ImageDraw

S = 1024
K = 4                       # drawn four times larger, then reduced: clean edges
SCALE, DX, DY = 1.1, -50, -42   # the hand sits larger than the first version did
W, GAP = 74, 34
TOPS = {"index": 470, "middle": 250, "ring": 470, "pinky": 520}
TOTAL = 4 * W + 3 * GAP
LEFT = S / 2 - TOTAL / 2 + 40
PALM = LEFT - 10


def bar(d, x0, y0, x1, y1, r, fill, scale=SCALE, dx=DX, dy=DY):
    p = lambda v, o: (v * scale + o) * K
    d.rounded_rectangle([p(x0, dx), p(y0, dy), p(x1, dx), p(y1, dy)], radius=r * scale * K, fill=fill)


def hand(color, finger):
    img = Image.new("RGBA", (S * K, S * K), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    # Fingers: bars with rounded ends, the middle one raised.
    for i, (name, top) in enumerate(TOPS.items()):
        x = LEFT + i * (W + GAP)
        bar(d, x, top, x + W, 720, W / 2, finger if name == "middle" else color)
    # Palm, drawn over the feet of the fingers so the green one grows out of it.
    bar(d, PALM, 620, PALM + TOTAL + 20, 800, 70, color)
    # Thumb: a bar standing on the palm's left edge, tilted outwards.
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    bar(ImageDraw.Draw(layer), PALM - 3, 470, PALM + 71, 760, W / 2, color)
    pivot = (((PALM + 34) * SCALE + DX) * K, (740 * SCALE + DY) * K)
    img.alpha_composite(layer.rotate(34, resample=Image.BICUBIC, center=pivot))
    return img


def tile(color, finger, ground):
    img = Image.new("RGBA", (S * K, S * K), (0, 0, 0, 0))
    bar(ImageDraw.Draw(img), 64, 64, S - 64, S - 64, 220, ground, 1, 0, 0)
    img.alpha_composite(hand(color, finger))
    return img.resize((S, S), Image.LANCZOS)


WHITE, INK = (255, 255, 255, 255), (20, 20, 20, 255)
GREEN, DEEP = (200, 255, 90, 255), (47, 107, 0, 255)
if __name__ == "__main__":
    tile(INK, DEEP, WHITE).save("design/icon-fu-light.png")
    tile(WHITE, GREEN, (16, 16, 16, 255)).save("design/icon-fu-dark.png")
    hand(WHITE, GREEN).resize((S, S), Image.LANCZOS).save("design/hand.png")
    print("ok")
