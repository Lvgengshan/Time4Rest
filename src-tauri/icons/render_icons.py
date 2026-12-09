#!/usr/bin/env python3
"""Rasterise app-icon.svg / tray.svg geometry into Tauri icon PNGs (needs Pillow).
Geometry mirrors the SVG sources 1:1. Run: python3 render_icons.py, then
`npx tauri icon src-tauri/icons/app-icon.png` is NOT required (icns/ico built here)."""
import os
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
SS = 4


def lerp(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def hexc(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))


def app(size=1024):
    S = 1024 * SS
    k = SS
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    # background gradient clipped to rounded square
    bg = Image.new("RGBA", (S, S))
    top, bot = hexc("#26353a"), hexc("#162024")
    d = ImageDraw.Draw(bg)
    for y in range(S):
        d.line([(0, y), (S, y)], fill=lerp(top, bot, y / S) + (255,))
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([64 * k, 64 * k, 960 * k, 960 * k], 200 * k, fill=255)
    img.paste(bg, (0, 0), mask)
    ov = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(ov)
    # track
    d.rounded_rectangle([192 * k, 224 * k, 832 * k, 264 * k], 20 * k, fill=(255, 255, 255, 26))
    # progress gradient
    w, h = 440 * k, 40 * k
    g = Image.new("RGBA", (w, h))
    gd = ImageDraw.Draw(g)
    stops = [(0, hexc("#7fe6b8")), (.5, hexc("#b6e48c")), (1, hexc("#f3cb69"))]
    # gradient spans the element width (objectBoundingBox)
    for x in range(w):
        t = x / (w - 1)
        c = lerp(stops[0][1], stops[1][1], t / .5) if t < .5 else lerp(stops[1][1], stops[2][1], (t - .5) / .5)
        gd.line([(x, 0), (x, h)], fill=c + (255,))
    m = Image.new("L", (w, h), 0)
    ImageDraw.Draw(m).rounded_rectangle([0, 0, w - 1, h - 1], 20 * k, fill=255)
    prog = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    prog.paste(g, (192 * k, 224 * k), m)
    # rings
    def ring(r, sw, a):
        d.ellipse([(512 - r - sw / 2) * k, (600 - r - sw / 2) * k, (512 + r + sw / 2) * k, (600 + r + sw / 2) * k],
                  outline=(127, 230, 184, a), width=round(sw * k))
    ring(210, 24, round(.18 * 255))
    ring(140, 24, round(.4 * 255))
    d.ellipse([(512 - 70) * k, (600 - 70) * k, (512 + 70) * k, (600 + 70) * k], fill=(127, 230, 184, 255))
    img = Image.alpha_composite(Image.alpha_composite(img, ov), prog)
    return img.resize((size, size), Image.LANCZOS)


def tray(size=32, color=(0, 0, 0)):
    scale = 16 * SS * size // 32
    S = size * scale // size * 1
    S = 32 * scale // 1
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    k = scale
    d.rounded_rectangle([3 * k, 5 * k, 29 * k, 9 * k], 2 * k, fill=color + (89,))
    d.rounded_rectangle([3 * k, 5 * k, 20 * k, 9 * k], 2 * k, fill=color + (255,))
    r, sw = 7, 2.2
    d.ellipse([(16 - r - sw / 2) * k, (21 - r - sw / 2) * k, (16 + r + sw / 2) * k, (21 + r + sw / 2) * k],
              outline=color + (140,), width=round(sw * k))
    d.ellipse([13 * k, 18 * k, 19 * k, 24 * k], fill=color + (255,))
    return img.resize((size, size), Image.LANCZOS)


def main():
    a = app(1024)
    a.save(os.path.join(HERE, "app-icon.png"))
    a.resize((512, 512), Image.LANCZOS).save(os.path.join(HERE, "icon.png"))
    a.resize((128, 128), Image.LANCZOS).save(os.path.join(HERE, "128x128.png"))
    a.resize((256, 256), Image.LANCZOS).save(os.path.join(HERE, "128x128@2x.png"))
    a.resize((32, 32), Image.LANCZOS).save(os.path.join(HERE, "32x32.png"))
    a.save(os.path.join(HERE, "icon.ico"), sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
    tray(32).save(os.path.join(HERE, "tray.png"))               # macOS template (used by tray.rs)
    tray(64).save(os.path.join(HERE, "tray@2x.png"))            # retina variant
    # Windows: coloured-friendly light glyph for dark taskbars
    tray(32, (240, 244, 242)).save(os.path.join(HERE, "tray-windows.png"))
    # icns via iconutil
    import subprocess, tempfile, shutil
    tmp = tempfile.mkdtemp(suffix=".iconset")
    for s in (16, 32, 128, 256, 512):
        a.resize((s, s), Image.LANCZOS).save(f"{tmp}/icon_{s}x{s}.png")
        a.resize((s * 2, s * 2), Image.LANCZOS).save(f"{tmp}/icon_{s}x{s}@2x.png")
    subprocess.run(["iconutil", "-c", "icns", tmp, "-o", os.path.join(HERE, "icon.icns")], check=True)
    shutil.rmtree(tmp)


if __name__ == "__main__":
    main()
