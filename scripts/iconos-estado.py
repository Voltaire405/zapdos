#!/usr/bin/env python3
"""Dibuja el icono de estado (18 pt, @1x y @2x) en app/src-tauri/icons/tray/ a partir del
logo en color (icons/icon.png): no son template images, macOS no los tiñe. Cada estado marca
el logo: running = punto dorado, paused = atenuado con barra diagonal, attention = punto rojo.
Las marcas llevan un hueco transparente alrededor para leerse en barras claras y oscuras.

Uso: python3 scripts/iconos-estado.py   (requiere Pillow; termina comprobando la salida)
"""
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
LOGO = ROOT / "app/src-tauri/icons/icon.png"
OUT = ROOT / "app/src-tauri/icons/tray"
SS = 16  # supermuestreo para el antialias
GOLD = (244, 188, 53, 255)  # el rayo del logo (mediana de sus píxeles)
RED = (255, 59, 48, 255)
BAR = (170, 170, 176, 255)  # gris medio: se lee en barras claras y oscuras


def logo(size):
    """El logo recortado a su contenido, centrado en un cuadrado de `size` px."""
    img = Image.open(LOGO).convert("RGBA")
    img = img.crop(img.getbbox())
    side = max(img.size)
    square = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    square.paste(img, ((side - img.width) // 2, (side - img.height) // 2))
    return square.resize((size, size), Image.LANCZOS)


def dot(img, cx, cy, r, color, gap):
    """Un punto con un anillo transparente de `gap` alrededor (unidades de 18 pt)."""
    k = img.width / 18
    hole = Image.new("L", img.size, 0)
    ImageDraw.Draw(hole).ellipse([(cx - r - gap) * k, (cy - r - gap) * k, (cx + r + gap) * k, (cy + r + gap) * k], fill=255)
    img.putalpha(ImageChops.subtract(img.getchannel("A"), hole))
    ImageDraw.Draw(img).ellipse([(cx - r) * k, (cy - r) * k, (cx + r) * k, (cy + r) * k], fill=color)


def bar(img, gap):
    """Barra diagonal (↘) sobre el logo, con borde transparente."""
    k = img.width / 18
    line = [(3 * k, 3 * k), (15 * k, 15 * k)]
    hole = Image.new("L", img.size, 0)
    ImageDraw.Draw(hole).line(line, fill=255, width=round((2 + 2 * gap) * k))
    img.putalpha(ImageChops.subtract(img.getchannel("A"), hole))
    ImageDraw.Draw(img).line(line, fill=BAR, width=round(2 * k))


def dim(img, factor):
    img.putalpha(img.getchannel("A").point(lambda a: round(a * factor)))


def draw(state, px):
    img = logo(px * SS)
    if state == "running":
        dot(img, 14.5, 14.5, 3.2, GOLD, 1)
    elif state == "paused":
        dim(img, 0.45)
        bar(img, 1)
    elif state == "attention":
        dot(img, 14.5, 3.5, 3.2, RED, 1)
    return img.resize((px, px), Image.LANCZOS)


STATES = ["idle", "running", "paused", "attention"]

OUT.mkdir(parents=True, exist_ok=True)
for name in STATES:
    draw(name, 18).save(OUT / f"{name}.png")
    draw(name, 36).save(OUT / f"{name}@2x.png")
    print(OUT / f"{name}.png")

# Comprobación: tamaños de 18 pt, en color (no template) y un dibujo distinto por estado.
for px, suffix in [(18, ""), (36, "@2x")]:
    imgs = [Image.open(OUT / f"{n}{suffix}.png") for n in STATES]
    for n, im in zip(STATES, imgs):
        assert im.size == (px, px) and im.mode == "RGBA", (n, im.size, im.mode)
        gold = [p for p in im.get_flattened_data() if p[3] > 100 and p[0] - p[2] > 100]
        assert gold, f"{n}{suffix} no está en color"  # el rayo dorado
    for i in range(len(imgs)):
        for j in range(i + 1, len(imgs)):
            diff = ImageChops.difference(imgs[i], imgs[j]).getbbox()
            assert diff, f"{STATES[i]} y {STATES[j]} son iguales a {px} px"
