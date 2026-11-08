#!/usr/bin/env python3
"""Dibuja el icono de estado (18 pt, @1x y @2x) en app/src-tauri/icons/tray/ a partir del rayo
del logo (icons/icon.png), sin el marco grafito. Son template images: negro con alfa, que
macOS tiñe según la barra. Por eso cada estado se distingue por forma o posición, no por color:
idle = el rayo; running = punto pequeño abajo a la derecha; paused = rayo atenuado con barra
diagonal; attention = punto grande arriba a la izquierda. Las marcas llevan un hueco transparente
alrededor para no fundirse con el rayo. El logo en color sigue siendo el icono de la app.

También deja la lámina de revisión target/capturas/iconos-estado.png: los cuatro estados sobre
una barra clara y otra oscura, teñidos como lo haría macOS.

Uso: python3 scripts/iconos-estado.py   (requiere Pillow; termina comprobando la salida)
"""
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
LOGO = ROOT / "app/src-tauri/icons/icon.png"
OUT = ROOT / "app/src-tauri/icons/tray"
SHEET = ROOT / "target/capturas/iconos-estado.png"
SS = 16  # supermuestreo para el antialias


def bolt(size):
    """La silueta del rayo (alfa) centrada en un cuadrado de `size` px. El rayo es lo dorado:
    rojo muy por encima del azul; el marco grafito es gris (rojo ≈ azul) y queda fuera."""
    img = Image.open(LOGO).convert("RGBA")
    r, _, b, a = img.split()
    gold = ImageChops.multiply(ImageChops.subtract(r, b).point(lambda v: 255 if v > 60 else 0), a)
    # El cepillado del metal deja huecos: un desenfoque y un umbral dejan el contorno limpio,
    # y el antialias sale al reducir.
    mask = gold.filter(ImageFilter.GaussianBlur(3)).point(lambda v: 255 if v > 100 else 0)
    mask = mask.crop(mask.getbbox())
    side = max(mask.size)
    square = Image.new("L", (side, side), 0)
    square.paste(mask, ((side - mask.width) // 2, (side - mask.height) // 2))
    return square.resize((size, size), Image.LANCZOS)


def dot(alpha, cx, cy, r, gap):
    """Un punto con un anillo transparente de `gap` alrededor (unidades de 18 pt)."""
    k = alpha.width / 18
    hole = Image.new("L", alpha.size, 0)
    ImageDraw.Draw(hole).ellipse([(cx - r - gap) * k, (cy - r - gap) * k, (cx + r + gap) * k, (cy + r + gap) * k], fill=255)
    alpha = ImageChops.subtract(alpha, hole)
    ImageDraw.Draw(alpha).ellipse([(cx - r) * k, (cy - r) * k, (cx + r) * k, (cy + r) * k], fill=255)
    return alpha


def bar(alpha, gap):
    """Barra diagonal (↘) sobre el rayo, con borde transparente."""
    k = alpha.width / 18
    line = [(3 * k, 3 * k), (15 * k, 15 * k)]
    hole = Image.new("L", alpha.size, 0)
    ImageDraw.Draw(hole).line(line, fill=255, width=round((2 + 2 * gap) * k))
    alpha = ImageChops.subtract(alpha, hole)
    ImageDraw.Draw(alpha).line(line, fill=255, width=round(2 * k))
    return alpha


def draw(state, px):
    alpha = bolt(px * SS)
    if state == "running":
        alpha = dot(alpha, 15, 15, 2.2, 1)
    elif state == "paused":
        alpha = bar(alpha.point(lambda a: round(a * 0.45)), 1)
    elif state == "attention":
        alpha = dot(alpha, 3.5, 3.5, 3, 1)
    img = Image.new("RGBA", alpha.size, (0, 0, 0, 0))
    img.putalpha(alpha)
    return img.resize((px, px), Image.LANCZOS)


STATES = ["idle", "running", "paused", "attention"]

OUT.mkdir(parents=True, exist_ok=True)
for name in STATES:
    draw(name, 18).save(OUT / f"{name}.png")
    draw(name, 36).save(OUT / f"{name}@2x.png")
    print(OUT / f"{name}.png")

# Marca de agua de la interfaz: el rayo solo, 256 px, como máscara (`#root::before` en style.css).
MARCA = ROOT / "app/ui/src/rayo.png"
marca = Image.new("RGBA", (256, 256), (0, 0, 0, 0))
marca.putalpha(bolt(256))
marca.save(MARCA)
print(MARCA)

# Comprobación: tamaños de 18 pt, monocromos (template: solo negro con alfa) y un dibujo
# distinto por estado.
for px, suffix in [(18, ""), (36, "@2x")]:
    imgs = [Image.open(OUT / f"{n}{suffix}.png") for n in STATES]
    for n, im in zip(STATES, imgs):
        assert im.size == (px, px) and im.mode == "RGBA", (n, im.size, im.mode)
        colored = [p for p in im.get_flattened_data() if p[3] > 0 and p[:3] != (0, 0, 0)]
        assert not colored, f"{n}{suffix} no es monocromo"
        assert im.getchannel("A").getbbox(), f"{n}{suffix} está vacío"
    for i in range(len(imgs)):
        for j in range(i + 1, len(imgs)):
            diff = ImageChops.difference(imgs[i], imgs[j]).getbbox()
            assert diff, f"{STATES[i]} y {STATES[j]} son iguales a {px} px"

# Lámina: @2x ampliado ×4, teñido como lo hace macOS (negro en barra clara, blanco en oscura).
SCALE, PAD = 4, 24
cell = 36 * SCALE
sheet = Image.new("RGB", (PAD + len(STATES) * (cell + PAD), 2 * (cell + 2 * PAD)))
for row, (bg, fg) in enumerate([((236, 236, 236), (0, 0, 0)), ((40, 40, 42), (255, 255, 255))]):
    y = row * (cell + 2 * PAD)
    sheet.paste(bg, (0, y, sheet.width, y + cell + 2 * PAD))
    for i, name in enumerate(STATES):
        alpha = Image.open(OUT / f"{name}@2x.png").getchannel("A").resize((cell, cell), Image.NEAREST)
        sheet.paste(fg, (PAD + i * (cell + PAD), y + PAD), alpha)
SHEET.parent.mkdir(parents=True, exist_ok=True)
sheet.save(SHEET)
print(SHEET)
