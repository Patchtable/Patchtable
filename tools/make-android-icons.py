#!/usr/bin/env python3
"""Erzeugt die Android-Launcher-Icons (PNG) aus assets/icon.svg.

Ausgabe unter android/app/src/main/res/mipmap-*dpi/:
  ic_launcher.png, ic_launcher_round.png   (Legacy / Fallback)
  ic_launcher_foreground.png               (Adaptive Icon, Vordergrund, 108dp)
  ic_launcher_monochrome.png               (Adaptive Icon, Themed-Icons ab Android 13)
und android/app/src/main/ic_launcher-playstore.png (512 px).

Benoetigt: rsvg-convert (librsvg) und Pillow.  Aufruf: python3 tools/make-android-icons.py
"""
import re, subprocess, sys, io
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
SVG = (ROOT / "assets" / "icon.svg").read_text(encoding="utf-8")
SVG = re.sub(r"<metadata>.*?</metadata>", "", SVG, flags=re.S)
RES = ROOT / "android" / "app" / "src" / "main" / "res"
DENS = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}

def render(svg: str, px: int) -> Image.Image:
    out = subprocess.run(["rsvg-convert", "-w", str(px), "-h", str(px)], input=svg.encode(),
                         capture_output=True, check=True).stdout
    return Image.open(io.BytesIO(out)).convert("RGBA")

# only the symbol (without the background tile); scaled around the center so that it fits into the
# safe zone (circle 66 dp of 108 dp). Widest point ~212 of 256 -> 0.72.
SYMBOL = SVG.split('<rect width="512" height="512" rx="112" fill="url(#bg)"/>')[1].replace("</svg>", "")
def symbol_svg(scale: float, mono: bool = False) -> str:
    body = SYMBOL
    if mono:
        body = (body.replace('fill="#0b0d14"', 'fill="none"')
                    .replace("#0b0d14", "none"))
        for c in ("#ff4d6d", "#38bdf8", "#4ade80", "#9d4edd", "#4d7cff", "#f1f3f5", "#8d97b3"):
            body = body.replace(c, "#ffffff")
        # leave out connecting lines (they would run through the ring in the single-colour layer)
        body = re.sub(r"<g stroke=\"#ffffff\" stroke-opacity=\"\.45\".*?</g>", "", body, flags=re.S)
        body = re.sub(r'<circle cx="256" cy="256" r="86"[^>]*/>',
                      '<circle cx="256" cy="256" r="86" fill="none" stroke="#ffffff" stroke-width="14"/>', body)
    t = f'translate(256 256) scale({scale}) translate(-256 -256)'
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">'
            f'<g transform="{t}">{body}</g></svg>')

def save(img: Image.Image, path: Path):
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path, optimize=True)

full = {px: render(SVG, px) for px in (48, 72, 96, 144, 192, 512)}
for name, f in DENS.items():
    d = RES / f"mipmap-{name}"
    px = int(48 * f)
    save(full[px], d / "ic_launcher.png")
    # round: circle mask over the full icon
    big = render(SVG, px * 4)
    mask = Image.new("L", big.size, 0)
    ImageDraw.Draw(mask).ellipse((0, 0, big.size[0] - 1, big.size[1] - 1), fill=255)
    big.putalpha(Image.composite(big.getchannel("A"), Image.new("L", big.size, 0), mask))
    save(big.resize((px, px), Image.LANCZOS), d / "ic_launcher_round.png")
    ad = int(108 * f)
    save(render(symbol_svg(0.72), ad), d / "ic_launcher_foreground.png")
    save(render(symbol_svg(0.72, mono=True), ad), d / "ic_launcher_monochrome.png")
save(full[512], ROOT / "android" / "app" / "src" / "main" / "ic_launcher-playstore.png")
print("fertig")
