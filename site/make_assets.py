"""The logo files of fuckyouflow.app: favicon, icon sizes, the two square logos.
Run from the project root, after design/make_icon_fu.py: python site/make_assets.py
Then raise ICON_V in site/brand.py. The link preview card (og-*.png) is made by hand.
"""
import os
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "site", "assets")
dark, light = (Image.open(os.path.join(ROOT, "design", "icon-fu-%s.png" % k)).convert("RGBA") for k in ("dark", "light"))

for s in (32, 64, 180, 256, 512):
    dark.resize((s, s), Image.LANCZOS).save(os.path.join(OUT, f"icon-{s}.png"), optimize=True)
dark.save(os.path.join(OUT, "favicon.ico"), sizes=[(16, 16), (32, 32), (48, 48)])
dark.save(os.path.join(OUT, "logo-dark.png"), optimize=True)
light.save(os.path.join(OUT, "logo-light.png"), optimize=True)
