#!/usr/bin/env python3
"""Dibuja los template images del icono de estado (18 pt, @1x y @2x) en
app/src-tauri/icons/tray/. Negro sobre transparente: macOS los tiñe según el tema.

Uso: python3 scripts/iconos-estado.py   (requiere Pillow)
"""
from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "app/src-tauri/icons/tray"
SS = 16  # supermuestreo para el antialias


def bolt(dx=0.0):
    pts = [(10.5, 1), (3.5, 10), (8, 10), (7, 17), (14.5, 7.5), (10, 7.5)]
    return [("poly", [(x + dx, y) for x, y in pts])]


STATES = {
    "idle": bolt(),
    "running": bolt(-1.5) + [("circle", (15, 14.5, 2.6))],
    "paused": [("rect", (4, 3, 7.5, 15)), ("rect", (10.5, 3, 14, 15))],
    "attention": bolt(-2.5) + [("rect", (14.2, 1.5, 16.6, 11)), ("circle", (15.4, 14.6, 1.5))],
}


def draw(shapes, px):
    k = px * SS / 18
    img = Image.new("L", (px * SS,) * 2, 0)
    d = ImageDraw.Draw(img)
    for kind, g in shapes:
        if kind == "poly":
            d.polygon([(x * k, y * k) for x, y in g], fill=255)
        elif kind == "rect":
            d.rectangle([c * k for c in g], fill=255)
        else:
            x, y, r = g
            d.ellipse([(x - r) * k, (y - r) * k, (x + r) * k, (y + r) * k], fill=255)
    alpha = img.resize((px, px), Image.LANCZOS)
    out = Image.new("RGBA", (px, px), (0, 0, 0, 0))
    out.putalpha(alpha)
    return out


OUT.mkdir(parents=True, exist_ok=True)
for name, shapes in STATES.items():
    draw(shapes, 18).save(OUT / f"{name}.png")
    draw(shapes, 36).save(OUT / f"{name}@2x.png")
    print(OUT / f"{name}.png")
