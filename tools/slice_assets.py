"""Cuts assets/layout-empty.png, layout-radio.png and the two sprite sheets into the pieces
that the app embeds (assets/skin/*.png).  Run:  python tools/slice_assets.py"""
from pathlib import Path
from PIL import Image
import numpy as np

root = Path(__file__).resolve().parent.parent / "assets"
out = root / "skin"
out.mkdir(exist_ok=True)

layout = Image.open(root / "layout-empty.png").convert("RGB")
W = layout.width
# the three windows, stacked in the layout picture
for name, y0, y1 in (("main", 0, 421), ("eq", 421, 842), ("pl", 842, 1576)):
    layout.crop((0, y0, W, y1)).save(out / f"{name}.png", optimize=True)
# app icon: the bolt logo of the main window
layout.crop((901, 320, 971, 390)).resize((64, 64), Image.LANCZOS).save(out / "icon.png")

# slider handles: split the sheet on fully transparent columns
sheet = Image.open(root / "Slider-Handles.png").convert("RGBA")
alpha = np.asarray(sheet)[:, :, 3]
cols = np.where((alpha > 40).sum(axis=0) > 3)[0]
runs, start, prev = [], cols[0], cols[0]
for x in cols[1:]:
    if x - prev > 30:
        runs.append((start, prev)); start = x
    prev = x
runs.append((start, prev))
names = ["handle_seek", "handle_vol", "handle_eq", "handle_scroll"]
assert len(runs) == len(names), runs
for name, (x0, x1) in zip(names, runs):
    rows = np.where((alpha[:, x0:x1 + 1] > 40).sum(axis=1) > 3)[0]
    box = (int(x0), int(rows[0]), int(x1) + 1, int(rows[-1]) + 1)
    piece = sheet.crop(box)
    # 4x smaller is still far above the size on screen
    piece = piece.resize((piece.width // 4, piece.height // 4), Image.LANCZOS)
    piece.save(out / f"{name}.png")
    print(name, box, piece.size)

# icon of the exe files (Explorer, shortcuts)
logo = layout.crop((901, 320, 971, 390)).resize((256, 256), Image.LANCZOS)
logo.save(out / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])

# ---- radio window: the panel, and its buttons from a transparent sheet
radio = Image.open(root / "layout-radio.png").convert("RGB").resize((W, 734), Image.LANCZOS)
radio.save(out / "radio.png", optimize=True)

sheet = Image.open(root / "buttons-radio.png").convert("RGBA")
alpha = np.asarray(sheet)[:, :, 3] > 40


def runs_of(mask, gap):
    idx = np.where(mask)[0]
    res, start, prev = [], idx[0], idx[0]
    for v in idx[1:]:
        if v - prev > gap:
            res.append((int(start), int(prev) + 1)); start = v
        prev = v
    res.append((int(start), int(prev) + 1))
    return res


rows = runs_of(alpha.sum(axis=1) > 3, 12)
names = [
    ["search", "country", "genre", "favorites", "play", "add", "addall"],
    ["search_down", "country_down", "genre_down", "favorites_down", "play_down", "add_down", "addall_down"],
    ["menu", "min", "close", "menu_down", "min_down", "close_down"],
    ["radio_off", "radio_on"],
]
assert len(rows) == len(names), rows
for (y0, y1), row_names in zip(rows, names):
    cols = runs_of(alpha[y0:y1].sum(axis=0) > 3, 12)
    assert len(cols) == len(row_names), (cols, row_names)
    for (x0, x1), name in zip(cols, row_names):
        if name.endswith("_down") and name != "favorites_down" or name == "min":
            continue  # pressed buttons are drawn by the program; only the FAVORITES toggle needs its own picture
        piece = sheet.crop((x0, y0, x1, y1))
        piece = piece.resize((piece.width // 2, piece.height // 2), Image.LANCZOS)
        piece.save(out / f"rb_{name}.png")
        print("rb_" + name, (x0, y0, x1, y1), piece.size)
