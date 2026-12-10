"""Makes the "Carbon Red" skin from the built-in one.

    python tools/make_skin.py

Reads assets/skin/*.png and writes skins/Carbon Red/*.png: the navy metal
becomes dark carbon grey, the gold lines and the logo become red.  Green
stays green, because the program finds the lamps of the toggle buttons by
their green.
"""
import json
import os

import numpy as np
from PIL import Image

SRC = "assets/skin"
OUT = "skins/Carbon Red"
# colours of what the program draws itself (colors.json)
COLORS = {
    "text": "#ff5a48",
    "label": "#c8c8c8",
    "current": "#ffffff",
    "selected": "#5a1010",
    "frame": "#8a8a8a",
    "vis_low": "#7a1410",
    "vis_mid": "#ff3a2a",
    "vis_high": "#ffd0c0",
    "vis_peak": "#ffffff",
    "eq_low": "#ff5a48",
    "eq_high": "#ffd0c0",
}
PANELS = {"main", "eq", "pl", "radio"}


def recolor(img, panel):
    a = np.asarray(img.convert("RGBA")).astype(np.float32) / 255.0
    r, g, b, alpha = a[..., 0], a[..., 1], a[..., 2], a[..., 3]
    mx = np.maximum(np.maximum(r, g), b)
    mn = np.minimum(np.minimum(r, g), b)
    sat = np.where(mx > 0, (mx - mn) / np.maximum(mx, 1e-6), 0)
    lum = 0.30 * r + 0.59 * g + 0.11 * b

    # carbon: grey with a little warmth, darker and with more contrast than the navy
    k = np.clip(lum, 0, 1) ** 1.22
    if panel:
        k = np.where(k < 0.5, k * 0.86, k)
    out = np.stack([k * 1.03, k * 0.985, k * 0.97], -1)

    # gold and orange (lines, logo, close cross, seek handle) -> red
    warm = (r > g) & (g > b * 1.25) & (sat > 0.32) & (mx > 0.25)
    v = mx
    s2 = np.clip(sat * 1.15 + 0.15, 0, 1)
    # light gold keeps a light, rosy red; deep gold becomes deep red
    red = np.stack([v, v * (1 - s2) + v * 0.10 * (1 - s2), v * (1 - s2) * 1.05 + v * 0.06], -1)
    out = np.where(warm[..., None], red, out)

    # lamps and other green: untouched
    green = (g > r + 36 / 255) & (g > b + 36 / 255)
    out = np.where(green[..., None], a[..., :3], out)

    out = np.clip(out, 0, 1)
    res = np.dstack([out, alpha])
    return Image.fromarray((res * 255 + 0.5).astype(np.uint8), "RGBA")


def main():
    os.makedirs(OUT, exist_ok=True)
    with open(f"{OUT}/colors.json", "w", newline="\n") as f:
        json.dump(COLORS, f, indent=2)
        f.write("\n")
    for f in sorted(os.listdir(SRC)):
        if not f.endswith(".png"):
            continue
        name = f[:-4]
        img = recolor(Image.open(os.path.join(SRC, f)), name in PANELS)
        if name in PANELS:
            img = img.convert("RGB")
        img.save(os.path.join(OUT, f), optimize=True)
        print(f, img.size)


if __name__ == "__main__":
    main()
