# -*- coding: utf-8 -*-
"""The logo in the header of every page: the hand and the wordmark.

The outlines come from src/wordmark.json, the same file the app draws, so the
two always match. The ?v= is there because /assets/ is cached for a day: raise
it whenever the icon files change, or returning visitors keep the old picture.
"""
import json
import os

ICON_V = "2"
_mark = json.load(open(os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                                    "src", "wordmark.json"), encoding="utf-8"))
WORDMARK = ('<svg class="wordmark" viewBox="%(box)s" role="img" aria-label="FU Flow">'
            '<path fill="currentColor" d="%(fu)s"/><path class="flow" d="%(flow)s"/></svg>' % _mark)
FAVICON = '<link rel="icon" href="/assets/favicon.ico?v=%s" sizes="48x48">' % ICON_V
ICON_64 = '<link rel="icon" href="/assets/icon-64.png?v=%s" type="image/png" sizes="64x64">' % ICON_V
APPLE_ICON = '<link rel="apple-touch-icon" href="/assets/icon-180.png?v=%s">' % ICON_V


def brand_html(home):
    return ('<a class="brand" href="%s"><img src="/assets/icon-64.png?v=%s" alt="" width="36" height="36">%s</a>'
            % (home, ICON_V, WORDMARK))
