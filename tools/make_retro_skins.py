"""Draws five skins from nothing:

    Retro Hi-Fi   brushed aluminium, chrome buttons, black glass, a walnut strip
    Cassette      black plastic, cream keys, a paper label, orange marks
    Terminal      a green-on-black text screen
    Block World   stone, dirt with grass and planks in chunky pixels
    Vice Sunset   poster art of a city at dusk: sunset bands, palms, slanted keys

    python tools/make_retro_skins.py [name ...]

Writes skins/<name>/*.png.  One layout (the positions of src/skin.rs) is
walked for every skin; a theme only decides how each part looks.  Rules the
program sets, which every theme keeps:
  - lamps are green, and nothing else in a lamp's box is,
  - "mono" / "stereo" are grey words on a ground darker than mid grey,
  - display areas are black; "kbps" and "kHz" are written by the program in a
    light colour, so the ground there is dark,
  - the sides of the two lists are the same in every row (they stretch),
  - column 390 of the player's title bar and column 356 of the radio's hold
    nothing but lines that run across (the program repeats those columns).
"""
import json
import math
import os
import random
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

SS = 3
W = 998
FONTS = "C:/Windows/Fonts/"
BAHN = FONTS + "bahnschrift.ttf"
MONO = FONTS + "consolab.ttf"
HAND = FONTS + "segoeprb.ttf"
_fonts = {}


def font(path, px, var=None):
    key = (path, round(px * SS), var)
    if key not in _fonts:
        try:
            f = ImageFont.truetype(path, key[1])
            if var:
                try:
                    f.set_variation_by_name(var)
                except Exception:
                    pass
        except OSError:
            f = ImageFont.load_default()
        _fonts[key] = f
    return _fonts[key]


class C:
    """A picture drawn three times as large as it ends up."""

    def __init__(self, w, h, bg=None):
        self.w, self.h = w, h
        self.im = Image.new("RGBA", (w * SS, h * SS), bg + (255,) if bg else (0, 0, 0, 0))
        self.d = ImageDraw.Draw(self.im)

    def rect(self, l, t, r, b, fill=None, outline=None, width=1.0, radius=0.0):
        if r * SS - 1 < l * SS or b * SS - 1 < t * SS:
            return
        box = [l * SS, t * SS, r * SS - 1, b * SS - 1]
        self.d.rounded_rectangle(box, radius=radius * SS, fill=fill, outline=outline, width=max(1, round(width * SS)))

    def line(self, pts, fill, w=1.0):
        self.d.line([(x * SS, y * SS) for x, y in pts], fill=fill, width=max(1, round(w * SS)), joint="curve")

    def poly(self, pts, fill):
        self.d.polygon([(x * SS, y * SS) for x, y in pts], fill=fill)

    def circle(self, cx, cy, r, fill=None, outline=None, width=1.0):
        box = [(cx - r) * SS, (cy - r) * SS, (cx + r) * SS, (cy + r) * SS]
        self.d.ellipse(box, fill=fill, outline=outline, width=max(1, round(width * SS)))

    def grad(self, l, t, r, b, top, bot, radius=0.0):
        w, h = max(1, round((r - l) * SS)), max(1, round((b - t) * SS))
        ramp = Image.linear_gradient("L").resize((w, h))
        img = Image.composite(Image.new("RGBA", (w, h), bot + (255,)), Image.new("RGBA", (w, h), top + (255,)), ramp)
        mask = Image.new("L", (w, h), 0)
        ImageDraw.Draw(mask).rounded_rectangle([0, 0, w - 1, h - 1], radius=radius * SS, fill=255)
        self.im.paste(img, (round(l * SS), round(t * SS)), mask)
        self.d = ImageDraw.Draw(self.im)

    def rows(self, l, t, r, b, color_of):
        for y in range(int(t), int(b)):
            self.d.rectangle([l * SS, y * SS, r * SS - 1, (y + 1) * SS - 1], fill=color_of(y))

    def text(self, x, y, s, px, fill, anchor="l", spacing=0.0, path=BAHN, var="SemiBold"):
        f = font(path, px, var if path == BAHN else None)
        widths = [f.getlength(ch) for ch in s]
        total = sum(widths) + spacing * SS * max(0, len(s) - 1)
        x0 = x * SS - (total if anchor == "r" else total / 2 if anchor == "m" else 0)
        for ch, cw in zip(s, widths):
            self.d.text((x0, y * SS), ch, font=f, fill=fill, anchor="lm")
            x0 += cw + spacing * SS
        return total / SS

    def out(self, rgb=False):
        im = self.im.resize((self.w, self.h), Image.LANCZOS)
        return im.convert("RGB") if rgb else im


def icon(c, kind, cx, cy, u, fill):
    """The transport signs, about 2u high."""
    k = u / 13
    if kind == "play":
        c.poly([(cx - 9 * k, cy - u), (cx + 12 * k, cy), (cx - 9 * k, cy + u)], fill)
    elif kind == "pause":
        c.rect(cx - 11 * k, cy - u, cx - 4 * k, cy + u, fill)
        c.rect(cx + 4 * k, cy - u, cx + 11 * k, cy + u, fill)
    elif kind == "stop":
        c.rect(cx - 11 * k, cy - 11 * k, cx + 11 * k, cy + 11 * k, fill)
    elif kind == "next":
        c.poly([(cx - 13 * k, cy - u), (cx + 5 * k, cy), (cx - 13 * k, cy + u)], fill)
        c.rect(cx + 8 * k, cy - u, cx + 13 * k, cy + u, fill)
    elif kind == "prev":
        c.poly([(cx + 13 * k, cy - u), (cx - 5 * k, cy), (cx + 13 * k, cy + u)], fill)
        c.rect(cx - 13 * k, cy - u, cx - 8 * k, cy + u, fill)
    elif kind == "eject":
        c.poly([(cx - 14 * k, cy + 3 * k), (cx, cy - 13 * k), (cx + 14 * k, cy + 3 * k)], fill)
        c.rect(cx - 14 * k, cy + 8 * k, cx + 14 * k, cy + 13 * k, fill)


_rng = random.Random(11)
_raw = [_rng.uniform(-1, 1) for _ in range(900)]
ROW = [(_raw[i - 1] + 2 * _raw[i] + _raw[(i + 1) % 900]) / 4 for i in range(900)]
GREEN = (40, 240, 84)


# ============================================================== Retro Hi-Fi
class HiFi:
    name = "Retro Hi-Fi"
    # colours of what the program draws itself (colors.json)
    colors = {
        "text": "#ffb84a",
        "label": "#c8ccd4",
        "current": "#ffffff",
        "selected": "#5a3a10",
        "frame": "#8a8478",
        "vis_low": "#ffb84a",
        "vis_mid": "#ffd27a",
        "vis_high": "#ff5a3a",
        "vis_peak": "#fff0d0",
        "eq_low": "#ffb84a",
        "eq_high": "#ff5a3a",
    }
    INK = (30, 28, 25)
    GLASS = (5, 6, 8)
    EDGE = (74, 70, 64)
    LIGHT = (250, 247, 240)

    def alu(self, y, h):
        v = 206 + ROW[y % 900] * 5 + 7 - 14 * y / h
        return (int(v + 2), int(v - 3), int(v - 15))

    def canvas(self, w, h, kind):
        c = C(w, h)
        c.rows(0, 0, w, h, lambda y: self.alu(y, h))
        # a strip of walnut along the bottom
        t = h - 17
        def wood(y):
            v = ROW[(y * 7) % 900] * 10 + (6 if (y - t) % 5 == 2 else 0)
            return (int(100 + v), int(60 + v * 0.7), int(34 + v * 0.5))
        c.rows(3, t, w - 3, h - 3, wood)
        rr = random.Random(5)
        for _ in range(46):
            x, y = rr.uniform(6, w - 90), rr.uniform(t + 1, h - 5)
            c.line([(x, y), (x + rr.uniform(30, 90), y + rr.uniform(-0.6, 0.6))], (72, 42, 24), 1)
        c.line([(3, t), (w - 3, t)], (48, 28, 16), 1.4)
        c.line([(3, t - 1.2), (w - 3, t - 1.2)], self.LIGHT, 1)
        c.rect(0, 0, w, h, outline=self.EDGE, width=1.6)
        c.line([(2, 2.2), (w - 2, 2.2)], self.LIGHT, 1.2)
        return c

    def _round_key(self, c, r, glyph, color=None):
        l, t, rr, b = r
        cx, cy = (l + rr) / 2, (t + b) / 2
        rad = 13
        c.circle(cx, cy + 1.2, rad + 0.5, fill=(120, 116, 108))
        c.grad(cx - rad, cy - rad, cx + rad, cy + rad, (252, 250, 245), (170, 166, 158), radius=rad)
        c.circle(cx, cy, rad, outline=self.EDGE, width=1.2)
        ink = color or self.INK
        if glyph == "min":
            c.line([(cx - 6, cy + 4), (cx + 6, cy + 4)], ink, 2.2)
        elif glyph == "shade":
            c.rect(cx - 6, cy - 5, cx + 6, cy + 5, outline=ink, width=1.8)
        elif glyph == "close":
            c.line([(cx - 5.5, cy - 5.5), (cx + 5.5, cy + 5.5)], ink, 2.4)
            c.line([(cx - 5.5, cy + 5.5), (cx + 5.5, cy - 5.5)], ink, 2.4)
        else:
            for dy in (-5, 0, 5):
                c.line([(cx - 6, cy + dy), (cx + 6, cy + dy)], ink, 1.8)

    def titlebar(self, c, title, bar, menu=None, mn=None, shade=None, close=None, right=878):
        mid = bar / 2
        c.text(70, mid, "STEREO AUDIO PLAYER", 12.5, (70, 66, 60), spacing=2.6, var="Regular")
        tw = c.text(410, mid, title, 27, self.INK, spacing=6, var="Bold")
        c.text(right, mid, "SA-1000", 13, (70, 66, 60), anchor="r", spacing=2.4, var="Regular")
        c.line([(410 + tw + 18, mid), (right - 78, mid)], (120, 116, 108), 1)
        c.line([(410 + tw + 18, mid + 1.2), (right - 78, mid + 1.2)], self.LIGHT, 1)
        c.line([(10, bar - 1), (c.w - 10, bar - 1)], (120, 116, 108), 1.2)
        c.line([(10, bar + 0.2), (c.w - 10, bar + 0.2)], self.LIGHT, 1.2)
        for r, g in ((menu, "menu"), (mn, "min"), (shade, "shade")):
            if r:
                self._round_key(c, r, g)
        if close:
            self._round_key(c, close, "close", (150, 36, 28))

    def screen(self, c, l, t, r, b, kind="num", on="panel"):
        if on == "deck":
            c.rect(l - 6, t - 6, r + 6, b + 6, fill=(0, 0, 0), outline=(52, 54, 60), width=1.3, radius=4)
            return
        c.rect(l - 7, t - 7, r + 7, b + 7.6, fill=self.LIGHT, radius=6)
        c.rect(l - 7, t - 7.6, r + 7, b + 7, fill=(100, 96, 90), radius=6)
        c.rect(l - 6, t - 6, r + 6, b + 6, fill=self.GLASS, outline=(30, 30, 32), width=1.2, radius=5)
        if kind == "graph":
            c.line([(318, 96), (715, 96)], (52, 56, 62), 1)
            for k in range(10):
                x = 320 + k * (711 - 320) / 9
                c.line([(x, 66), (x, 124)], (26, 28, 32), 1)

    def main_pre(self, c):
        # one pane of black glass behind title, numbers and the stereo words
        self.screen(c, 391, 82, 962, 186)

    def radio_pre(self, c):
        self.screen(c, 23, 130, 975, 170)

    def word(self, c, x, y, s):
        c.text(x, y, s, 23, (122, 128, 136), anchor="m", spacing=1.5)

    def caption(self, c, x, y, s, anchor="l"):
        c.text(x, y, s, 12, (70, 66, 60), anchor=anchor, spacing=2.4, var="Regular")

    def slot(self, c, l, t, r, b):
        c.rect(l, t + 0.8, r, b + 0.8, fill=self.LIGHT, radius=3)
        c.rect(l, t, r, b, fill=(24, 22, 20), outline=(80, 76, 70), width=1, radius=3)

    def btn(self, c, r, text=None, icon_kind=None, led=None, big=False):
        l, t, rr, b = r
        rad = 9 if big else 6
        c.rect(l + 2, t + 3.4, rr - 2, b - 0.4, fill=(96, 92, 86), radius=rad)
        c.grad(l + 2, t + 2, rr - 2, b - 2, (252, 250, 245), (176, 172, 163), radius=rad)
        c.rect(l + 2, t + 2, rr - 2, b - 2, outline=self.EDGE, width=1.2, radius=rad)
        c.line([(l + 2 + rad, t + 3.6), (rr - 2 - rad, t + 3.6)], (255, 255, 255), 1.2)
        cx, cy = (l + rr) / 2, (t + b) / 2
        if icon_kind:
            icon(c, icon_kind, cx, cy, 12, self.INK)
        if led:
            ll, lt, lr, lb = led
            c.circle(ll + 9, (lt + lb) / 2, 6.2, fill=(46, 46, 42))
            c.circle(ll + 9, (lt + lb) / 2, 4.4, fill=GREEN)
            cx = (lr + rr) / 2 - 2
        if text:
            c.text(cx, cy + 0.5, text, 22 if len(text) < 6 else 21, self.INK, anchor="m", spacing=2, var="Bold")

    def seek(self, c):
        self.slot(c, 58, 270, 960, 284)
        for k in range(21):
            x = 66 + k * (952 - 66) / 20
            c.line([(x, 292), (x, 298 if k % 5 == 0 else 295)], (70, 66, 60), 1.2)

    def logo(self, c, cx, cy, rad):
        c.circle(cx, cy + 1.5, rad + 0.5, fill=(110, 106, 98))
        c.grad(cx - rad, cy - rad, cx + rad, cy + rad, (252, 250, 245), (160, 156, 148), radius=rad)
        c.circle(cx, cy, rad, outline=self.EDGE, width=1.4)
        c.circle(cx, cy, rad * 0.78, outline=self.INK, width=1.6)
        k = rad / 34
        bolt = [(4, -20), (-11, 3), (-1, 3), (-5, 20), (11, -4), (1, -4)]
        c.poly([(cx + x * k, cy + y * k) for x, y in bolt], self.INK)

    def main_post(self, c):
        self.caption(c, 58, 395, "MODEL SA-1000   \u00b7   SOLID STATE   \u00b7   HIGH FIDELITY")
        self.caption(c, 862, 395, "POWER", anchor="r")
        c.circle(874, 395, 4.6, fill=(60, 20, 16))
        c.circle(874, 395, 3.2, fill=(230, 48, 34))

    def eq_scale(self, c, marks):
        for y, word in marks:
            c.text(203, y, word, 17, self.INK, anchor="m", spacing=1.2)
            c.line([(140, y), (160, y)], self.INK, 1.2)
            c.line([(246, y), (266, y)], self.INK, 1.2)

    def eq_slot(self, c, x, top, bottom, marks):
        c.rect(x - 4, top + 0.8, x + 4, bottom + 0.8, fill=self.LIGHT, radius=4)
        c.rect(x - 4, top, x + 4, bottom, fill=(24, 22, 20), outline=(80, 76, 70), width=1, radius=4)
        for y, _ in marks:
            c.line([(x - 23, y), (x - 13, y)], self.INK, 1.3)
            c.line([(x + 13, y), (x + 23, y)], self.INK, 1.3)
        for y in (187, 208, 229, 272, 293, 314):
            c.line([(x - 18, y), (x - 13, y)], (110, 106, 98), 1)
            c.line([(x + 13, y), (x + 18, y)], (110, 106, 98), 1)

    def label(self, c, x, y, s):
        c.text(x, y - 5, s, 19, self.INK, anchor="m", spacing=1.6, var="Bold")

    def listbox(self, c, l, t, r, b):
        c.rect(l - 1, t - 1, r + 1, b + 1.8, fill=self.LIGHT, radius=7)
        c.rect(l - 1, t - 1.8, r + 1, b + 1, fill=(100, 96, 90), radius=7)
        c.rect(l, t, r, b, fill=self.GLASS, outline=(30, 30, 32), width=1.2, radius=6)

    def mini(self, c, rects):
        # This patch is also shown on the player's title bar in mini mode, so
        # it carries the metal of that bar; a fine edge makes it a plate here.
        c.rows(462, 662, 680, 702, lambda y: self.alu(y - 655, 421))
        c.rect(460.6, 660.6, 681.4, 703.4, outline=(126, 122, 114), width=1)
        c.line([(461, 704.2), (681, 704.2)], self.LIGHT, 1)
        for r, kind in zip(rects, ("prev", "play", "pause", "stop", "next", "eject")):
            icon(c, kind, (r[0] + r[2]) / 2, (r[1] + r[3]) / 2, 8, self.INK)

    def grip(self, c, r):
        l, t, rr, b = r
        for k in range(4):
            d = 12 + k * 10
            c.line([(rr - 8 - d, b - 24), (rr - 8, b - 24 - d)], (90, 86, 80), 1.6)
            c.line([(rr - 8 - d, b - 22.6), (rr - 8, b - 22.6 - d)], self.LIGHT, 1.2)

    def handle(self, name, w, h):
        c = C(w, h)
        if name == "handle_seek":
            c.rect(8, 7.5, 104, 29, fill=(60, 58, 54, 150), radius=5)
            c.grad(8, 6, 104, 27, (254, 252, 248), (168, 164, 156), radius=5)
            c.rect(8, 6, 104, 27, outline=(60, 58, 54), width=1.2, radius=5)
            for x in (44, 50, 56, 62, 68):
                c.line([(x, 11), (x, 22)], (90, 86, 80), 1.4)
        elif name == "handle_vol":
            c.rect(6, 5.5, 40, 25, fill=(60, 58, 54, 150), radius=4)
            c.grad(6, 4, 40, 23, (254, 252, 248), (168, 164, 156), radius=4)
            c.rect(6, 4, 40, 23, outline=(60, 58, 54), width=1.2, radius=4)
            c.line([(23, 8), (23, 19)], self.INK, 2)
        elif name == "handle_eq":
            c.rect(3, 13, 28, 32, fill=(40, 38, 36, 150), radius=3)
            c.grad(3, 11, 28, 30, (70, 68, 66), (18, 18, 18), radius=3)
            c.rect(3, 11, 28, 30, outline=(0, 0, 0), width=1, radius=3)
            c.line([(6, 20.5), (25, 20.5)], (250, 250, 250), 2)
        else:
            c.grad(5, 5, 17, 65, (240, 238, 232), (170, 166, 158), radius=4)
            c.rect(5, 5, 17, 65, outline=(60, 58, 54), width=1, radius=4)
            for y in (31, 35, 39):
                c.line([(8, y), (14, y)], (90, 86, 80), 1.2)
        return c.out()

    def rb(self, w, h, text, lit=False, lamp=None):
        c = C(w, h)
        top, bot = ((150, 146, 138), (214, 210, 202)) if lit else ((252, 250, 245), (176, 172, 163))
        c.rect(2, 3.4, w - 2, h - 0.4, fill=(96, 92, 86), radius=6)
        c.grad(2, 2, w - 2, h - 2, top, bot, radius=6)
        c.rect(2, 2, w - 2, h - 2, outline=self.EDGE, width=1.2, radius=6)
        cx = w / 2
        if lamp is not None:
            c.circle(16, h / 2, 6.2, fill=(46, 46, 42))
            c.circle(16, h / 2, 4.4, fill=GREEN if lamp else (88, 92, 90))
            cx += 10
        c.text(cx, h / 2 + 0.5, text, 19 if len(text) > 7 else 20, self.INK, anchor="m", spacing=1.6, var="Bold")
        return c.out()

    def tb(self, kind):
        c = C(34, 34)
        self._round_key(c, (0, 0, 34, 34), kind, (150, 36, 28) if kind == "close" else None)
        return c.out()

    def icon(self):
        c = C(260, 260)
        c.rows(0, 0, 260, 260, lambda y: self.alu(y, 260))
        c.rect(0, 0, 260, 260, outline=self.EDGE, width=3)
        self.logo(c, 130, 130, 96)
        return c.out(rgb=True)

    def finish(self, im):
        return im


# ================================================================= Cassette
class Cassette:
    name = "Cassette"
    # colours of what the program draws itself (colors.json)
    colors = {
        "text": "#f4ead0",
        "label": "#d8c8a0",
        "current": "#ff9a3a",
        "selected": "#7a3408",
        "frame": "#b0a078",
        "vis_low": "#f4ead0",
        "vis_mid": "#ffb060",
        "vis_high": "#ff6a1a",
        "vis_peak": "#ffffff",
        "eq_low": "#f4ead0",
        "eq_high": "#ff6a1a",
    }
    BODY = (25, 25, 27)
    INK = (34, 28, 22)
    CREAM = (238, 228, 204)
    ORANGE = (255, 120, 24)
    GREY = (150, 150, 152)

    def canvas(self, w, h, kind):
        c = C(w, h, self.BODY)
        c.rect(0, 0, w, h, outline=(0, 0, 0), width=1.6)
        c.line([(2, h - 2), (2, 2), (w - 2, 2)], (78, 78, 82), 1.2)
        c.rect(4, h - 11, w - 4, h - 8, fill=self.ORANGE)
        c.rect(4, h - 7, w - 4, h - 6, fill=(120, 120, 124))
        return c

    def _key(self, c, r, glyph, color=None):
        l, t, rr, b = r
        cx, cy = (l + rr) / 2, (t + b) / 2
        c.rect(cx - 13, cy - 12, cx + 13, cy + 13, fill=(52, 52, 56), outline=(96, 96, 100), width=1.1, radius=3)
        ink = color or (224, 220, 208)
        if glyph == "min":
            c.line([(cx - 6, cy + 5), (cx + 6, cy + 5)], ink, 2.2)
        elif glyph == "shade":
            c.rect(cx - 6, cy - 5, cx + 6, cy + 6, outline=ink, width=1.8)
        elif glyph == "close":
            c.line([(cx - 6, cy - 5.5), (cx + 6, cy + 6.5)], ink, 2.4)
            c.line([(cx - 6, cy + 6.5), (cx + 6, cy - 5.5)], ink, 2.4)
        else:
            for dy in (-5, 0.5, 6):
                c.line([(cx - 6, cy + dy), (cx + 6, cy + dy)], ink, 1.8)

    def titlebar(self, c, title, bar, menu=None, mn=None, shade=None, close=None, right=884):
        mid = bar / 2
        c.text(70, mid - 7, "STEREO CASSETTE PLAYER", 11.5, self.GREY, spacing=2.4, var="Regular")
        c.rect(70, mid + 3, 300, mid + 6, fill=self.ORANGE)
        c.rect(70, mid + 9, 300, mid + 10.2, fill=(120, 120, 124))
        # the paper label
        t, b = (7, bar - 7) if bar > 50 else (5, bar - 7)
        c.rect(400, t + 1.2, right, b + 1.2, fill=(0, 0, 0), radius=3)
        c.rect(400, t, right, b, fill=self.CREAM, radius=3)
        c.rect(404, b - 9, right - 4, b - 5, fill=self.ORANGE)
        c.rect(404, b - 3.6, right - 4, b - 2.4, fill=(132, 84, 44))
        c.text(414, (t + b) / 2 - 6, title, 21, self.INK, spacing=1.5, path=HAND)
        c.rect(right - 40, t + 4, right - 12, b - 12, outline=self.INK, width=1.3, radius=2)
        c.text(right - 26, (t + b) / 2 - 7.5, "A", 16, self.INK, anchor="m", var="Bold")
        c.text(right - 48, (t + b) / 2 - 7.5, "SIDE", 10.5, self.INK, anchor="r", spacing=1.6, var="Regular")
        c.line([(10, bar), (c.w - 10, bar)], (0, 0, 0), 1.4)
        c.line([(10, bar + 1.3), (c.w - 10, bar + 1.3)], (58, 58, 62), 1)
        for r, g in ((menu, "menu"), (mn, "min"), (shade, "shade")):
            if r:
                self._key(c, r, g)
        if close:
            self._key(c, close, "close", self.ORANGE)

    def screen(self, c, l, t, r, b, kind="num", on="panel"):
        c.rect(l - 7, t - 7, r + 7, b + 7, fill=(98, 98, 102), radius=7)
        c.rect(l - 5.6, t - 5.6, r + 5.6, b + 5.6, fill=(3, 3, 4), radius=6)
        if kind == "vis":
            # the window of the tape: two reels, faint behind the spectrum
            for cx in (112, 298):
                c.circle(cx, 190, 34, outline=(30, 30, 34), width=2)
                c.circle(cx, 190, 13, outline=(34, 34, 38), width=2)
                for k in range(6):
                    a = math.radians(60 * k + 15)
                    c.line([(cx + 13 * math.cos(a), 190 + 13 * math.sin(a)), (cx + 20 * math.cos(a), 190 + 20 * math.sin(a))], (34, 34, 38), 2.4)
            c.line([(112, 224), (298, 224)], (30, 30, 34), 2)
        if kind == "graph":
            c.line([(318, 96), (715, 96)], (70, 50, 30), 1)
            for k in range(10):
                x = 320 + k * (711 - 320) / 9
                c.line([(x, 66), (x, 124)], (30, 30, 34), 1)

    def main_pre(self, c):
        pass

    def radio_pre(self, c):
        pass

    def word(self, c, x, y, s):
        c.text(x, y, s, 23, (120, 124, 130), anchor="m", spacing=1.5)

    def caption(self, c, x, y, s, anchor="l"):
        c.text(x, y, s, 12, self.GREY, anchor=anchor, spacing=2.4, var="Regular")

    def slot(self, c, l, t, r, b):
        c.rect(l, t, r, b, fill=(0, 0, 0), outline=(84, 84, 88), width=1, radius=3)

    def _face(self, c, l, t, r, b, depth, top=(240, 236, 224), bot=(196, 190, 176), rad=5):
        c.rect(l, t + 1, r, b, fill=(0, 0, 0), radius=rad)
        c.rect(l, t, r, b - 1, fill=(118, 112, 100), radius=rad)
        c.grad(l, t, r, b - depth, top, bot, radius=rad)
        c.line([(l + rad, t + 1.4), (r - rad, t + 1.4)], (255, 252, 244), 1.2)
        c.line([(l + rad, b - depth - 0.6), (r - rad, b - depth - 0.6)], (150, 144, 130), 1)

    def btn(self, c, r, text=None, icon_kind=None, led=None, big=False):
        l, t, rr, b = r
        depth = 9 if big else 5
        self._face(c, l + 2, t + 2, rr - 2, b - 1, depth)
        cx, cy = (l + rr) / 2, (t + b - depth) / 2 + 0.5
        if icon_kind:
            icon(c, icon_kind, cx, cy, 12, (214, 70, 18) if icon_kind == "play" else self.INK)
        if led:
            ll, lt, lr, lb = led
            c.rect(ll + 4, lt + 2, ll + 13, lb - 4, fill=(40, 44, 40), radius=1.5)
            c.rect(ll + 5.4, lt + 3.4, ll + 11.6, lb - 5.4, fill=GREEN, radius=1)
            cx = (lr + rr) / 2 - 2
        if text:
            c.text(cx, cy, text, 22 if len(text) < 6 else 21, self.INK, anchor="m", spacing=2, var="Bold")

    def seek(self, c):
        self.slot(c, 58, 270, 960, 284)
        for k in range(41):
            x = 66 + k * (952 - 66) / 40
            c.line([(x, 291), (x, 298 if k % 5 == 0 else 294)], self.ORANGE if k % 5 == 0 else (110, 110, 114), 1.3)

    def cassette(self, c, cx, cy, k):
        """A small tape, k times 60 x 40."""
        w, h = 30 * k, 20 * k
        c.rect(cx - w, cy - h, cx + w, cy + h, fill=self.CREAM, outline=(0, 0, 0), width=1.2 * k / 1.0, radius=3 * k)
        c.rect(cx - w + 3 * k, cy - h + 3 * k, cx + w - 3 * k, cy - h + 8 * k, fill=self.ORANGE)
        c.rect(cx - 20 * k, cy - 6 * k, cx + 20 * k, cy + 8 * k, fill=(30, 28, 26), radius=6 * k)
        for dx in (-11, 11):
            c.circle(cx + dx * k, cy + 1 * k, 4.6 * k, fill=self.CREAM)
            c.circle(cx + dx * k, cy + 1 * k, 1.8 * k, fill=(30, 28, 26))
        c.poly([(cx - 16 * k, cy + h), (cx - 12 * k, cy + 12 * k), (cx + 12 * k, cy + 12 * k), (cx + 16 * k, cy + h)], (190, 182, 160))

    def logo(self, c, cx, cy, rad):
        self.cassette(c, cx, cy, rad / 30)

    def screw(self, c, x, y):
        c.circle(x, y, 6, fill=(70, 70, 74), outline=(0, 0, 0), width=1)
        c.line([(x - 3.6, y - 3.6), (x + 3.6, y + 3.6)], (20, 20, 22), 1.6)
        c.line([(x - 3.6, y + 3.6), (x + 3.6, y - 3.6)], (20, 20, 22), 1.6)

    def main_post(self, c):
        self.caption(c, 58, 398, "AUTO REVERSE   \u00b7   NORMAL BIAS   \u00b7   STEREO")
        x = 600
        while x < 884:
            c.rect(x, 390, x + 4, 404, fill=(0, 0, 0), radius=2)
            c.line([(x + 4.6, 392), (x + 4.6, 402)], (60, 60, 64), 1)
            x += 9

    def eq_scale(self, c, marks):
        for y, word in marks:
            c.text(203, y, word, 17, self.ORANGE, anchor="m", spacing=1.2)
            c.line([(140, y), (160, y)], self.GREY, 1.2)
            c.line([(246, y), (266, y)], self.GREY, 1.2)

    def eq_slot(self, c, x, top, bottom, marks):
        c.rect(x - 4.5, top, x + 4.5, bottom, fill=(0, 0, 0), outline=(84, 84, 88), width=1, radius=4)
        for y, _ in marks:
            c.line([(x - 23, y), (x - 13, y)], self.ORANGE, 1.5)
            c.line([(x + 13, y), (x + 23, y)], self.ORANGE, 1.5)
        for y in (187, 208, 229, 272, 293, 314):
            c.line([(x - 18, y), (x - 13, y)], (96, 96, 100), 1)
            c.line([(x + 13, y), (x + 18, y)], (96, 96, 100), 1)

    def label(self, c, x, y, s):
        c.text(x, y - 3, s, 19, self.CREAM, anchor="m", spacing=1.6, var="Bold")

    def listbox(self, c, l, t, r, b):
        c.rect(l - 1.6, t - 1.6, r + 1.6, b + 1.6, fill=(98, 98, 102), radius=9)
        c.rect(l, t, r, b, fill=(3, 3, 4), radius=8)

    def mini(self, c, rects):
        for r, kind in zip(rects, ("prev", "play", "pause", "stop", "next", "eject")):
            icon(c, kind, (r[0] + r[2]) / 2, (r[1] + r[3]) / 2, 8, self.ORANGE if kind == "play" else self.CREAM)

    def grip(self, c, r):
        l, t, rr, b = r
        for k in range(4):
            d = 12 + k * 10
            c.line([(rr - 8 - d, b - 18), (rr - 8, b - 18 - d)], (110, 110, 114), 2)

    def handle(self, name, w, h):
        c = C(w, h)
        if name == "handle_seek":
            c.rect(8, 8, 104, 29, fill=(0, 0, 0, 160), radius=4)
            c.grad(8, 6, 104, 27, (255, 150, 60), (214, 86, 8), radius=4)
            c.rect(8, 6, 104, 27, outline=(60, 24, 0), width=1.2, radius=4)
            for x in (48, 56, 64):
                c.line([(x, 10), (x, 23)], (110, 44, 0), 2)
        elif name == "handle_vol":
            self._face(c, 6, 3, 40, 24, 3, rad=3)
            c.line([(23, 6), (23, 18)], self.ORANGE, 2.4)
        elif name == "handle_eq":
            self._face(c, 3, 10, 28, 32, 3, rad=3)
            c.line([(6, 19.5), (25, 19.5)], self.ORANGE, 2.4)
        else:
            self._face(c, 5, 5, 17, 65, 2, rad=3)
            for y in (30, 34, 38):
                c.line([(8, y), (14, y)], (110, 104, 92), 1.2)
        return c.out()

    def rb(self, w, h, text, lit=False, lamp=None):
        c = C(w, h)
        if lit:
            self._face(c, 2, 2, w - 2, h - 1, 3, (255, 156, 70), (226, 100, 16))
        else:
            self._face(c, 2, 2, w - 2, h - 1, 4)
        cx, cy = w / 2, (h - 4) / 2 + 1
        if lamp is not None:
            c.rect(10, 8, 19, h - 12, fill=(40, 44, 40), radius=1.5)
            c.rect(11.4, 9.4, 17.6, h - 13.4, fill=GREEN if lamp else (96, 100, 96), radius=1)
            cx += 10
        c.text(cx, cy, text, 19 if len(text) > 7 else 20, self.INK, anchor="m", spacing=1.6, var="Bold")
        return c.out()

    def tb(self, kind):
        c = C(34, 34, self.BODY)
        self._key(c, (0, 0, 34, 34), kind, self.ORANGE if kind == "close" else None)
        return c.out()

    def icon(self):
        c = C(260, 260, self.BODY)
        c.rect(0, 0, 260, 260, outline=(0, 0, 0), width=4)
        c.rect(10, 232, 250, 240, fill=self.ORANGE)
        self.cassette(c, 130, 118, 3.4)
        return c.out(rgb=True)

    def finish(self, im):
        return im


# ================================================================= Terminal
class Terminal:
    name = "Terminal"
    # colours of what the program draws itself (colors.json)
    colors = {
        "text": "#33ff66",
        "label": "#2fbf4f",
        "current": "#d8ffd8",
        "selected": "#0c4a1c",
        "frame": "#1e8f3c",
        "vis_low": "#0a7a22",
        "vis_mid": "#22cc44",
        "vis_high": "#b6ffb6",
        "vis_peak": "#d8ffd8",
        "eq_low": "#22cc44",
        "eq_high": "#b6ffb6",
    }
    leds = []
    BG = (1, 7, 2)
    G = (0, 232, 0)
    GD = (0, 140, 0)
    GF = (0, 66, 0)

    def canvas(self, w, h, kind):
        c = C(w, h, self.BG)
        c.rect(3, 3, w - 3, h - 3, outline=self.G, width=1.6)
        c.rect(5.6, 5.6, w - 5.6, h - 5.6, outline=self.GF, width=1.1)
        self.leds = []
        return c

    def _glyph(self, c, r, glyph):
        l, t, rr, b = r
        cx, cy = (l + rr) / 2, (t + b) / 2
        if glyph == "min":
            c.line([(cx - 7, cy + 7), (cx + 7, cy + 7)], self.G, 2.4)
        elif glyph == "shade":
            c.rect(cx - 7, cy - 6, cx + 7, cy + 7, outline=self.G, width=2)
        elif glyph == "close":
            c.text(cx, cy, "X", 25, self.G, anchor="m", path=MONO)
        else:
            c.text(cx, cy, "\u2261", 28, self.G, anchor="m", path=MONO)

    def titlebar(self, c, title, bar, menu=None, mn=None, shade=None, close=None, right=878):
        mid = bar / 2 + 1
        c.text(70, mid, "user@snazz:~$", 18, self.GD, path=MONO)
        tw = c.text(410, mid, title, 26, self.G, spacing=4, path=MONO)
        c.rect(410 + tw + 8, mid - 11, 410 + tw + 21, mid + 11, fill=self.G)
        x = 410 + tw + 44
        while x < right:
            c.rect(x, mid - 1.2, x + 2.4, mid + 1.2, fill=self.GD)
            x += 11
        c.line([(8, bar), (c.w - 8, bar)], self.GD, 1.4)
        for r, g in ((menu, "menu"), (mn, "min"), (shade, "shade"), (close, "close")):
            if r:
                self._glyph(c, r, g)

    def screen(self, c, l, t, r, b, kind="num", on="panel"):
        c.rect(l - 6, t - 6, r + 6, b + 6, fill=(0, 2, 0), outline=self.GD, width=1.3)
        for x, y in ((l - 6, t - 6), (r + 6, t - 6), (l - 6, b + 6), (r + 6, b + 6)):
            c.line([(x - 4, y), (x + 4, y)], self.G, 1.6)
            c.line([(x, y - 4), (x, y + 4)], self.G, 1.6)
        if kind == "graph":
            c.line([(318, 96), (715, 96)], self.GF, 1.2)
            for k in range(10):
                x = 320 + k * (711 - 320) / 9
                c.line([(x, 66), (x, 124)], (0, 36, 0), 1.2)

    def main_pre(self, c):
        pass

    def radio_pre(self, c):
        pass

    def word(self, c, x, y, s):
        c.text(x, y, s, 22, (112, 118, 112), anchor="m", path=MONO)

    def caption(self, c, x, y, s, anchor="l"):
        c.text(x, y, ("> " if anchor == "l" else "") + s, 13.5, self.GD, anchor=anchor, path=MONO)

    def slot(self, c, l, t, r, b):
        c.rect(l, t, r, b, fill=(0, 2, 0), outline=self.GF, width=1.2)

    def btn(self, c, r, text=None, icon_kind=None, led=None, big=False):
        l, t, rr, b = r
        c.rect(l + 2, t + 2, rr - 2, b - 2, fill=(0, 16, 2), outline=self.G, width=1.6)
        cx, cy = (l + rr) / 2, (t + b) / 2
        if icon_kind:
            icon(c, icon_kind, cx, cy, 12, self.G)
        if led:
            ll, lt, lr, lb = led
            c.rect(ll + 5, lt + 4, ll + 14, lb - 4, fill=GREEN)
            self.leds.append(led)
            cx = (lr + rr) / 2 - 1
        if text:
            c.text(cx, cy + 0.5, text, 23 if len(text) < 6 else 21, self.G, anchor="m", path=MONO)

    def seek(self, c):
        c.rect(58, 270, 960, 284, fill=(0, 2, 0), outline=self.GD, width=1.3)
        for k in range(41):
            x = 66 + k * (952 - 66) / 40
            c.line([(x, 291), (x, 298 if k % 5 == 0 else 294)], self.GD if k % 5 == 0 else self.GF, 1.3)

    def logo(self, c, cx, cy, rad):
        c.rect(cx - rad, cy - rad * 0.8, cx + rad, cy + rad * 0.8, fill=(0, 16, 2), outline=self.G, width=1.8)
        c.text(cx - rad * 0.62, cy - 1, ">", rad * 1.05, self.G, path=MONO)
        c.rect(cx - rad * 0.02, cy + rad * 0.22, cx + rad * 0.56, cy + rad * 0.38, fill=self.G)

    def main_post(self, c):
        c.text(58, 402, "AUDIO CORE :: 44100 HZ :: 2CH :: OK", 13.5, self.GD, path=MONO)
        c.text(880, 402, "[ONLINE]", 13.5, self.GD, anchor="r", path=MONO)

    def eq_scale(self, c, marks):
        for y, word in marks:
            c.text(203, y, word, 17, self.G, anchor="m", path=MONO)
            c.line([(140, y), (160, y)], self.GD, 1.3)
            c.line([(246, y), (266, y)], self.GD, 1.3)

    def eq_slot(self, c, x, top, bottom, marks):
        y = top
        while y < bottom:
            c.rect(x - 1.5, y, x + 1.5, min(y + 5, bottom), fill=self.GD)
            y += 9
        for y, _ in marks:
            c.line([(x - 23, y), (x - 12, y)], self.G, 1.4)
            c.line([(x + 12, y), (x + 23, y)], self.G, 1.4)
        for y in (187, 208, 229, 272, 293, 314):
            c.line([(x - 17, y), (x - 12, y)], self.GF, 1.2)
            c.line([(x + 12, y), (x + 17, y)], self.GF, 1.2)

    def label(self, c, x, y, s):
        c.text(x, y, s, 20, self.G, anchor="m", path=MONO)

    def listbox(self, c, l, t, r, b):
        c.rect(l, t, r, b, fill=(0, 2, 0), outline=self.GD, width=1.4)
        for x, y in ((l, t), (r, t), (l, b), (r, b)):
            c.line([(x - 5, y), (x + 5, y)], self.G, 1.8)
            c.line([(x, y - 5), (x, y + 5)], self.G, 1.8)

    def mini(self, c, rects):
        for r, kind in zip(rects, ("prev", "play", "pause", "stop", "next", "eject")):
            icon(c, kind, (r[0] + r[2]) / 2, (r[1] + r[3]) / 2, 8, self.G)

    def grip(self, c, r):
        l, t, rr, b = r
        for k in range(4):
            d = 12 + k * 10
            c.line([(rr - 10 - d, b - 12), (rr - 10, b - 12 - d)], self.G if k == 3 else self.GD, 1.8)

    def handle(self, name, w, h):
        c = C(w, h)
        dark = (0, 24, 0)
        if name == "handle_seek":
            c.rect(10, 8, 102, 26, fill=self.G)
            for x in (50, 56, 62):
                c.line([(x, 11), (x, 23)], dark, 2)
        elif name == "handle_vol":
            c.rect(8, 5, 38, 22, fill=self.G)
            c.line([(23, 8), (23, 19)], dark, 2.4)
        elif name == "handle_eq":
            c.rect(4, 13, 27, 29, fill=self.G)
            c.line([(8, 21), (23, 21)], dark, 2.4)
        else:
            c.rect(6, 6, 16, 64, fill=self.G)
        return c.out()

    def rb(self, w, h, text, lit=False, lamp=None):
        c = C(w, h, self.BG)
        c.rect(2, 2, w - 2, h - 2, fill=self.G if lit else (0, 16, 2), outline=self.G, width=1.6)
        cx = w / 2
        if lamp is not None:
            c.rect(10, 9, 19, h - 9, fill=GREEN if lamp else (70, 78, 70))
            cx += 10
        size = 17 if len(text) > 7 else 19
        c.text(cx, h / 2 + 0.5, text, size, (0, 24, 0) if lit else self.G, anchor="m", path=MONO)
        return c.out()

    def tb(self, kind):
        c = C(34, 34, self.BG)
        self._glyph(c, (0, 0, 34, 34), kind)
        return c.out()

    def icon(self):
        c = C(260, 260, self.BG)
        c.rect(6, 6, 254, 254, outline=self.G, width=4)
        c.rect(16, 16, 244, 244, outline=self.GF, width=3)
        self.logo(c, 130, 130, 96)
        return self.finish(c.out(rgb=True))

    def finish(self, im):
        """The soft light of a picture tube."""
        rgb = im.convert("RGB")
        glow = rgb.filter(ImageFilter.GaussianBlur(3.2)).point(lambda v: int(v * 0.55))
        out = ImageChops.screen(rgb, glow)
        # no halo around the lamps: the program darkens a lamp by its green,
        # and a darkened halo would show as a grey smudge
        for box in getattr(self, "leds", []):
            out.paste(rgb.crop(box), box[:2])
        return out


# ============================================================== Block World
class Block:
    """A world of blocks: stone, dirt with grass, planks, chunky pixels."""

    name = "Block World"
    # colours of what the program draws itself (colors.json)
    colors = {
        "text": "#fcfcfc",
        "label": "#c6c6c6",
        "current": "#ffff55",
        "selected": "#3c6a24",
        "frame": "#555555",
        "vis_low": "#5aa83c",
        "vis_mid": "#ffd83d",
        "vis_high": "#e84a3a",
        "vis_peak": "#ffffff",
        "eq_low": "#7ec44c",
        "eq_high": "#ffd83d",
    }
    P = 3
    WHITE = (252, 252, 252)
    SHADOW = (40, 40, 40)
    GRASS = ((126, 196, 76), (106, 172, 62), (84, 142, 48))
    DIRT = (134, 96, 67)
    _tiles = {}

    def tex(self, kind):
        if kind in self._tiles:
            return self._tiles[kind]
        r = random.Random({"stone": 3, "dirt": 4, "planks": 5}[kind])
        im = Image.new("RGB", (16, 16))
        for y in range(16):
            for x in range(16):
                if kind == "stone":
                    v = 126 + r.choice((-16, -8, -3, 0, 0, 0, 4, 9))
                    col = (v, v, v)
                elif kind == "dirt":
                    d = r.choice((-22, -12, 0, 0, 0, 8, 14))
                    col = (self.DIRT[0] + d, self.DIRT[1] + d, self.DIRT[2] + d)
                else:
                    d = r.choice((-8, -3, 0, 0, 5)) - (42 if y % 4 == 3 else 0)
                    col = (168 + d, 136 + d, 84 + d)
                im.putpixel((x, y), col)
        self._tiles[kind] = im
        return im

    def tile(self, c, l, t, r, b, kind):
        size = 16 * self.P * SS
        big = self.tex(kind).resize((size, size), Image.NEAREST)
        L, T, R, B = (round(v * SS) for v in (l, t, r, b))
        patch = Image.new("RGB", (R - L, B - T))
        for ty in range(T // size, B // size + 1):
            for tx in range(L // size, R // size + 1):
                patch.paste(big, (tx * size - L, ty * size - T))
        c.im.paste(patch, (L, T))
        c.d = ImageDraw.Draw(c.im)

    def bevel(self, c, l, t, r, b, face, hi, lo, w=3):
        c.rect(l, t, r, b, fill=(0, 0, 0))
        c.rect(l + w, t + w, r - w, b - w, fill=face)
        c.rect(l + w, t + w, r - w, t + 2 * w, fill=hi)
        c.rect(l + w, t + w, l + 2 * w, b - w, fill=hi)
        c.rect(l + w, b - 2 * w, r - w, b - w, fill=lo)
        c.rect(r - 2 * w, t + w, r - w, b - w, fill=lo)

    def sunk(self, c, l, t, r, b, fill=(0, 0, 0), w=3):
        """An inventory slot: dark edge above and left, light edge below and right."""
        c.rect(l, t, r, b, fill=(226, 226, 226))
        c.rect(l, t, r - w, b - w, fill=(46, 46, 46))
        c.rect(l + w, t + w, r - w, b - w, fill=fill)

    def ptext(self, c, x, y, s, p=3, fill=None, anchor="l", fpx=11, shadow=True):
        """Text made of big pixels, its middle at y."""
        f = ImageFont.truetype(MONO, fpx)
        w = int(f.getlength(s)) + 2
        im = Image.new("1", (w, fpx + 4), 0)
        d = ImageDraw.Draw(im)
        d.fontmode = "1"
        d.text((0, 0), s, font=f, fill=1)
        box = im.getbbox() or (0, 0, 1, 1)
        im = im.crop(box)
        k = p * SS
        big = im.resize((im.width * k, im.height * k), Image.NEAREST).convert("L")
        x0 = round(x * SS - (big.width if anchor == "r" else big.width / 2 if anchor == "m" else 0))
        y0 = round(y * SS - big.height / 2)
        if shadow:
            c.im.paste(Image.new("RGB", big.size, self.SHADOW), (x0 + k, y0 + k), big)
        c.im.paste(Image.new("RGB", big.size, fill or self.WHITE), (x0, y0), big)
        c.d = ImageDraw.Draw(c.im)
        return big.width / SS

    def tri(self, c, cx, cy, n, p, d, fill):
        """A triangle of steps; cx is its blunt side."""
        for j in range(n):
            half = (n - j) * p - p / 2
            if d == "r":
                c.rect(cx + j * p, cy - half, cx + (j + 1) * p, cy + half, fill=fill)
            elif d == "l":
                c.rect(cx - (j + 1) * p, cy - half, cx - j * p, cy + half, fill=fill)
            else:
                c.rect(cx - half, cy - (j + 1) * p, cx + half, cy - j * p, fill=fill)

    def sign(self, c, kind, cx, cy, n, p, fill):
        w = n * p
        if kind == "play":
            self.tri(c, cx - w / 2, cy, n, p, "r", fill)
        elif kind == "pause":
            c.rect(cx - w * 0.6, cy - w + p / 2, cx - w * 0.6 + 2 * p, cy + w - p / 2, fill=fill)
            c.rect(cx + w * 0.6 - 2 * p, cy - w + p / 2, cx + w * 0.6, cy + w - p / 2, fill=fill)
        elif kind == "stop":
            c.rect(cx - w * 0.75, cy - w * 0.75, cx + w * 0.75, cy + w * 0.75, fill=fill)
        elif kind == "next":
            self.tri(c, cx - w * 0.75, cy, n, p, "r", fill)
            c.rect(cx + w * 0.4, cy - w + p / 2, cx + w * 0.4 + 2 * p, cy + w - p / 2, fill=fill)
        elif kind == "prev":
            self.tri(c, cx + w * 0.75, cy, n, p, "l", fill)
            c.rect(cx - w * 0.4 - 2 * p, cy - w + p / 2, cx - w * 0.4, cy + w - p / 2, fill=fill)
        else:
            self.tri(c, cx, cy + p, n, p, "u", fill)
            c.rect(cx - w + p / 2, cy + 2 * p, cx + w - p / 2, cy + 4 * p, fill=fill)

    def bar_color(self, y):
        """The title bar where it is plain: three greens of grass, then dirt."""
        return self.GRASS[0] if y < 6 else self.GRASS[1] if y < 9 else self.GRASS[2] if y < 12 else self.DIRT

    def canvas(self, w, h, kind):
        c = C(w, h)
        self.tile(c, 0, 0, w, h, "stone")
        if kind in ("pl", "radio"):
            # posts beside the list: the same in every row, so they can stretch
            width = 21 if kind == "pl" else 9
            r = random.Random(8)
            for x0 in (3, w - 3 - width):
                for k in range(width // 3):
                    d = r.choice((-26, -12, 0, 0, 10))
                    c.rect(x0 + k * 3, 57, x0 + k * 3 + 3, h - 3, fill=(112 + d, 84 + d, 50 + d))
        c.rect(0, 0, w, h, outline=(0, 0, 0), width=3)
        return c

    def _key(self, c, r, glyph):
        l, t, rr, b = r
        cx, cy = (l + rr) // 2, (t + b) // 2
        self.bevel(c, cx - 14, cy - 13, cx + 13, cy + 14, (140, 140, 140), (205, 205, 205), (86, 86, 86), 2)
        if glyph == "min":
            c.rect(cx - 7, cy + 4, cx + 6, cy + 7, fill=self.WHITE)
        elif glyph == "shade":
            c.rect(cx - 7, cy - 6, cx + 6, cy + 7, outline=self.WHITE, width=3)
        elif glyph == "close":
            for k in range(-2, 3):
                c.rect(cx - 2 + k * 3, cy - 1 + k * 3, cx + 1 + k * 3, cy + 2 + k * 3, fill=(255, 84, 84))
                c.rect(cx - 2 + k * 3, cy - 1 - k * 3, cx + 1 + k * 3, cy + 2 - k * 3, fill=(255, 84, 84))
        else:
            for dy in (-6, 0, 6):
                c.rect(cx - 7, cy + dy - 1, cx + 6, cy + dy + 2, fill=self.WHITE)

    def titlebar(self, c, title, bar, menu=None, mn=None, shade=None, close=None, right=878):
        w = c.w
        self.tile(c, 3, 3, w - 3, bar, "dirt")
        r = random.Random(21)
        for x in range(3, w - 3, 3):
            c.rect(x, 3, x + 3, 6, fill=self.GRASS[0])
            c.rect(x, 6, x + 3, 9, fill=r.choice(self.GRASS[:2]))
            drop = r.choice((9, 12, 12, 15))
            c.rect(x, 9, x + 3, drop, fill=r.choice(self.GRASS[1:]))
        # the two columns the program repeats are plain
        for x0 in (348, 381):
            c.rows(x0, 3, x0 + 15, bar, self.bar_color)
        c.rect(3, bar, w - 3, bar + 3, fill=(0, 0, 0))
        self.ptext(c, 410, (bar + 14) / 2, title, 2, fpx=19)
        for rr, g in ((menu, "menu"), (mn, "min"), (shade, "shade"), (close, "close")):
            if rr:
                self._key(c, rr, g)

    def screen(self, c, l, t, r, b, kind="num", on="panel"):
        if on == "deck":
            c.rect(l - 6, t - 6, r + 6, b + 6, fill=(0, 0, 0), outline=(74, 74, 74), width=2)
            return
        self.sunk(c, l - 8, t - 8, r + 8, b + 8)
        if kind == "graph":
            c.line([(318, 96), (715, 96)], (70, 70, 70), 1.5)
            for k in range(10):
                x = 320 + k * (711 - 320) / 9
                c.line([(x, 66), (x, 124)], (34, 34, 34), 1.5)

    def main_pre(self, c):
        self.sunk(c, 381, 72, 972, 196, fill=(30, 30, 30))
        self.sunk(c, 381, 198, 785, 251, fill=(52, 52, 52))

    def radio_pre(self, c):
        self.sunk(c, 15, 122, 983, 178, fill=(30, 30, 30))

    def word(self, c, x, y, s):
        self.ptext(c, x, y + 1, s, 2, fill=(124, 128, 132), anchor="m", fpx=13, shadow=False)

    def caption(self, c, x, y, s, anchor="l"):
        self.ptext(c, x, y + 1, s, 2, anchor=anchor, fpx=10)

    def slot(self, c, l, t, r, b):
        c.rect(l - 1, t - 1, r + 1, b + 1, fill=(0, 0, 0))

    def btn(self, c, r, text=None, icon_kind=None, led=None, big=False):
        l, t, rr, b = r
        self.bevel(c, l + 2, t + 2, rr - 2, b - 2, (140, 140, 140), (205, 205, 205), (86, 86, 86))
        cx, cy = (l + rr) / 2, (t + b) / 2
        if icon_kind:
            self.sign(c, icon_kind, cx + 3, cy + 3, 5, 3, self.SHADOW)
            self.sign(c, icon_kind, cx, cy, 5, 3, self.WHITE)
        if led:
            ll, lt, lr, lb = led
            my = (lt + lb) / 2
            c.rect(ll + 3, my - 7, ll + 17, my + 7, fill=(30, 40, 30))
            c.rect(ll + 5, my - 5, ll + 15, my + 5, fill=GREEN)
            cx = (lr + rr) / 2 - 3
        if text:
            self.ptext(c, cx, cy, text, 2, anchor="m", fpx=13 if len(text) > 6 else 15)

    def seek(self, c):
        self.sunk(c, 55, 267, 963, 287)

    def note(self, c, cx, cy, p, fill):
        """A music note made of blocks."""
        c.rect(cx + 1 * p, cy - 5 * p, cx + 2 * p, cy + 3 * p, fill=fill)
        c.rect(cx + 2 * p, cy - 5 * p, cx + 5 * p, cy - 3 * p, fill=fill)
        c.rect(cx + 4 * p, cy - 3 * p, cx + 5 * p, cy - 1 * p, fill=fill)
        c.rect(cx - 3 * p, cy + 1 * p, cx + 2 * p, cy + 5 * p, fill=fill)
        c.rect(cx - 4 * p, cy + 2 * p, cx - 3 * p, cy + 4 * p, fill=fill)

    def logo(self, c, cx, cy, rad):
        l, t = round(cx - rad), round(cy - rad)
        self.tile(c, l, t, l + 2 * rad, t + 2 * rad, "planks")
        c.rect(l, t, l + 2 * rad, t + 2 * rad, outline=(0, 0, 0), width=3)
        k = rad / 31 * 3
        self.note(c, cx + k, cy + k, k, self.SHADOW)
        self.note(c, cx, cy, k, self.WHITE)

    def main_post(self, c):
        self.caption(c, 58, 400, "BLOCK AUDIO  *  STEREO  *  44 KHZ")

    def eq_scale(self, c, marks):
        for y, word in marks:
            self.ptext(c, 203, y, word, 2, anchor="m", fpx=12)
            c.rect(140, y - 1, 160, y + 2, fill=self.WHITE)
            c.rect(246, y - 1, 266, y + 2, fill=self.WHITE)

    def eq_slot(self, c, x, top, bottom, marks):
        x = round(x)
        c.rect(x - 6, top - 2, x + 6, bottom + 2, fill=(70, 70, 70))
        c.rect(x - 3, top, x + 3, bottom, fill=(0, 0, 0))
        for y, _ in marks:
            c.rect(x - 24, y - 1, x - 12, y + 2, fill=self.WHITE)
            c.rect(x + 12, y - 1, x + 24, y + 2, fill=self.WHITE)
        for y in (187, 208, 229, 272, 293, 314):
            c.rect(x - 18, y - 1, x - 12, y + 2, fill=(84, 84, 84))
            c.rect(x + 12, y - 1, x + 18, y + 2, fill=(84, 84, 84))

    def label(self, c, x, y, s):
        self.ptext(c, x, y, s, 2, anchor="m", fpx=12)

    def listbox(self, c, l, t, r, b):
        self.sunk(c, l - 3, t - 3, r + 3, b + 3)

    def mini(self, c, rects):
        # shown on the player's title bar in mini mode too: a block of dirt with grass
        c.rect(459, 659, 683, 705, fill=(0, 0, 0))
        c.rows(462, 662, 680, 702, lambda y: self.bar_color(y - 655))
        for r, kind in zip(rects, ("prev", "play", "pause", "stop", "next", "eject")):
            cx, cy = (r[0] + r[2]) / 2, (r[1] + r[3]) / 2 + 2
            self.sign(c, kind, cx + 2, cy + 2, 3, 3, self.SHADOW)
            self.sign(c, kind, cx, cy, 3, 3, self.WHITE)

    def grip(self, c, r):
        l, t, rr, b = r
        for k in range(5):
            c.rect(rr - 14 - k * 6, b - 20 - (4 - k) * 6, rr - 8, b - 14 - (4 - k) * 6, fill=(70, 70, 70))
            c.rect(rr - 14 - k * 6, b - 20 - (4 - k) * 6, rr - 8 - k * 6, b - 17 - (4 - k) * 6, fill=(205, 205, 205))

    def handle(self, name, w, h):
        c = C(w, h)
        if name == "handle_seek":
            c.rect(8, 5, 104, 29, fill=(0, 0, 0))
            c.rect(11, 8, 101, 26, fill=self.DIRT)
            c.rect(11, 8, 101, 14, fill=self.GRASS[1])
            c.rect(11, 8, 101, 11, fill=self.GRASS[0])
            for x in (26, 47, 62, 86):
                c.rect(x, 14, x + 3, 17, fill=self.GRASS[2])
                c.rect(x + 9, 20, x + 12, 23, fill=(104, 72, 48))
        elif name == "handle_vol":
            self.bevel(c, 6, 2, 40, 25, (150, 150, 150), (220, 220, 220), (86, 86, 86), 2)
            c.rect(22, 8, 25, 19, fill=(40, 40, 40))
        elif name == "handle_eq":
            self.bevel(c, 2, 10, 29, 32, (150, 150, 150), (220, 220, 220), (86, 86, 86), 2)
            c.rect(8, 19, 23, 22, fill=(40, 40, 40))
        else:
            self.bevel(c, 4, 5, 18, 65, (150, 150, 150), (220, 220, 220), (86, 86, 86), 2)
        return c.out()

    def rb(self, w, h, text, lit=False, lamp=None):
        c = C(w, h)
        face = ((92, 112, 164), (150, 170, 220), (56, 70, 110)) if lit else ((140, 140, 140), (205, 205, 205), (86, 86, 86))
        self.bevel(c, 0, 0, w, h, *face, w=2)
        cx = w / 2
        if lamp is not None:
            c.rect(8, h / 2 - 7, 22, h / 2 + 7, fill=(30, 40, 30))
            c.rect(10, h / 2 - 5, 20, h / 2 + 5, fill=GREEN if lamp else (100, 104, 100))
            cx += 10
        self.ptext(c, cx, h / 2, text, 2, anchor="m", fpx=11 if len(text) > 7 else 13)
        return c.out()

    def tb(self, kind):
        c = C(34, 34)
        self.tile(c, 0, 0, 34, 34, "dirt")
        self._key(c, (0, 0, 34, 34), kind)
        return c.out()

    def icon(self):
        c = C(260, 260)
        self.logo(c, 130, 130, 124)
        return c.out(rgb=True)

    def finish(self, im):
        return im


# ============================================================== Vice Sunset
IMPACT = FONTS + "impact.ttf"


def pgrad(c, pts, top, bot):
    """A polygon filled with a colour that changes from top to bottom."""
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    l, t, r, b = min(xs), min(ys), max(xs), max(ys)
    w, h = max(1, round((r - l) * SS)), max(1, round((b - t) * SS))
    ramp = Image.linear_gradient("L").resize((w, h))
    img = Image.composite(Image.new("RGBA", (w, h), bot + (255,)), Image.new("RGBA", (w, h), top + (255,)), ramp)
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).polygon([((x - l) * SS, (y - t) * SS) for x, y in pts], fill=255)
    c.im.paste(img, (round(l * SS), round(t * SS)), mask)
    c.d = ImageDraw.Draw(c.im)


class Vice:
    """Poster art of a hot city at dusk: sunset bands, palms, slanted keys, thick ink."""

    name = "Vice Sunset"
    # colours of what the program draws itself (colors.json)
    colors = {
        "text": "#ff8ad8",
        "label": "#ffc890",
        "current": "#ffffff",
        "selected": "#5a1a70",
        "frame": "#28e0d6",
        "vis_low": "#ff40a0",
        "vis_mid": "#ff9628",
        "vis_high": "#ffec6e",
        "vis_peak": "#28e0d6",
        "eq_low": "#28e0d6",
        "eq_high": "#ff4096",
    }
    BASE = (20, 12, 38)
    PINK = (255, 64, 150)
    ORANGE = (255, 150, 40)
    TEAL = (40, 224, 214)
    INK = (0, 0, 0)
    WHITE = (255, 255, 255)

    def dusk(self, t):
        """Sky colour: 0 = high up, 1 = at the horizon."""
        stops = ((0.0, (58, 22, 96)), (0.45, (200, 44, 136)), (0.8, (255, 110, 70)), (1.0, (255, 190, 70)))
        t = min(1.0, max(0.0, t))
        for k in range(1, len(stops)):
            if t <= stops[k][0]:
                (a, ca), (b, cb) = stops[k - 1], stops[k]
                f = (t - a) / (b - a)
                return tuple(int(ca[i] + (cb[i] - ca[i]) * f) for i in range(3))
        return stops[-1][1]

    def palm(self, c, x, base, h, lean=1):
        top = (x + lean * h * 0.22, base - h)
        c.line([(x, base), (x + lean * h * 0.08, base - h * 0.5), top], self.INK, max(2.0, h * 0.07))
        for ang, ln in ((-160, 0.55), (-125, 0.6), (-95, 0.5), (-60, 0.6), (-25, 0.58), (10, 0.45), (170, 0.45)):
            a = math.radians(ang)
            mid = (top[0] + math.cos(a) * h * ln * 0.55, top[1] + math.sin(a) * h * ln * 0.55 - h * 0.05)
            end = (top[0] + math.cos(a) * h * ln, top[1] + math.sin(a) * h * ln + h * 0.16)
            c.line([top, mid, end], self.INK, max(1.8, h * 0.06))

    def skyline(self, c, x0, x1, base, hi, seed):
        r = random.Random(seed)
        x = x0
        while x < x1:
            w = r.choice((8, 10, 12, 16, 20))
            hh = r.uniform(hi * 0.25, hi)
            c.rect(x, base - hh, min(x + w, x1), base, fill=self.INK)
            if r.random() < 0.3:
                c.rect(x + w / 2 - 0.8, base - hh - 5, x + w / 2 + 0.8, base - hh, fill=self.INK)
            x += w + r.choice((0, 0, 2))

    def canvas(self, w, h, kind):
        c = C(w, h, self.BASE)
        if kind in ("main", "eq"):
            # dusk over a far city, along the bottom
            top = h - 27
            c.rows(3, top, w - 3, h - 9, lambda y: self.dusk(0.35 + 0.65 * (y - top) / 18))
            self.skyline(c, 3, w - 3, h - 9, 15, 5 if kind == "main" else 9)
            c.rect(3, h - 9, w - 3, h - 3, fill=self.INK)
            # print dots down both edges
            for edge in (0, 1):
                for row in range(18):
                    for col in range(3):
                        rad = 2.6 - col * 0.8
                        x = 12 + col * 7 if edge == 0 else w - 12 - col * 7
                        c.circle(x, 74 + row * 17 + (col % 2) * 8, rad, fill=(120, 34, 110))
        c.rect(0, 0, w, h, outline=self.INK, width=3)
        c.rect(4, 4, w - 4, h - 4, outline=self.PINK, width=1.2)
        return c

    def bar_color(self, y, bar=54):
        return self.dusk((y - 5) / (bar - 5))

    def _key(self, c, r, glyph, color=None):
        l, t, rr, b = r
        cx, cy = (l + rr) / 2, (t + b) / 2
        pts = [(cx - 10, cy - 12), (cx + 15, cy - 12), (cx + 10, cy + 12), (cx - 15, cy + 12)]
        c.poly(pts, self.INK)
        ink = color or self.WHITE
        if glyph == "min":
            c.line([(cx - 6, cy + 5), (cx + 5, cy + 5)], ink, 2.6)
        elif glyph == "shade":
            c.rect(cx - 6, cy - 6, cx + 6, cy + 6, outline=ink, width=2)
        elif glyph == "close":
            c.line([(cx - 6, cy - 6), (cx + 6, cy + 6)], ink, 2.8)
            c.line([(cx - 6, cy + 6), (cx + 6, cy - 6)], ink, 2.8)
        else:
            for dy in (-6, 0, 6):
                c.line([(cx - 6, cy + dy), (cx + 6, cy + dy)], ink, 2.2)

    def titlebar(self, c, title, bar, menu=None, mn=None, shade=None, close=None, right=878):
        w = c.w
        c.rows(5, 5, w - 5, bar, lambda y: self.bar_color(y, bar))
        # the sun going down between two palms
        sun_x, rad = 205, bar * 0.62
        box = [(sun_x - rad) * SS, (bar - rad) * SS, (sun_x + rad) * SS, (bar + rad) * SS]
        c.d.pieslice(box, 180, 360, fill=(255, 236, 130))
        for k, y in enumerate((bar - 5, bar - 11, bar - 16)):
            c.rows(sun_x - rad, y, sun_x + rad, y + 2.4 - k * 0.5, lambda yy: self.bar_color(yy, bar))
        self.palm(c, 112, bar, bar * 0.72, 1)
        self.palm(c, 296, bar, bar * 0.62, -1)
        self.palm(c, 84, bar, bar * 0.46, -1)
        tw = c.text(413, bar / 2 + 3, title, 30, self.INK, spacing=2.4, path=IMPACT)
        c.text(410, bar / 2 + 0.5, title, 30, self.WHITE, spacing=2.4, path=IMPACT)
        self.skyline(c, 410 + tw + 26, right, bar, bar * 0.36, len(title))
        c.rect(3, bar, w - 3, bar + 3, fill=self.INK)
        for r, g in ((menu, "menu"), (mn, "min"), (shade, "shade")):
            if r:
                self._key(c, r, g)
        if close:
            self._key(c, close, "close", self.PINK)

    def screen(self, c, l, t, r, b, kind="num", on="panel"):
        edge = self.TEAL if kind == "num" else self.PINK
        c.rect(l - 9, t - 9, r + 9, b + 9, fill=self.INK)
        c.rect(l - 7.4, t - 7.4, r + 7.4, b + 7.4, fill=edge)
        c.rect(l - 5.8, t - 5.8, r + 5.8, b + 5.8, fill=(0, 0, 0))
        if kind == "graph":
            c.line([(318, 96), (715, 96)], (90, 30, 80), 1.2)
            for k in range(10):
                x = 320 + k * (711 - 320) / 9
                c.line([(x, 66), (x, 124)], (40, 16, 48), 1.2)

    def main_pre(self, c):
        pass

    def radio_pre(self, c):
        pass

    def word(self, c, x, y, s):
        c.text(x, y, s, 23, (122, 122, 134), anchor="m", spacing=1.5)

    def caption(self, c, x, y, s, anchor="l"):
        c.text(x, y, s, 12.5, (255, 150, 200), anchor=anchor, spacing=2.4, var="Bold")

    def slot(self, c, l, t, r, b):
        c.rect(l, t, r, b, fill=(0, 0, 0), outline=self.TEAL, width=1.2)

    def _slab(self, c, l, t, r, b, k, top=None, bot=None, shadow=3.0):
        pts = [(l + k, t), (r, t), (r - k, b), (l, b)]
        c.poly([(x + shadow, y + shadow) for x, y in pts], self.INK)
        pgrad(c, pts, top or self.PINK, bot or self.ORANGE)
        c.line(pts + [pts[0], pts[1]], self.INK, 2.2)
        c.line([(l + k + 4, t + 3.4), (r - 5, t + 3.4)], (255, 210, 220), 1.4)

    def btn(self, c, r, text=None, icon_kind=None, led=None, big=False):
        l, t, rr, b = r
        self._slab(c, l + 2, t + 2, rr - 5, b - 5, 9 if big else 7)
        cx, cy = (l + rr) / 2 - 1.5, (t + b) / 2 - 1.5
        if icon_kind:
            icon(c, icon_kind, cx + 2, cy + 2, 11, self.INK)
            icon(c, icon_kind, cx, cy, 11, self.WHITE)
        if led:
            ll, lt, lr, lb = led
            my = (lt + lb) / 2 - 1
            c.circle(ll + 12, my, 6.4, fill=self.INK)
            c.circle(ll + 12, my, 4.4, fill=GREEN)
            cx = (lr + rr) / 2 - 3
        if text:
            px = 22 if len(text) < 7 else 20
            c.text(cx + 1.8, cy + 2.2, text, px, self.INK, anchor="m", spacing=1.2, path=IMPACT)
            c.text(cx, cy + 0.4, text, px, self.WHITE, anchor="m", spacing=1.2, path=IMPACT)

    def seek(self, c):
        c.rect(56, 268, 962, 286, fill=self.INK)
        c.rect(58, 270, 960, 284, fill=(0, 0, 0), outline=self.PINK, width=1.3)
        for k in range(21):
            x = 66 + k * (952 - 66) / 20
            c.line([(x, 291), (x, 298 if k % 5 == 0 else 294)], self.TEAL, 1.4)

    def logo(self, c, cx, cy, rad):
        c.circle(cx, cy, rad + 2.5, fill=self.INK)
        pts = [(cx + rad * math.cos(math.radians(a)), cy + rad * math.sin(math.radians(a))) for a in range(0, 360, 6)]
        pgrad(c, pts, (255, 236, 110), self.PINK)
        for k in range(4):
            y = cy + rad * (0.12 + k * 0.22)
            c.rect(cx - rad, y, cx + rad, y + rad * (0.05 + k * 0.03), fill=self.BASE)
        c.circle(cx, cy, rad + 1, outline=self.INK, width=2.4)
        self.palm(c, cx + rad * 0.3, cy + rad * 0.95, rad * 1.25, -1)

    def main_post(self, c):
        pass

    def eq_scale(self, c, marks):
        for y, word in marks:
            c.text(203, y, word, 17, self.TEAL, anchor="m", spacing=1.2, var="Bold")
            c.line([(140, y), (160, y)], self.PINK, 1.6)
            c.line([(246, y), (266, y)], self.PINK, 1.6)

    def eq_slot(self, c, x, top, bottom, marks):
        c.rect(x - 6, top - 2, x + 6, bottom + 2, fill=self.INK)
        c.rect(x - 4, top, x + 4, bottom, fill=(0, 0, 0), outline=self.PINK, width=1.2)
        for y, _ in marks:
            c.line([(x - 23, y), (x - 13, y)], self.TEAL, 1.6)
            c.line([(x + 13, y), (x + 23, y)], self.TEAL, 1.6)
        for y in (187, 208, 229, 272, 293, 314):
            c.line([(x - 18, y), (x - 13, y)], (120, 34, 110), 1.2)
            c.line([(x + 13, y), (x + 18, y)], (120, 34, 110), 1.2)

    def label(self, c, x, y, s):
        c.text(x + 1.4, y - 5.6, s, 20, self.INK, anchor="m", spacing=1, path=IMPACT)
        c.text(x, y - 7, s, 20, self.WHITE, anchor="m", spacing=1, path=IMPACT)

    def listbox(self, c, l, t, r, b):
        c.rect(l - 3, t - 3, r + 3, b + 3, fill=self.INK)
        c.rect(l - 1.4, t - 1.4, r + 1.4, b + 1.4, fill=self.PINK)
        c.rect(l, t, r, b, fill=(0, 0, 0))

    def mini(self, c, rects):
        # shown on the player's title bar in mini mode too: the same dusk
        c.rect(459, 659, 683, 705, fill=self.INK)
        c.rows(462, 662, 680, 702, lambda y: self.bar_color(y - 655))
        for r, kind in zip(rects, ("prev", "play", "pause", "stop", "next", "eject")):
            cx, cy = (r[0] + r[2]) / 2, (r[1] + r[3]) / 2
            icon(c, kind, cx + 1.5, cy + 1.5, 8, self.INK)
            icon(c, kind, cx, cy, 8, self.WHITE)

    def grip(self, c, r):
        l, t, rr, b = r
        for k in range(4):
            d = 12 + k * 10
            c.line([(rr - 9 - d, b - 16), (rr - 9, b - 16 - d)], self.TEAL if k % 2 else self.PINK, 2.2)

    def handle(self, name, w, h):
        c = C(w, h)
        if name == "handle_seek":
            self._slab(c, 8, 6, 102, 25, 7, shadow=2.4)
            c.line([(52, 10), (48, 21)], self.WHITE, 2.4)
            c.line([(60, 10), (56, 21)], self.WHITE, 2.4)
        elif name == "handle_vol":
            self._slab(c, 6, 3, 38, 21, 4, self.TEAL, (20, 140, 200), shadow=2)
        elif name == "handle_eq":
            self._slab(c, 3, 11, 27, 28, 3, shadow=2)
            c.line([(9, 19.5), (21, 19.5)], self.WHITE, 2.2)
        else:
            c.rect(4, 4, 18, 66, fill=self.INK, radius=3)
            c.grad(6, 6, 16, 64, self.PINK, self.ORANGE, radius=2)
        return c.out()

    def rb(self, w, h, text, lit=False, lamp=None):
        c = C(w, h)
        if lit:
            self._slab(c, 1, 2, w - 4, h - 5, 6, self.TEAL, (20, 140, 200))
        else:
            self._slab(c, 1, 2, w - 4, h - 5, 6)
        cx, cy = w / 2 - 1.5, h / 2 - 1.5
        if lamp is not None:
            c.circle(18, cy, 6.4, fill=self.INK)
            c.circle(18, cy, 4.4, fill=GREEN if lamp else (110, 110, 118))
            cx += 9
        px = 17.5 if len(text) > 7 else 19
        c.text(cx + 1.6, cy + 2, text, px, self.INK, anchor="m", spacing=0.8, path=IMPACT)
        c.text(cx, cy + 0.4, text, px, self.WHITE, anchor="m", spacing=0.8, path=IMPACT)
        return c.out()

    def tb(self, kind):
        c = C(34, 34)
        c.rows(0, 0, 34, 34, lambda y: self.bar_color(y + 4, 44))
        self._key(c, (0, 0, 34, 34), kind, self.PINK if kind == "close" else None)
        return c.out()

    def icon(self):
        c = C(260, 260, self.BASE)
        c.rect(0, 0, 260, 260, outline=self.INK, width=5)
        c.rect(7, 7, 253, 253, outline=self.PINK, width=2.5)
        self.logo(c, 130, 130, 96)
        return c.out(rgb=True)

    def finish(self, im):
        return im


# =================================================================== layout
EQ_X = [97.5, 308.0, 373.0, 438.0, 504.0, 569.0, 634.5, 699.0, 765.0, 830.0, 896.0]
MARKS = ((166, "+12 dB"), (250.5, "0 dB"), (335, "-12 dB"))
MINIS = ((466, 664, 496, 700), (500, 664, 535, 700), (538, 664, 572, 700), (574, 664, 606, 700), (608, 664, 638, 700), (640, 664, 676, 700))


def make_main(T):
    c = T.canvas(W, 421, "main")
    T.titlebar(c, "SNAZZAMP", 54, menu=(12, 8, 54, 46), mn=(892, 8, 925, 48), shade=(926, 8, 958, 48), close=(959, 8, 994, 48))
    T.main_pre(c)
    T.screen(c, 39, 82, 370, 230, "vis")
    T.screen(c, 393, 86, 960, 127, "title", on="deck")
    T.screen(c, 392, 148, 459, 184, "num", on="deck")
    T.screen(c, 557, 148, 608, 184, "num", on="deck")
    T.word(c, 823, 168, "mono")
    T.word(c, 918, 168, "stereo")
    T.caption(c, 393, 207, "VOLUME")
    T.caption(c, 652, 207, "BALANCE")
    T.slot(c, 390, 220, 630, 233)
    T.slot(c, 650, 220, 775, 233)
    T.btn(c, (793, 209, 872, 245), text="EQ", led=(804, 216, 828, 238))
    T.btn(c, (881, 209, 959, 245), text="PL", led=(889, 216, 913, 238))
    T.seek(c)
    for r, kind in (
        ((56, 318, 133, 380), "prev"),
        ((141, 318, 216, 380), "play"),
        ((224, 318, 300, 380), "pause"),
        ((309, 318, 385, 380), "stop"),
        ((391, 318, 469, 380), "next"),
        ((494, 320, 574, 378), "eject"),
    ):
        T.btn(c, r, icon_kind=kind, big=True)
    T.btn(c, (601, 326, 758, 372), text="SHUFFLE", led=(611, 334, 636, 356))
    T.btn(c, (767, 326, 861, 372), text="RPT", led=(776, 334, 801, 356))
    T.logo(c, 936.5, 354, 31)
    T.main_post(c)
    return T.finish(c.out(rgb=True))


def make_eq(T):
    c = T.canvas(W, 421, "eq")
    T.titlebar(c, "EQUALIZER", 54, shade=(924, 8, 957, 46), close=(959, 8, 994, 46))
    T.btn(c, (50, 64, 137, 107), text="ON", led=(58, 72, 82, 95))
    T.btn(c, (146, 64, 258, 107), text="AUTO", led=(154, 72, 178, 95))
    T.screen(c, 321, 68, 712, 121, "graph")
    T.btn(c, (786, 65, 946, 107), text="PRESETS")
    T.eq_scale(c, MARKS)
    words = ("PREAMP", "70", "180", "320", "600", "1K", "3K", "6K", "12K", "14K", "16K")
    for x, word in zip(EQ_X, words):
        T.eq_slot(c, x, 145, 356, MARKS)
        T.label(c, x, 383, word)
    return T.finish(c.out(rgb=True))


def make_pl(T):
    c = T.canvas(W, 734, "pl")
    T.titlebar(c, "PLAYLIST", 54, shade=(924, 8, 957, 46), close=(959, 8, 994, 46))
    T.listbox(c, 30, 63, 970, 602)
    for r, word in (((38, 616, 128, 681), "ADD"), ((144, 616, 233, 681), "REM"), ((250, 616, 339, 681), "SEL"), ((356, 616, 445, 681), "MISC")):
        T.btn(c, r, text=word)
    T.screen(c, 478, 622, 798, 647, "num")
    T.mini(c, MINIS)
    T.screen(c, 690, 674, 798, 690, "num")
    T.btn(c, (826, 616, 919, 681), text="OPTS")
    T.grip(c, (924, 652, 984, 712))
    return T.finish(c.out(rgb=True))


def make_radio(T):
    c = T.canvas(W, 734, "radio")
    T.titlebar(c, "RADIO", 44, right=924)
    T.radio_pre(c)
    T.screen(c, 29, 68, 698, 91, "num")
    T.listbox(c, 15, 189, 988, 626)
    T.screen(c, 347, 658, 654, 681, "num")
    T.grip(c, (936, 670, 994, 728))
    return T.finish(c.out(rgb=True))


def build(T):
    out = f"skins/{T.name}"
    os.makedirs(out, exist_ok=True)
    save = lambda im, name: im.save(f"{out}/{name}.png", optimize=True)
    with open(f"{out}/colors.json", "w", newline="\n") as f:
        json.dump(T.colors, f, indent=2)
        f.write("\n")
    save(make_main(T), "main")
    save(make_eq(T), "eq")
    save(make_pl(T), "pl")
    save(make_radio(T), "radio")
    for name, (w, h) in (("handle_seek", (112, 34)), ("handle_vol", (46, 27)), ("handle_eq", (31, 42)), ("handle_scroll", (22, 70))):
        save(T.handle(name, w, h), name)
    save(T.icon(), "icon")
    for name, w, h, word in (
        ("rb_search", 117, 40, "SEARCH"),
        ("rb_country", 118, 40, "COUNTRY"),
        ("rb_genre", 101, 40, "GENRE"),
        ("rb_favorites", 125, 40, "FAVORITES"),
        ("rb_play", 80, 38, "PLAY"),
        ("rb_add", 70, 38, "ADD"),
        ("rb_addall", 133, 38, "ADD ALL"),
    ):
        save(T.rb(w, h, word), name)
    save(T.rb(125, 40, "FAVORITES", lit=True), "rb_favorites_down")
    save(T.rb(101, 36, "RADIO", lamp=False), "rb_radio_off")
    save(T.rb(101, 36, "RADIO", lamp=True), "rb_radio_on")
    save(T.tb("menu"), "rb_menu")
    save(T.tb("close"), "rb_close")
    print("written to", out)


if __name__ == "__main__":
    themes = [HiFi(), Cassette(), Terminal(), Block(), Vice()]
    wanted = [a.lower() for a in sys.argv[1:]]
    for T in themes:
        if not wanted or any(w in T.name.lower() for w in wanted):
            build(T)
