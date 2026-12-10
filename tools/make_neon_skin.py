"""Draws the "Neon Grid" skin from nothing: a dark head-up display with thin
glowing lines, cut corners and outline buttons.

    python tools/make_neon_skin.py

Writes skins/Neon Grid/*.png.  Every position comes from src/skin.rs; this
script only decides how things look.  Rules it has to keep:
  - lamps are green (the program finds and darkens them by their green),
  - the words "mono" / "stereo" are grey on a dark ground (the program lights them),
  - display areas stay black, the sides of the lists stay plain (they stretch),
  - column 390 of the player's title bar and column 356 of the radio's are
    plain (the program repeats them), and the ground is one flat colour.
"""
import math
import json
import os

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

OUT = "skins/Neon Grid"
# colours of what the program draws itself (colors.json)
COLORS = {
    "text": "#35e8ff",
    "label": "#9fb4d8",
    "current": "#ffffff",
    "selected": "#5a1466",
    "frame": "#22d4ee",
    "vis_low": "#18c8ff",
    "vis_mid": "#7a6bff",
    "vis_high": "#ff3cc8",
    "vis_peak": "#e8f6ff",
    "eq_low": "#35e8ff",
    "eq_high": "#ff3cc8",
}
SS = 3  # drawn three times as large, then scaled down, for smooth edges
W = 998

BASE = (7, 11, 18)
DISPLAY = (0, 2, 4)
CY = (40, 220, 255)
CY_DIM = (20, 120, 150)
CY_FAINT = (16, 58, 76)
MAG = (255, 60, 200)
WHITE = (232, 250, 255)
GREEN = (40, 255, 90)
WORD = (122, 130, 140)
FONT = "C:/Windows/Fonts/bahnschrift.ttf"


def font(px, weight="SemiBold"):
    try:
        f = ImageFont.truetype(FONT, int(px * SS))
        try:
            f.set_variation_by_name(weight)
        except Exception:
            pass
        return f
    except OSError:
        return ImageFont.load_default()


class Art:
    """A dark base layer and a layer of light that glows."""

    def __init__(self, w, h, ground=BASE):
        self.w, self.h = w, h
        self.base = Image.new("RGBA", (w * SS, h * SS), ground + (255,) if ground else (0, 0, 0, 0))
        self.neon = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
        self.db = ImageDraw.Draw(self.base)
        self.dn = ImageDraw.Draw(self.neon)

    @staticmethod
    def pts(points):
        return [(x * SS, y * SS) for x, y in points]

    def fill(self, points, color, glow=False):
        (self.dn if glow else self.db).polygon(self.pts(points), fill=color)

    def box(self, l, t, r, b, color, glow=False):
        (self.dn if glow else self.db).rectangle([l * SS, t * SS, r * SS - 1, b * SS - 1], fill=color)

    def line(self, points, color, w=2.0, closed=False, glow=True):
        p = self.pts(points)
        if closed:
            p = p + [p[0], p[1]]
        (self.dn if glow else self.db).line(p, fill=color, width=max(1, round(w * SS)), joint="curve")

    def text(self, x, y, s, px, color, spacing=0.0, anchor="l", weight="SemiBold", glow=True):
        """Text with its vertical middle at y.  anchor: l, m or r."""
        f = font(px, weight)
        widths = [f.getlength(ch) for ch in s]
        total = sum(widths) + spacing * SS * (len(s) - 1)
        x0 = x * SS - (total if anchor == "r" else total / 2 if anchor == "m" else 0)
        d = self.dn if glow else self.db
        for ch, cw in zip(s, widths):
            d.text((x0, y * SS), ch, font=f, fill=color, anchor="lm")
            x0 += cw + spacing * SS
        return total / SS

    def done(self, alpha=False):
        glow = self.neon.filter(ImageFilter.GaussianBlur(3.2 * SS))
        wide = self.neon.filter(ImageFilter.GaussianBlur(9 * SS))
        if alpha:
            out = Image.new("RGBA", self.base.size, (0, 0, 0, 0))
            out = Image.alpha_composite(out, wide.point(lambda v: v * 0.35))
            out = Image.alpha_composite(out, glow.point(lambda v: v * 0.8))
            out = Image.alpha_composite(out, self.base)
            out = Image.alpha_composite(out, self.neon)
            return out.resize((self.w, self.h), Image.LANCZOS)
        out = self.base.convert("RGB")
        black = Image.new("RGBA", self.base.size, (0, 0, 0, 255))
        for layer, k in ((wide, 0.45), (glow, 0.85)):
            lit = Image.alpha_composite(black, layer).convert("RGB").point(lambda v, k=k: int(v * k))
            out = ImageChops.screen(out, lit)
        out = Image.alpha_composite(out.convert("RGBA"), self.neon).convert("RGB")
        return out.resize((self.w, self.h), Image.LANCZOS)


def cut(l, t, r, b, c=8, corners="tl br"):
    """A rectangle with the named corners cut off."""
    p = []
    p += [(l, t + c), (l + c, t)] if "tl" in corners else [(l, t)]
    p += [(r - c, t), (r, t + c)] if "tr" in corners else [(r, t)]
    p += [(r, b - c), (r - c, b)] if "br" in corners else [(r, b)]
    p += [(l + c, b), (l, b - c)] if "bl" in corners else [(l, b)]
    return p


def frame(a, h, title, bar=54, lead=None):
    """Outer border, corner brackets and the title bar that every window has."""
    w = a.w
    a.line([(1, 1), (w - 1, 1), (w - 1, h - 1), (1, h - 1)], CY_FAINT, 2, closed=True, glow=False)
    n = 26
    for (x, y, dx, dy) in ((2, 2, 1, 1), (w - 2, 2, -1, 1), (2, h - 2, 1, -1), (w - 2, h - 2, -1, -1)):
        a.line([(x + dx * n, y), (x, y), (x, y + dy * n)], CY, 2.4)
    a.line([(10, bar), (w - 10, bar)], CY_FAINT, 1.4, glow=False)
    mid = bar / 2 + 1
    # slanted stripes left of the title
    x = 70 if lead is None else lead
    while x < 330:
        a.fill([(x + 8, mid - 8), (x + 16, mid - 8), (x + 8, mid + 8), (x, mid + 8)], CY_DIM, glow=True)
        x += 15
    a.line([(336, mid), (346, mid)], CY, 2)
    tw = a.text(410, mid, title, 27, WHITE, spacing=5.5, weight="Bold")
    x0 = 410 + tw + 22
    a.line([(x0, mid), (872, mid)], CY_DIM, 1.6)
    for k in range(int((872 - x0) // 26)):
        a.line([(x0 + k * 26, mid - 5), (x0 + k * 26, mid + 5)], CY_DIM, 1.4)
    a.box(872, mid - 4, 880, mid + 4, CY, glow=True)


def tb_min(a, r):
    l, t, rr, b = r
    a.line([(l + 9, b - 12), (rr - 9, b - 12)], CY, 2.6)


def tb_shade(a, r):
    l, t, rr, b = r
    cx, cy = (l + rr) / 2, (t + b) / 2
    a.line(cut(cx - 9, cy - 8, cx + 9, cy + 8, 4, "tr bl"), CY, 2, closed=True)


def tb_close(a, r, color=MAG):
    l, t, rr, b = r
    cx, cy = (l + rr) / 2, (t + b) / 2
    a.line([(cx - 9, cy - 9), (cx + 9, cy + 9)], color, 2.8)
    a.line([(cx - 9, cy + 9), (cx + 9, cy - 9)], color, 2.8)


def tb_menu(a, r):
    l, t, rr, b = r
    cx, cy = (l + rr) / 2, (t + b) / 2
    hexagon(a, cx, cy, 13, CY, 2)
    a.box(cx - 3, cy - 3, cx + 3, cy + 3, CY, glow=True)


def hexagon(a, cx, cy, rad, color, w=2.0, fill=None, turn=30):
    p = [(cx + rad * math.cos(math.radians(turn + 60 * k)), cy + rad * math.sin(math.radians(turn + 60 * k))) for k in range(6)]
    if fill:
        a.fill(p, fill)
    a.line(p, color, w, closed=True)


def display(a, l, t, r, b, c=10, corners="tl br"):
    """A black screen with a thin frame; the area inside l,t,r,b stays empty."""
    p = cut(l - 7, t - 7, r + 7, b + 7, c, corners)
    a.fill(p, DISPLAY)
    a.line(p, CY_DIM, 1.8, closed=True)


def button(a, r, c=8, corners="tl br", color=CY, w=2.0, face=(10, 18, 28)):
    l, t, rr, b = r
    p = cut(l + 2, t + 2, rr - 2, b - 2, c, corners)
    a.fill(p, face)
    a.line(p, color, w, closed=True)


def lamp(a, led):
    """A green bar inside the lamp's box."""
    l, t, r, b = led
    a.box(l + 5, t + 3, l + 11, b - 3, GREEN, glow=True)


def icon(a, r, kind, color=CY):
    l, t, rr, b = r
    cx, cy = (l + rr) / 2, (t + b) / 2
    u = 13
    tri_r = [(cx - u * 0.7, cy - u), (cx + u * 0.9, cy), (cx - u * 0.7, cy + u)]
    if kind == "play":
        a.fill(tri_r, color, glow=True)
    elif kind == "pause":
        a.box(cx - 11, cy - u, cx - 4, cy + u, color, glow=True)
        a.box(cx + 4, cy - u, cx + 11, cy + u, color, glow=True)
    elif kind == "stop":
        a.line([(cx - 11, cy - 11), (cx + 11, cy - 11), (cx + 11, cy + 11), (cx - 11, cy + 11)], color, 3, closed=True)
    elif kind == "next":
        a.fill([(cx - 13, cy - u), (cx + 5, cy), (cx - 13, cy + u)], color, glow=True)
        a.box(cx + 8, cy - u, cx + 13, cy + u, color, glow=True)
    elif kind == "prev":
        a.fill([(cx + 13, cy - u), (cx - 5, cy), (cx + 13, cy + u)], color, glow=True)
        a.box(cx - 13, cy - u, cx - 8, cy + u, color, glow=True)
    elif kind == "eject":
        a.fill([(cx - 14, cy + 3), (cx, cy - 13), (cx + 14, cy + 3)], color, glow=True)
        a.box(cx - 14, cy + 8, cx + 14, cy + 13, color, glow=True)


def logo(a, cx, cy, rad):
    """The mark of this skin: a hexagon with a bolt through it."""
    hexagon(a, cx, cy, rad, CY, 2.6, fill=(9, 20, 30))
    hexagon(a, cx, cy, rad * 0.74, CY_DIM, 1.2)
    k = rad / 30
    bolt = [(4, -22), (-11, 3), (-1, 3), (-5, 22), (11, -4), (1, -4)]
    a.fill([(cx + x * k, cy + y * k) for x, y in bolt], MAG, glow=True)


def small(a, x, y, s, color=CY_DIM, anchor="l", px=12.5):
    a.text(x, y, s, px, color, spacing=2.2, anchor=anchor, weight="Regular", glow=False)


def ruler(a, x0, x1, y, step=12, long_every=5, up=True):
    a.line([(x0, y), (x1, y)], CY_FAINT, 1.2, glow=False)
    k = 0
    x = x0
    while x <= x1 + 0.1:
        n = 7 if k % long_every == 0 else 3
        a.line([(x, y), (x, y - n if up else y + n)], CY_FAINT if k % long_every else CY_DIM, 1.2, glow=False)
        x += step
        k += 1


# ------------------------------------------------------------------ player
def make_main():
    h = 421
    a = Art(W, h)
    frame(a, h, "SNAZZAMP")
    tb_menu(a, (12, 8, 54, 46))
    tb_min(a, (892, 8, 925, 48))
    tb_shade(a, (926, 8, 958, 48))
    tb_close(a, (959, 8, 994, 48))

    # clock + visualizer: one screen
    display(a, 39, 82, 370, 230, 14)
    for x in range(54, 359, 19):
        for y in range(160, 226, 11):
            a.box(x, y, x + 1.3, y + 1.3, (14, 44, 58))
    a.line([(32, 150), (40, 150)], CY_DIM, 1.6)
    a.line([(369, 150), (377, 150)], CY_DIM, 1.6)
    small(a, 39, 66, "TIME // SPECTRUM")
    # title
    display(a, 393, 86, 960, 127, 10, "tr bl")
    small(a, 393, 66, "NOW PLAYING")
    small(a, 960, 66, "CH-01", anchor="r")
    # kbps, kHz
    display(a, 392, 148, 459, 184, 6, "tl")
    display(a, 557, 148, 608, 184, 6, "tl")
    # the words the program lights
    a.text(823, 168, "mono", 23, WORD, spacing=1.5, anchor="m", glow=False)
    a.text(918, 168, "stereo", 23, WORD, spacing=1.5, anchor="m", glow=False)

    # volume and balance: slots the program fills
    small(a, 393, 207, "VOLUME")
    small(a, 652, 207, "BALANCE")
    a.line([(390, 220), (630, 220), (630, 233), (390, 233)], CY_FAINT, 1.4, closed=True, glow=False)
    a.line([(650, 220), (775, 220), (775, 233), (650, 233)], CY_FAINT, 1.4, closed=True, glow=False)
    a.line([(712.5, 235), (712.5, 240)], CY_DIM, 1.4, glow=False)

    for r, led, word in (((793, 209, 872, 245), (804, 216, 828, 238), "EQ"), ((881, 209, 959, 245), (889, 216, 913, 238), "PL")):
        button(a, r, 7)
        lamp(a, led)
        a.text(r[0] + 51, 227.5, word, 22, WHITE, spacing=2, anchor="m", weight="Bold")

    # seek: a long slot with a ruler under it
    a.fill(cut(58, 268, 960, 286, 6, "tl br"), DISPLAY)
    a.line(cut(58, 268, 960, 286, 6, "tl br"), CY_DIM, 1.6, closed=True)
    ruler(a, 64, 954, 296, step=17.8, up=True)

    for r, kind in (
        ((56, 318, 133, 380), "prev"),
        ((141, 318, 216, 380), "play"),
        ((224, 318, 300, 380), "pause"),
        ((309, 318, 385, 380), "stop"),
        ((391, 318, 469, 380), "next"),
        ((494, 320, 574, 378), "eject"),
    ):
        button(a, r, 11)
        icon(a, r, kind, WHITE if kind == "play" else CY)
    a.line([(481.5, 326), (481.5, 372)], CY_FAINT, 1.4, glow=False)

    button(a, (601, 326, 758, 372), 9)
    lamp(a, (611, 334, 636, 356))
    a.text(693, 349.5, "SHUFFLE", 22, WHITE, spacing=2.4, anchor="m", weight="Bold")
    button(a, (767, 326, 861, 372), 9)
    lamp(a, (776, 334, 801, 356))
    a.text(826, 349.5, "RPT", 22, WHITE, spacing=2.4, anchor="m", weight="Bold")

    logo(a, 936.5, 354, 31)

    small(a, 58, 402, "SNZ-01  //  AUDIO CORE  //  44.1 KHZ")
    ruler(a, 600, 880, 406, step=8, up=True)
    return a.done()


# --------------------------------------------------------------- equalizer
EQ_X = [97.5, 308.0, 373.0, 438.0, 504.0, 569.0, 634.5, 699.0, 765.0, 830.0, 896.0]


def make_eq():
    h = 421
    a = Art(W, h)
    frame(a, h, "EQUALIZER", lead=30)
    tb_shade(a, (924, 8, 957, 46))
    tb_close(a, (959, 8, 994, 46))

    button(a, (50, 64, 137, 107), 8)
    lamp(a, (58, 72, 82, 95))
    a.text(104, 86, "ON", 23, WHITE, spacing=2.4, anchor="m", weight="Bold")
    button(a, (146, 64, 258, 107), 8)
    lamp(a, (154, 72, 178, 95))
    a.text(214, 86, "AUTO", 23, WHITE, spacing=2.4, anchor="m", weight="Bold")

    display(a, 315, 62, 718, 127, 8, "tl br")
    a.line([(318, 96), (715, 96)], (18, 70, 90), 1.2, glow=False)
    for k in range(10):
        x = 320 + k * (711 - 320) / 9
        a.line([(x, 66), (x, 124)], (10, 34, 46), 1.2, glow=False)
    button(a, (786, 65, 946, 107), 8)
    a.text(866, 86.5, "PRESETS", 22, WHITE, spacing=2.6, anchor="m", weight="Bold")

    top, bottom = 145, 356
    marks = ((166, "+12 dB"), (250.5, "0 dB"), (335, "-12 dB"))
    for y, word in marks:
        a.text(203, y, word, 17, CY, spacing=1.2, anchor="m", weight="SemiBold")
        a.line([(140, y), (160, y)], CY_DIM, 1.4, glow=False)
        a.line([(246, y), (266, y)], CY_DIM, 1.4, glow=False)
    for i, x in enumerate(EQ_X):
        a.fill(cut(x - 5, top, x + 5, bottom, 4, "tl tr bl br"), DISPLAY)
        a.line(cut(x - 5, top, x + 5, bottom, 4, "tl tr bl br"), CY_DIM, 1.5, closed=True)
        for y, _ in marks:
            n = 9
            a.line([(x - 14 - n, y), (x - 14, y)], CY_DIM, 1.4, glow=False)
            a.line([(x + 14, y), (x + 14 + n, y)], CY_DIM, 1.4, glow=False)
        for y in (187, 208, 229, 272, 293, 314):
            a.line([(x - 18, y), (x - 14, y)], CY_FAINT, 1.2, glow=False)
            a.line([(x + 14, y), (x + 18, y)], CY_FAINT, 1.2, glow=False)
        word = "PREAMP" if i == 0 else ("70", "180", "320", "600", "1K", "3K", "6K", "12K", "14K", "16K")[i - 1]
        a.text(x, 383, word, 20, WHITE, spacing=1.6, anchor="m", weight="SemiBold")
    return a.done()


# ---------------------------------------------------------------- playlist
def grip(a, r):
    l, t, rr, b = r
    for k in range(4):
        d = 12 + k * 11
        a.line([(rr - 8 - d, b - 10), (rr - 8, b - 10 - d)], CY if k == 3 else CY_DIM, 2)


def make_pl():
    h = 734
    a = Art(W, h)
    frame(a, h, "PLAYLIST", lead=30)
    tb_shade(a, (924, 8, 957, 46))
    tb_close(a, (959, 8, 994, 46))

    # the list; its long sides are plain because the window stretches there
    p = cut(30, 63, 970, 602, 14, "tl br")
    a.fill(p, DISPLAY)
    a.line(p, CY_DIM, 1.8, closed=True)
    a.line([(30, 86), (30, 63 + 14), (44, 63), (120, 63)], CY, 2.4)
    a.line([(970, 580), (970, 588), (956, 602), (880, 602)], CY, 2.4)

    for r, word in (((38, 616, 128, 681), "ADD"), ((144, 616, 233, 681), "REM"), ((250, 616, 339, 681), "SEL"), ((356, 616, 445, 681), "MISC")):
        button(a, r, 10)
        a.text((r[0] + r[2]) / 2, 649, word, 24, WHITE, spacing=2.4, anchor="m", weight="Bold")
    display(a, 478, 621, 798, 648, 6, "tr")
    # small transport, also used by the player's mini mode: flat ground, no frame
    minis = ((466, 664, 496, 700), (500, 664, 535, 700), (538, 664, 572, 700), (574, 664, 606, 700), (608, 664, 638, 700), (640, 664, 676, 700))
    for r, kind in zip(minis, ("prev", "play", "pause", "stop", "next", "eject")):
        l, t, rr, b = r
        cx, cy = (l + rr) / 2, (t + b) / 2
        u = 8
        if kind == "play":
            a.fill([(cx - 6, cy - u), (cx + 8, cy), (cx - 6, cy + u)], CY, glow=True)
        elif kind == "pause":
            a.box(cx - 7, cy - u, cx - 2, cy + u, CY, glow=True)
            a.box(cx + 2, cy - u, cx + 7, cy + u, CY, glow=True)
        elif kind == "stop":
            a.box(cx - 7, cy - 7, cx + 7, cy + 7, CY, glow=True)
        elif kind == "next":
            a.fill([(cx - 8, cy - u), (cx + 3, cy), (cx - 8, cy + u)], CY, glow=True)
            a.box(cx + 5, cy - u, cx + 8, cy + u, CY, glow=True)
        elif kind == "prev":
            a.fill([(cx + 8, cy - u), (cx - 3, cy), (cx + 8, cy + u)], CY, glow=True)
            a.box(cx - 8, cy - u, cx - 5, cy + u, CY, glow=True)
        else:
            a.fill([(cx - 8, cy + 1), (cx, cy - 8), (cx + 8, cy + 1)], CY, glow=True)
            a.box(cx - 8, cy + 4, cx + 8, cy + 8, CY, glow=True)
    display(a, 690, 673, 798, 691, 5, "bl")
    button(a, (826, 616, 919, 681), 10)
    a.text(872.5, 649, "OPTS", 24, WHITE, spacing=2.4, anchor="m", weight="Bold")
    grip(a, (924, 652, 984, 712))
    small(a, 40, 712, "QUEUE  //  LIST-01")
    return a.done()


# ------------------------------------------------------------------- radio
def make_radio():
    h = 734
    a = Art(W, h)
    # like frame(), with a lower title bar and room for the two button sprites
    w = W
    a.line([(1, 1), (w - 1, 1), (w - 1, h - 1), (1, h - 1)], CY_FAINT, 2, closed=True, glow=False)
    n = 26
    for (x, y, dx, dy) in ((2, h - 2, 1, -1), (w - 2, h - 2, -1, -1)):
        a.line([(x + dx * n, y), (x, y), (x, y + dy * n)], CY, 2.4)
    a.line([(10, 44), (w - 10, 44)], CY_FAINT, 1.4, glow=False)
    mid = 21
    x = 70
    while x < 330:
        a.fill([(x + 7, mid - 7), (x + 14, mid - 7), (x + 7, mid + 7), (x, mid + 7)], CY_DIM, glow=True)
        x += 14
    tw = a.text(410, mid, "RADIO", 25, WHITE, spacing=5.5, weight="Bold")
    x0 = 410 + tw + 22
    a.line([(x0, mid), (916, mid)], CY_DIM, 1.6)
    for k in range(int((916 - x0) // 26)):
        a.line([(x0 + k * 26, mid - 5), (x0 + k * 26, mid + 5)], CY_DIM, 1.4)
    a.box(916, mid - 4, 924, mid + 4, CY, glow=True)

    display(a, 29, 68, 698, 91, 7, "tl")
    a.line([(10, 114), (w - 10, 114)], CY_FAINT, 1.2, glow=False)

    p = cut(15, 189, 988, 626, 14, "tl br")
    a.fill(p, DISPLAY)
    a.line(p, CY_DIM, 1.8, closed=True)
    a.line([(15, 212), (15, 189 + 14), (29, 189), (105, 189)], CY, 2.4)
    a.line([(988, 604), (988, 612), (974, 626), (898, 626)], CY, 2.4)

    display(a, 347, 658, 654, 681, 6, "tr")
    grip(a, (936, 670, 994, 728))
    return a.done()


# ----------------------------------------------------------------- sprites
def rb(name, w, h, word, lit=False, lamp_state=None):
    """A button of the radio window: an opaque tile on the window's ground."""
    a = Art(w, h)
    button(a, (0, 0, w, h), 7, color=WHITE if lit else CY, face=(16, 60, 80) if lit else (10, 18, 28))
    if lamp_state is not None:
        a.box(11, 9, 17, h - 9, GREEN if lamp_state else (40, 52, 60), glow=lamp_state)
        a.text(w / 2 + 9, h / 2 + 0.5, word, 20, WHITE, spacing=1.8, anchor="m", weight="Bold")
    else:
        size = 19 if len(word) > 7 else 20
        a.text(w / 2, h / 2 + 0.5, word, size, WHITE, spacing=1.8, anchor="m", weight="Bold")
    a.done().save(f"{OUT}/{name}.png", optimize=True)


def tile(name, w, h, paint):
    a = Art(w, h)
    paint(a, (0, 0, w, h))
    a.done().save(f"{OUT}/{name}.png", optimize=True)


def handle(name, w, h, paint):
    """A slider handle: transparent around its shape."""
    a = Art(w, h, ground=None)
    paint(a)
    a.done(alpha=True).save(f"{OUT}/{name}.png", optimize=True)


def h_seek(a):
    p = cut(8, 7, 104, 27, 7, "tl br")
    a.fill(p, (12, 40, 54))
    a.line(p, CY, 2.2, closed=True)
    a.line([(44, 17), (68, 17)], WHITE, 3)
    a.box(22, 14, 28, 20, CY, glow=True)
    a.box(84, 14, 90, 20, CY, glow=True)


def h_vol(a):
    p = cut(6, 4, 40, 23, 5, "tl br")
    a.fill(p, (12, 40, 54))
    a.line(p, CY, 2, closed=True)
    a.line([(23, 8.5), (23, 18.5)], WHITE, 2.6)


def h_eq(a):
    p = cut(4, 12, 27, 30, 5, "tl br")
    a.fill(p, (12, 40, 54))
    a.line(p, CY, 2, closed=True)
    a.line([(9, 21), (22, 21)], WHITE, 2.6)


def h_scroll(a):
    p = cut(5, 5, 17, 65, 4, "tl br")
    a.fill(p, (12, 40, 54))
    a.line(p, CY, 1.8, closed=True)
    a.line([(11, 26), (11, 44)], WHITE, 2.2)


def make_icon():
    a = Art(260, 260)
    a.line([(3, 3), (257, 3), (257, 257), (3, 257)], CY_FAINT, 3, closed=True, glow=False)
    for (x, y, dx, dy) in ((6, 6, 1, 1), (254, 6, -1, 1), (6, 254, 1, -1), (254, 254, -1, -1)):
        a.line([(x + dx * 40, y), (x, y), (x, y + dy * 40)], CY, 4)
    logo(a, 130, 130, 92)
    a.done().save(f"{OUT}/icon.png", optimize=True)


def main():
    os.makedirs(OUT, exist_ok=True)
    with open(f"{OUT}/colors.json", "w", newline="\n") as f:
        json.dump(COLORS, f, indent=2)
        f.write("\n")
    make_main().save(f"{OUT}/main.png", optimize=True)
    make_eq().save(f"{OUT}/eq.png", optimize=True)
    make_pl().save(f"{OUT}/pl.png", optimize=True)
    make_radio().save(f"{OUT}/radio.png", optimize=True)
    handle("handle_seek", 112, 34, h_seek)
    handle("handle_vol", 46, 27, h_vol)
    handle("handle_eq", 31, 42, h_eq)
    handle("handle_scroll", 22, 70, h_scroll)
    make_icon()
    rb("rb_search", 117, 40, "SEARCH")
    rb("rb_country", 118, 40, "COUNTRY")
    rb("rb_genre", 101, 40, "GENRE")
    rb("rb_favorites", 125, 40, "FAVORITES")
    rb("rb_favorites_down", 125, 40, "FAVORITES", lit=True)
    rb("rb_play", 80, 38, "PLAY")
    rb("rb_add", 70, 38, "ADD")
    rb("rb_addall", 133, 38, "ADD ALL")
    rb("rb_radio_off", 101, 36, "RADIO", lamp_state=False)
    rb("rb_radio_on", 101, 36, "RADIO", lamp_state=True)
    tile("rb_menu", 34, 34, lambda a, r: (hexagon(a, 17, 17, 11, CY, 2), a.box(14.5, 14.5, 19.5, 19.5, CY, glow=True)))
    tile("rb_close", 34, 34, lambda a, r: tb_close(a, (0, 0, 34, 34)))
    print("written to", OUT)


if __name__ == "__main__":
    main()
