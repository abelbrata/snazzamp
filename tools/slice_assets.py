"""Cuts assets/layout-empty.png and assets/Slider-Handles.png into the pieces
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
