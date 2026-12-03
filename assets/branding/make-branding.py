#!/usr/bin/env python3
"""Generates the brand graphics (logo and banner, light/dark) as SVG; text is converted to paths
so the banners look the same everywhere (GitHub, browser, Rust manual).
   python3 assets/branding/make-branding.py     (requires: pip install fonttools)
Colours and font match the patchtable.net website: dark room #040508, glass plate #141926, accent #4d7cff,
puck colours #ff4d6d / #38bdf8 / #4ade80 / #9d4edd, font Inter (located in crates/pt-app/assets/fonts)."""
import os, sys
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen

HERE = os.path.dirname(os.path.abspath(__file__))
FONTS = os.path.join(HERE, '..', '..', 'crates', 'pt-app', 'assets', 'fonts')
REG = TTFont(os.path.join(FONTS, 'Inter-Regular.otf'))
SEMI = TTFont(os.path.join(FONTS, 'Inter-SemiBold.otf'))

def text_path(font, text, size, x, y, tracking=0.0):
    """Gibt (Pfad-d, Endposition x) zurück; y = Grundlinie."""
    gs = font.getGlyphSet(); cmap = font.getBestCmap(); upm = font['head'].unitsPerEm
    s = size / upm; cx = x; out = []
    hmtx = font['hmtx']
    for ch in text:
        gn = cmap.get(ord(ch))
        if gn is None: continue
        pen = SVGPathPen(gs)
        tp = TransformPen(pen, (s, 0, 0, -s, cx, y))
        gs[gn].draw(tp)
        out.append(pen.getCommands())
        cx += hmtx[gn][0] * s + tracking * size
    return ' '.join(o for o in out if o), cx

def width(font, text, size, tracking=0.0):
    return text_path(font, text, size, 0, 0, tracking)[1]

LOGO = open(os.path.join(HERE, 'logo.svg')).read() if os.path.exists(os.path.join(HERE, 'logo.svg')) else None

def pucks(opacity=1.0):
    return f'''<g opacity="{opacity}">
    <g stroke="#8d97b3" stroke-opacity=".35" stroke-width="3" fill="none">
      <line x1="1010" y1="160" x2="1110" y2="90"/><line x1="1010" y1="160" x2="1130" y2="236"/>
      <line x1="1010" y1="160" x2="900" y2="82"/><line x1="1010" y1="160" x2="896" y2="250"/>
    </g>
    <g stroke-width="7" fill="__PUCKFILL__">
      <circle cx="1110" cy="90" r="26" stroke="#38bdf8"/><circle cx="1130" cy="236" r="30" stroke="#9d4edd"/>
      <circle cx="900" cy="82" r="24" stroke="#ff4d6d"/><circle cx="896" cy="250" r="26" stroke="#4ade80"/>
    </g>
    <circle cx="1010" cy="160" r="52" fill="__PUCKFILL__" stroke="__RING__" stroke-width="8"/>
    <path d="M1010 108 A52 52 0 0 1 1062 160" stroke="#4d7cff" stroke-width="8" fill="none" stroke-linecap="round"/>
    <circle cx="1010" cy="160" r="15" fill="__RING__"/>
  </g>'''

def banner(dark):
    bg0, bg1 = ('#0b0d16', '#040508') if dark else ('#f7f8fc', '#e8ecf6')
    fg = '#e8ecf8' if dark else '#10142a'
    muted = '#9aa4c0' if dark else '#51597a'
    puckfill = '#0b0d14' if dark else '#ffffff'
    ring = '#f1f3f5' if dark else '#10142a'
    line = 'rgba(170,190,255,.10)' if dark else 'rgba(40,60,140,.10)'
    size = 104
    p1, x1 = text_path(REG, 'Patch', size, 56, 168, -0.03)
    p2, x2 = text_path(SEMI, 'table', size, x1, 168, -0.03)
    t1, _ = text_path(REG, 'Der virtuelle Musiktisch', 30, 60, 222)
    t2, _ = text_path(REG, 'Pucks legen, drehen, verbinden – der Klang entsteht aus ihrer Nachbarschaft.', 19, 60, 268)
    pk = pucks().replace('__PUCKFILL__', puckfill).replace('__RING__', ring)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 320" width="1280" height="320" role="img" aria-label="Patchtable – der virtuelle Musiktisch">
  <defs>
    <radialGradient id="g" cx="78%" cy="50%" r="80%"><stop offset="0" stop-color="{bg0}"/><stop offset="1" stop-color="{bg1}"/></radialGradient>
    <pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse"><path d="M40 0H0V40" fill="none" stroke="{line}" stroke-width="1"/></pattern>
  </defs>
  <rect width="1280" height="320" rx="22" fill="url(#g)"/>
  <rect width="1280" height="320" rx="22" fill="url(#grid)"/>
  <rect x=".5" y=".5" width="1279" height="319" rx="21.5" fill="none" stroke="{'#2a3350' if dark else '#c8d0e6'}"/>
  {pk}
  <path d="{p1}" fill="{fg}"/>
  <path d="{p2}" fill="#4d7cff"/>
  <path d="{t1}" fill="{fg}"/>
  <path d="{t2}" fill="{muted}"/>
</svg>
'''

if __name__ == '__main__':
    src = os.path.join(HERE, '..', 'icon.svg')
    import re
    s = open(src, encoding='utf-8').read()
    s = re.sub(r'<metadata>.*?</metadata>', '', s, flags=re.S).replace(' xmlns:c2pa="http://c2pa.org/manifest"', '')
    open(os.path.join(HERE, 'logo.svg'), 'w', encoding='utf-8').write(s)
    for dark, name in ((True, 'banner-dark.svg'), (False, 'banner-light.svg')):
        open(os.path.join(HERE, name), 'w', encoding='utf-8').write(banner(dark))
    print('geschrieben: logo.svg, banner-dark.svg, banner-light.svg')
