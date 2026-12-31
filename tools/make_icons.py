#!/usr/bin/env python3
"""RBTimer Desktop — generate the app & tray icons from scratch with Pillow.

Design echoes the original favicon: dark rounded square, gradient clock ring,
a tilted hand, and a top button.

Usage: python3 make_icons.py [output-dir]   (default: ../src-tauri/icons)
"""
import math
import pathlib
import sys

from PIL import Image, ImageDraw

OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path(__file__).resolve().parent.parent / "src-tauri" / "icons"
OUT.mkdir(parents=True, exist_ok=True)

S = 2048  # supersample canvas for the app icon
ACCENT = (124, 139, 255)
ACCENT2 = (63, 214, 240)
BG = (10, 14, 26, 255)
HAND = (142, 155, 255, 255)
WHITE = (255, 255, 255, 255)


def gradient(size: int, c1, c2) -> Image.Image:
    g = Image.new("RGB", (64, 64))
    px = g.load()
    for y in range(64):
        for x in range(64):
            t = (x + y) / 126
            px[x, y] = tuple(round(c1[i] + (c2[i] - c1[i]) * t) for i in range(3))
    return g.resize((size, size), Image.BILINEAR).convert("RGBA")


def paste_gradient(img: Image.Image, mask: Image.Image) -> None:
    img.paste(gradient(img.width, ACCENT, ACCENT2), (0, 0), mask)


def make_app_icon() -> Image.Image:
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([0, 0, S - 1, S - 1], radius=int(S * 0.225), fill=BG)

    cx, cy = S // 2, int(S * 0.545)
    r = int(S * 0.33)
    rw = int(S * 0.062)

    # gradient ring
    ring_mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(ring_mask).ellipse([cx - r, cy - r, cx + r, cy + r], outline=255, width=rw)
    paste_gradient(img, ring_mask)

    # hand (tilted like the original favicon)
    ang = math.radians(38)
    hx = cx + int(math.sin(ang) * r * 0.74)
    hy = cy - int(math.cos(ang) * r * 0.74)
    d.line([cx, cy, hx, hy], fill=HAND, width=int(S * 0.052))
    rad = int(S * 0.027)
    d.ellipse([hx - rad, hy - rad, hx + rad, hy + rad], fill=WHITE)
    d.ellipse([cx - rad, cy - rad, cx + rad, cy + rad], fill=WHITE)

    # top button (gradient)
    bw, bh = int(S * 0.22), int(S * 0.05)
    bx, by = cx - bw // 2, int(S * 0.105)
    btn_mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(btn_mask).rounded_rectangle([bx, by, bx + bw, by + bh], radius=bh // 2, fill=255)
    paste_gradient(img, btn_mask)
    return img


def make_tray(color_ring, color_hand) -> Image.Image:
    T = 256
    img = Image.new("RGBA", (T, T), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    cx, cy = T // 2, int(T * 0.56)
    r = int(T * 0.34)
    rw = int(T * 0.115)
    d.ellipse([cx - r, cy - r, cx + r, cy + r], outline=color_ring, width=rw)
    ang = math.radians(38)
    hx = cx + int(math.sin(ang) * r * 0.72)
    hy = cy - int(math.cos(ang) * r * 0.72)
    d.line([cx, cy, hx, hy], fill=color_hand, width=int(T * 0.10))
    rad = int(T * 0.05)
    d.ellipse([hx - rad, hy - rad, hx + rad, hy + rad], fill=color_hand)
    d.ellipse([cx - rad, cy - rad, cx + rad, cy + rad], fill=color_hand)
    bw, bh = int(T * 0.24), int(T * 0.06)
    d.rounded_rectangle(
        [cx - bw // 2, int(T * 0.08), cx + bw // 2, int(T * 0.08) + bh],
        radius=bh // 2, fill=color_ring,
    )
    return img


def main() -> None:
    app = make_app_icon()
    app512 = app.resize((512, 512), Image.LANCZOS)
    app512.save(OUT / "icon.png")
    app.resize((256, 256), Image.LANCZOS).save(OUT / "128x128@2x.png")
    app.resize((128, 128), Image.LANCZOS).save(OUT / "128x128.png")
    app.resize((32, 32), Image.LANCZOS).save(OUT / "32x32.png")
    app512.save(OUT / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])

    make_tray((148, 163, 184, 255), (216, 222, 235, 255)).resize((32, 32), Image.LANCZOS).save(OUT / "tray-idle.png")
    make_tray((124, 139, 255, 255), WHITE).resize((32, 32), Image.LANCZOS).save(OUT / "tray-run.png")

    print("icons written to", OUT)


if __name__ == "__main__":
    main()
