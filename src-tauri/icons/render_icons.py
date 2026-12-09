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
    k = SS
    S = 1024 * k
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([64 * k, 64 * k, 960 * k, 960 * k], 208 * k, fill=hexc("#1f2a2c") + (255,))
    ov = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    od = ImageDraw.Draw(ov)
    od.rounded_rectangle([224 * k, 480 * k, 800 * k, 544 * k], 32 * k, fill=(255, 255, 255, 31))
    od.rounded_rectangle([224 * k, 480 * k, 576 * k, 544 * k], 32 * k, fill=hexc("#8fdcb8") + (255,))
    img = Image.alpha_composite(img, ov)
    return img.resize((size, size), Image.LANCZOS)


def tray(size=32, color=(0, 0, 0)):
    k = 16 * size // 32 * SS // 2 or SS
    k = size * SS // 32
    S = 32 * k
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([3 * k, 13 * k, 29 * k, 19 * k], 3 * k, fill=color + (89,))
    d.rounded_rectangle([3 * k, 13 * k, 19 * k, 19 * k], 3 * k, fill=color + (255,))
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
