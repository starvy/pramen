"""Portraits of people who never lived, drawn with Pillow: paper silhouettes and studio cards.

Figures are measured in hundredths of the height of a head, with the middle of the head at (0, 0).
"""

import random

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont, ImageOps

FINE = 2  # edges are drawn this much larger and then reduced


def curve(points, steps=10, closed=True):
    """A smooth line through all points."""
    n = len(points)
    at = (lambda i: points[i % n]) if closed else (lambda i: points[max(0, min(n - 1, i))])
    line = []
    for i in range(n if closed else n - 1):
        a, b, c, d = at(i - 1), at(i), at(i + 1), at(i + 2)
        for k in range(steps):
            t = k / steps
            line.append(tuple(
                0.5 * (2 * q + (r - p) * t + (2 * p - 5 * q + 4 * r - s) * t * t + (3 * q - p - 3 * r + s) * t ** 3)
                for p, q, r, s in zip(a, b, c, d)
            ))
    return line if closed else [*line, points[-1]]


def ellipse(x, y, rx, ry):
    return [(x, y - ry), (x + 0.707 * rx, y - 0.707 * ry), (x + rx, y), (x + 0.707 * rx, y + 0.707 * ry),
            (x, y + ry), (x - 0.707 * rx, y + 0.707 * ry), (x - rx, y), (x - 0.707 * rx, y - 0.707 * ry)]


class Drawing:
    """A grey picture that is painted from dark to light with soft and sharp shapes."""

    def __init__(self, size, tone):
        self.image = Image.new("L", size, tone)
        self.place(0, 0, 1)

    def place(self, x, y, scale, turn=1):
        """Where the middle of the next head is, how large a hundredth of it is, and which way it looks."""
        self.x, self.y, self.scale, self.turn = x, y, scale, turn

    def mask(self, points, blur=0.0, smooth=True, line=None):
        w, h = self.image.size
        points = curve(points, closed=line is None) if smooth else points
        points = [(self.x + self.turn * px * self.scale, self.y + py * self.scale) for px, py in points]
        # Only the part that the shape and its blur can reach is worked on.
        reach = 3 + (3 * blur + (line or 0)) * self.scale
        left, right = min(x for x, _ in points) - reach, max(x for x, _ in points) + reach
        top, bottom = min(y for _, y in points) - reach, max(y for _, y in points) + reach
        left, top = max(0, int(left)), max(0, int(top))
        size = max(1, min(w, int(right) + 1) - left), max(1, min(h, int(bottom) + 1) - top)
        points = [((x - left) * FINE, (y - top) * FINE) for x, y in points]
        mask = Image.new("L", (size[0] * FINE, size[1] * FINE))
        draw = ImageDraw.Draw(mask)
        if line is None:
            draw.polygon(points, fill=255)
        else:
            width = max(1, round(line * self.scale * FINE))
            draw.line(points, fill=255, width=width, joint="curve")
            for x, y in (points[0], points[-1]):
                draw.ellipse((x - width / 2, y - width / 2, x + width / 2, y + width / 2), fill=255)
        mask = mask.resize(size, Image.BOX)
        if blur:
            mask = mask.filter(ImageFilter.GaussianBlur(blur * self.scale))
        whole = Image.new("L", (w, h))
        whole.paste(mask, (left, top))
        return whole

    def paint(self, points, tone, strength=1.0, blur=0.0, inside=None, smooth=True, line=None):
        mask = self.mask(points, blur, smooth, line)
        if inside is not None:
            mask = ImageChops.multiply(mask, inside)
        if strength < 1:
            mask = mask.point(lambda v: int(v * strength))
        self.image.paste(tone, (0, 0), mask)
        return mask


def noise(size, grain, strength):
    small = Image.effect_noise((size[0] // grain + 1, size[1] // grain + 1), strength)
    return small.resize(size, Image.BICUBIC)


def tinted(grey, dark, middle, light):
    return ImageOps.colorize(grey, dark, light, middle)


# ---- cut from black paper -------------------------------------------------------------------------------

def silhouette(nose=0, brow=0, chin=0, lip=0, hair="short", collar="shirt", turn=1):
    size = (760, 960)
    card = Image.new("L", size, 214)
    card = Image.blend(card, noise(size, 7, 26), 0.16)
    cut = Drawing(size, 0)
    cut.place(384, 400, 4.1, turn)
    cut.image = Image.new("L", size, 0)
    head = [
        (0, -49), (-17, -46), (-29, -38), (-35 - brow, -25), (-36.5 - brow, -14), (-34, -5),
        (-39 - nose * 0.5, 3), (-46 - nose, 11), (-44.5 - nose * 0.8, 15), (-36, 17), (-39.5 - lip, 21), (-39.5 - lip, 24), (-35, 26.5),
        (-38.5 - lip * 0.7, 30), (-37, 34), (-33.5, 37), (-36 - chin, 42), (-34 - chin, 48.5), (-25, 52), (-9, 49), (0, 56),
        (0, 74), (26, 76), (25, 54), (29, 36), (37, 18), (42, -2), (40, -24), (29, -40), (15, -48),
    ]
    cut.paint(head, 255)
    bust = {
        "shirt": [(-6, 64), (-17, 78), (-40, 92), (-56, 112), (-58, 150), (70, 150), (68, 112), (54, 92), (34, 78), (24, 64)],
        "dress": [(-3, 64), (-12, 78), (-34, 92), (-52, 112), (-54, 150), (60, 150), (58, 110), (46, 92), (30, 80), (23, 64)],
    }[collar]
    cut.paint(bust, 255)
    if collar == "shirt":
        cut.paint([(-10, 52), (-13, 64), (-10, 74), (10, 78), (28, 72), (29, 58), (10, 60)], 255)
        cut.paint([(-9, 70), (-23, 65), (-28, 72), (-22, 80), (-9, 77)], 255)  # bow of the neckcloth
    else:
        for x, y in ((-9, 72), (-1, 76), (8, 77), (17, 75), (25, 70)):
            cut.paint(ellipse(x, y, 6, 4.6), 255)
    if hair == "short":
        cut.paint([(-27, -37), (-33, -46), (-24, -53), (-6, -55), (14, -53), (32, -43), (43, -26), (45, -4), (42, 14), (35, 27), (30, 26), (24, 0), (0, -36)], 255)
    elif hair == "bun":
        cut.paint([(-27, -37), (-22, -48), (-4, -54), (18, -52), (35, -40), (43, -20), (42, 2), (33, 16), (20, -8)], 255)
        cut.paint([(34, -34), (46, -37), (59, -30), (62, -17), (54, -6), (41, -8), (34, -18)], 255)
        cut.paint([(37, 4), (34, 14), (38, 21), (43, 13)], 255)
    shape = cut.image
    paper = Image.blend(Image.new("L", size, 34), noise(size, 3, 40), 0.1)
    # The black paper is a little thicker than none.
    shadow = ImageChops.offset(shape, 3, 5).filter(ImageFilter.GaussianBlur(4))
    card.paste(150, (0, 0), shadow.point(lambda v: v // 2))
    card.paste(paper, (0, 0), shape)
    around = Image.new("L", size, 116)
    around = Image.blend(around, noise(size, 5, 40), 0.18)
    oval = Drawing(size, 0)
    oval.place(380, 468, 1)
    inside = oval.mask(ellipse(0, 0, 318, 404))
    rim = oval.mask(ellipse(0, 0, 331, 418))
    around.paste(208, (0, 0), rim)
    around.paste(70, (0, 0), oval.mask(ellipse(0, 0, 322, 408), 2.5))
    around.paste(card, (0, 0), inside)
    picture = tinted(around, (24, 20, 17), (148, 122, 92), (247, 239, 222))
    return picture, frame(388, 440, 4.1, 146, size, turn)


def frame(x, y, scale, width, size, turn=1):
    """A square around head and shoulders, in fractions of the picture."""
    side = width * scale
    left, top = x + turn * 2 * scale - side / 2, y - side / 2
    return ",".join(f"{v:.3f}" for v in (left / size[0], top / size[1], side / size[0], side / size[1]))


# ---- taken at the studio --------------------------------------------------------------------------------

def backdrop(size, tone):
    w, h = size
    cloth = Image.blend(Image.new("L", size, tone), noise(size, 110, 60), 0.3)
    glow = Drawing(size, 0)
    glow.place(w * 0.42, h * 0.36, 1)
    cloth.paste(min(255, tone + 52), (0, 0), glow.mask(ellipse(0, 0, w * 0.42, h * 0.36), 90).point(lambda v: int(v * 0.8)))
    return cloth


def person(d, look):
    """Paints one figure. The light comes from the left, as it did from the window of the studio."""
    skin, dark, hair = look.get("skin", 200), look.get("cloth", 60), look.get("hair", 60)
    woman = look.get("woman", False)
    wide = look.get("wide", 1.0)  # of the face
    style = look["style"]

    def hairy(points, tone=hair, blur=0.5, **more):
        return d.paint([(x * wide, y) for x, y in points], tone, blur=blur, **more)

    # hair behind the head
    if style == "bun":
        hairy([(-39, -10), (-41, -36), (-25, -57), (0, -64), (25, -57), (41, -36), (39, -10), (32, 12), (-32, 12)])
        hairy(ellipse(2, -63, 18, 13))
        hairy([(-10, -67), (0, -72), (10, -69)], hair + 45, strength=0.5, blur=2, line=2.5)
    elif style == "waves":
        hairy([(-41, 2), (-45, -26), (-33, -52), (0, -61), (33, -52), (45, -26), (43, 4), (46, 26), (37, 38), (24, 34), (-24, 34), (-37, 38), (-46, 24)])
    elif style == "crown":
        hairy([(-40, -4), (-43, -34), (-26, -54), (0, -60), (26, -54), (43, -34), (40, -4), (31, 14), (-31, 14)])

    # shoulders
    drop = 4 if woman else 0
    reach = 66 if woman else 80
    body = [(-13, 50), (-21, 63), (-46, 74 + drop), (-reach, 90 + drop), (-reach - 9, 128), (-reach - 12, 230), (reach + 12, 230), (reach + 9, 128), (reach, 90 + drop), (46, 74 + drop), (21, 63), (13, 50)]
    cloth = d.paint(body, dark, blur=0.35)
    d.paint([(-reach, 88), (-40, 78), (-34, 130), (-44, 230), (-reach - 8, 230)], dark + 34, strength=0.75, blur=9, inside=cloth)
    d.paint([(26, 84), (reach + 12, 96), (reach + 16, 230), (30, 230)], max(8, dark - 34), strength=0.8, blur=11, inside=cloth)

    # neck, with the shadow of the chin on it
    neck = d.paint([(-19, 26), (-19, 58), (-25, 70), (0, 84), (25, 70), (19, 58), (19, 26)], skin - 26, blur=0.4)
    d.paint([(-20, 34), (-8, 56), (14, 60), (26, 44), (26, 84), (10, 84), (4, 60)], skin - 88, strength=0.75, blur=5, inside=neck)

    dress(d, look, cloth, dark)

    # ears, then the face
    for side in (-1, 1):
        if style not in ("waves",):
            d.paint(ellipse(side * 36.5 * wide, 2, 5, 10), skin - (18 if side < 0 else 70), blur=0.5)
    jaw = look.get("jaw", 1.0)
    face = d.paint([
        (0, -50), (22 * wide, -46), (34 * wide, -30), (36 * wide, -8), (34 * wide, 14), (27 * wide * jaw, 34), (14 * jaw, 47), (0, 51),
        (-14 * jaw, 47), (-27 * wide * jaw, 34), (-34 * wide, 14), (-36 * wide, -8), (-34 * wide, -30), (-22 * wide, -46),
    ], skin, blur=0.4)
    d.paint([(12, -56), (24, -30), (22, 0), (27, 20), (14, 40), (4, 56), (50, 56), (50, -56)], skin - 74, strength=0.62, blur=8, inside=face)
    d.paint([(-40, 20), (-26, 30), (-14, 46), (0, 53), (-20, 60), (-44, 50)], skin - 60, strength=0.5, blur=5, inside=face)
    d.paint(ellipse(-15, -28, 14, 11), min(250, skin + 26), strength=0.7, blur=8, inside=face)
    d.paint(ellipse(-20, 12, 9, 9), min(250, skin + 24), strength=0.7, blur=6, inside=face)

    # features: hardly more than their shadows
    deep = skin - 112
    for side in (-1, 1):
        x = side * 14.5 * wide
        d.paint(ellipse(x, -6.5, 10.5, 6.5), skin - 74, strength=0.55, blur=3.2, inside=face)
        d.paint(ellipse(x, -4.2, 5.2, 2.5), min(245, skin + 14), strength=0.55, blur=0.7)
        d.paint(ellipse(x + 0.4, -4.4, 2.7, 2.9), 34, strength=0.92, blur=0.5)
        d.paint(ellipse(x - 0.6, -5.4, 0.7, 0.7), 235, strength=0.8, blur=0.2)
        d.paint([(x - 6.4, -4.4), (x - 2, -7.6), (x + 3, -7.4), (x + 6.6, -4.2)], 42, strength=0.85, blur=0.35, line=1.2)
        d.paint([(x - 5, -0.6), (x, 1), (x + 5, -0.4)], deep, strength=0.35, blur=1, line=1)
        brow = look.get("brow", 1.0)
        d.paint([(x - 8.5, -13.2 + (side < 0) * 1.4), (x, -16.4), (x + 8.5, -13.2 + (side > 0) * 1.4)], min(hair, 120), strength=0.7, blur=0.8, line=2.1 * brow)
    d.paint([(2.5, -10), (5, 2), (8, 12), (4, 16), (3, 8)], skin - 80, strength=0.55, blur=2, inside=face)
    d.paint([(-2.5, -8), (-2, 8)], min(250, skin + 28), strength=0.55, blur=1.6, line=3)
    d.paint([(-5.5, 12.5), (-2.6, 14.8), (1, 15.4), (4.4, 14.8), (7, 12.2)], deep - 6, strength=0.62, blur=0.8, line=1.5)
    mouth = look.get("mouth", 11)
    d.paint([(-mouth, 26.6), (-4, 25.4), (0, 26.2), (4, 25.4), (mouth, 26.4)], deep - 24, strength=0.85, blur=0.5, line=1.3)
    d.paint([(-mouth * 0.75, 25.8), (-3.4, 22.8), (0, 23.8), (3.4, 22.8), (mouth * 0.75, 25.8), (0, 26.4)], skin - (92 if woman else 58), strength=0.65, blur=0.8)
    d.paint([(-mouth * 0.7, 27.4), (0, 31.6), (mouth * 0.7, 27.4)], skin - (74 if woman else 44), strength=0.6, blur=0.9)
    d.paint([(-7, 34), (0, 35.5), (7, 34)], skin - 66, strength=0.5, blur=2, line=2.5)
    if look.get("old"):
        for side in (-1, 1):
            d.paint([(side * 9, 13), (side * 15, 20), (side * 16.5, 27)], skin - 78, strength=0.5, blur=1.2, line=1.4)
            d.paint([(side * 8, 2.5), (side * 14, 5), (side * 20, 2.5)], skin - 70, strength=0.45, blur=1.2, line=1.2)

    # hair of the face
    if look.get("beard"):
        tone = look["beard"]
        full = d.paint([(-34 * wide, 6), (-29, 18), (-17, 19.5), (-8, 17.5), (0, 19.5), (8, 17.5), (17, 19.5), (29, 18), (34 * wide, 6), (35, 30), (28, 52), (13, 69), (0, 73), (-13, 69), (-28, 52), (-35, 30)], tone, blur=1.6)
        d.paint([(-24, 24), (-16, 44), (-8, 62)], min(235, tone + 60), strength=0.35, blur=4, line=10, inside=full)
        d.paint([(8, 20), (36, 10), (38, 50), (10, 76), (4, 50)], max(10, tone - 46), strength=0.65, blur=6, inside=full)
        d.paint([(-9, 27), (0, 25.4), (9, 27), (0, 30.4)], skin - 84, strength=0.8, blur=0.9)
        strands(d, full, tone, [(x, 22 + abs(x) * 0.1, x * 0.72, 68 - abs(x) * 0.7) for x in range(-29, 30, 2)])
        for x in range(-20, 21, 5):  # its end is not cut
            d.paint([(x * 0.9, 56), (x * 0.8 + 1, 70 - abs(x) * 0.4), (x * 0.66, 78 - abs(x) * 0.8)], tone - 8, strength=0.55, blur=0.7, line=2.2)
    if look.get("moustache"):
        tone, tips = look["moustache"]
        lip = d.paint([(0, 17.4), (-7, 18.4), (-14, 22), (-17 - tips, 21 - tips * 0.7), (-15 - tips * 0.5, 25.6), (-8, 27), (0, 24.4), (8, 27), (15 + tips * 0.5, 25.6), (17 + tips, 21 - tips * 0.7), (14, 22), (7, 18.4)], tone, blur=0.6)
        d.paint([(-12, 21.6), (-3, 19.6)], tone + 50, strength=0.5, blur=1, line=1.5, inside=lip)

    # hair in front
    if style in ("parted", "slick", "thin"):
        top = {"parted": -61, "slick": -58, "thin": -55}[style]
        low = {"parted": -30, "slick": -36, "thin": -43}[style]
        cap = hairy([(-38, -2), (-41, -24), (-33, -48), (-12, top), (12, top), (33, -48), (41, -24), (38, -2), (34.5, -12), (32, low + 2), (18, low - 5), (-10, low - 7), (-19, low - 3), (-30, low + 6), (-34.5, -12)])
        d.paint([(14, -64), (44, -44), (44, 0), (30, -20)], max(8, hair - 36), strength=0.7, blur=5, inside=cap)
        d.paint([(-29, -40), (-17, -51), (2, -54)], hair + 74, strength=0.55, blur=3, line=5, inside=cap)
        strands(d, cap, hair, [(-19, low - 5, -36 + k * 9, -56 + abs(k - 3) * 3) for k in range(8)] + [(-18, low - 6, 8 + k * 7, low - 8 - k) for k in range(4)])
    elif style in ("bun", "crown"):
        cap = hairy([(-38, 2), (-42, -26), (-28, -52), (0, -59), (28, -52), (42, -26), (38, 2), (34, -12), (27, -30), (12, -40), (0, -44), (-12, -40), (-27, -30), (-34, -12)])
        d.paint([(12, -62), (44, -44), (44, 6), (30, -24)], max(8, hair - 34), strength=0.65, blur=5, inside=cap)
        d.paint([(-33, -26), (-22, -43), (-6, -51)], hair + 80, strength=0.55, blur=3, line=5, inside=cap)
        strands(d, cap, hair, [(0, -45, s * (9 + 8 * k), -58 + 7 * k) for k in range(5) for s in (-1, 1)])
        if style == "crown":  # a plait laid around the head
            for k in range(13):
                x = -36 + k * 6
                y = -40 - (36 ** 2 - x ** 2) ** 0.5 * 0.56 if abs(x) <= 36 else -40
                d.paint(ellipse(x * wide, y, 5.4, 4.4), hair + (26 if k < 7 else -6), blur=0.6)
                d.paint([((x - 3) * wide, y + 3), ((x + 3) * wide, y - 3)], max(6, hair - 34), strength=0.7, blur=0.5, line=1.2)
    elif style == "waves":
        cap = hairy([(-41, 14), (-44, -20), (-32, -50), (-6, -61), (20, -57), (39, -38), (43, -8), (41, 16), (35, 4), (32, -16), (22, -34), (4, -42), (-13, -47), (-22, -34), (-33, -16), (-34, 4)])
        d.paint([(14, -62), (46, -40), (46, 16), (32, -14)], max(8, hair - 32), strength=0.6, blur=5, inside=cap)
        for k, (x, y) in enumerate([(-34, -34), (-38, -18), (-40, 0), (-39, 18)]):
            d.paint([(x - 6, y + 3), (x, y - 3), (x + 9, y + 1)], hair + 74, strength=0.5, blur=1.8, line=3)
            d.paint([(-x - 8, y + 2), (-x, y - 3), (-x + 5, y + 3)], hair + 34, strength=0.4, blur=1.8, line=3)
        d.paint([(-12, -46), (6, -54), (26, -46)], hair + 70, strength=0.45, blur=2.4, line=4)


def strands(d, inside, tone, lines):
    for x1, y1, x2, y2 in lines:
        middle = ((x1 + x2) / 2 + (x2 - x1) * 0.12, (y1 + y2) / 2 - 2)
        d.paint([(x1, y1), middle, (x2, y2)], random.choice([tone + 40, max(6, tone - 28)]), strength=0.32, blur=0.5, line=1.1, inside=inside)


def dress(d, look, cloth, dark):
    kind = look["wears"]
    light = look.get("linen", 224)
    if kind == "suit":
        shirt = d.paint([(-17, 60), (-15, 92), (0, 132), (15, 92), (17, 60), (0, 74)], light, blur=0.3, smooth=False)
        d.paint([(4, 62), (18, 60), (15, 92), (2, 128)], light - 70, strength=0.6, blur=4, inside=shirt)
        if look.get("tie") == "bow":
            for side in (-1, 1):
                d.paint([(0, 75), (side * 13, 69), (side * 15, 76), (side * 13, 83), (0, 78)], 34, blur=0.4)
            d.paint(ellipse(0, 76.5, 3.4, 3.6), 52, blur=0.4)
        else:
            d.paint([(-5.5, 71), (5.5, 71), (4, 80), (9, 124), (0, 134), (-9, 124), (-4, 80)], look.get("tie", 48), blur=0.4, smooth=False)
            d.paint([(-3, 82), (-5, 122)], 110, strength=0.5, blur=1.5, line=2.5)
        for side in (-1, 1):  # the standing collar, then the lapels
            d.paint([(side * 18, 55), (side * 2, 73), (side * 9, 82), (side * 22, 66)], light + (12 if side < 0 else -34), blur=0.35, smooth=False)
            lapel = [(side * 21, 62), (side * 33, 74), (side * 42, 96), (side * 31, 98), (side * 36, 106), (0, 158), (side * 15, 100), (side * 19, 78)]
            d.paint([(x + side * 1.5, y + 2) for x, y in lapel], max(5, dark - 34), strength=0.8, blur=1.6, smooth=False)
            d.paint(lapel, dark + (22 if side < 0 else 2), blur=0.35, smooth=False)
        if look.get("chain"):
            d.paint([(-24, 150), (-8, 158), (12, 152)], 190, strength=0.9, blur=0.4, line=1.4)
    elif kind == "smock":
        shirt = d.paint([(-20, 58), (-24, 70), (-15, 96), (0, 150), (15, 96), (24, 70), (20, 58), (0, 72)], light - 14, blur=0.4, smooth=False)
        d.paint([(4, 62), (24, 62), (16, 96), (0, 140)], light - 90, strength=0.55, blur=4, inside=shirt)
        d.paint([(0, 72), (0, 128)], light - 120, strength=0.8, blur=0.6, line=1.2)
        for y in (84, 98, 112):
            d.paint(ellipse(3, y, 1.8, 1.8), 90, blur=0.3)
        for side in (-1, 1):
            d.paint([(side * 21, 54), (side * 1, 72), (side * 12, 84), (side * 26, 66)], light + (8 if side < 0 else -40), blur=0.4, smooth=False)
            d.paint([(side * 23, 64), (side * 40, 74), (side * 34, 120), (side * 6, 190), (side * 17, 104)], dark + (18 if side < 0 else -4), blur=0.5, smooth=False)
    elif kind == "blouse":
        high = d.paint([(-19, 46), (-21, 62), (-26, 72), (0, 80), (26, 72), (21, 62), (19, 46), (0, 54)], light - 10, blur=0.4)
        d.paint([(4, 48), (24, 44), (28, 74), (6, 80)], light - 96, strength=0.6, blur=4, inside=high)
        for k in range(9):
            x = -22 + k * 5.5
            d.paint([(x * 0.85, 52), (x, 72)], light - 70, strength=0.45, blur=0.6, line=0.9)
        front = d.paint([(-26, 72), (-44, 82), (-40, 120), (-22, 170), (22, 170), (40, 120), (44, 82), (26, 72), (0, 80)], light - 26, blur=1.2)
        d.paint([(10, 78), (48, 80), (40, 170), (14, 170)], light - 110, strength=0.6, blur=8, inside=front)
        for k in range(8):
            x = -28 + k * 8
            d.paint([(x * 0.8, 82), (x * 1.05, 120), (x * 0.7, 168)], light - 84, strength=0.42, blur=0.9, line=1.2)
        d.paint(ellipse(0, 72, 5.6, 6.6), 70, blur=0.4)
        d.paint(ellipse(-1, 71, 3, 3.8), 176, blur=0.8)
    elif kind == "shawl":
        d.paint([(-18, 54), (-27, 68), (0, 88), (27, 68), (18, 54), (0, 68)], light - 6, blur=0.5)
        for side in (1, -1):
            wrap = d.paint([(side * 22, 60), (side * 52, 74), (side * 74, 98), (side * 78, 230), (side * 8, 230), (-side * 6, 128), (side * 4, 92)], dark + (24 if side < 0 else 0), blur=0.5)
            for k in range(5):
                d.paint([(side * (26 + k * 9), 68 + k * 5), (side * (14 + k * 11), 130), (side * (12 + k * 13), 228)], dark + (58 if side < 0 else 26), strength=0.42, blur=1.4, line=1.7, inside=wrap)
        for k in range(10):
            x = -20 + k * 4.4
            d.paint(ellipse(x, 75 + (400 - x * x) * 0.018, 2.3, 2.3), 214, blur=0.4)
    elif kind == "frock":
        d.paint([(-19, 60), (-30, 74), (0, 104), (30, 74), (19, 60), (0, 76)], look.get("skin", 200) - 16, blur=0.5)
        d.paint([(6, 64), (30, 72), (4, 104)], look.get("skin", 200) - 80, strength=0.5, blur=4)
        for side in (-1, 1):
            d.paint([(side * 18, 60), (side * 34, 70), (side * 44, 92), (side * 20, 112), (0, 106), (side * 14, 84)], light - (0 if side < 0 else 46), blur=0.45)
        for k in range(9):
            x = -20 + k * 5
            d.paint(ellipse(x, 76 + (400 - x * x) * 0.03, 2.5, 2.5), 238 if k < 6 else 190, blur=0.35)
    elif kind == "uniform":
        d.paint([(-21, 56), (-24, 72), (0, 80), (24, 72), (21, 56), (0, 64)], dark + 12, blur=0.4)
        d.paint([(0, 64), (0, 200)], max(8, dark - 40), strength=0.8, blur=0.6, line=1.4)
        for side in (-1, 1):
            d.paint([(side * 5, 66), (side * 21, 60), (side * 23, 70), (side * 6, 77)], 160 if side < 0 else 120, blur=0.4, smooth=False)
            d.paint([(side * 40, 73), (side * 76, 88), (side * 74, 95), (side * 38, 81)], dark + (40 if side < 0 else 6), blur=0.5, smooth=False)
        for y in (92, 114, 136, 158):
            d.paint(ellipse(4, y, 3, 3), 196, blur=0.4)
            d.paint(ellipse(3.2, y - 1, 1, 1), 246, blur=0.3)
        for side in (-1, 1):
            d.paint([(side * 24, 112), (side * 54, 112), (side * 54, 126), (side * 39, 134), (side * 24, 126)], dark + (26 if side < 0 else -6), blur=0.5, smooth=False)


def cap(d, tone):
    """The field cap of a soldier."""
    crown = d.paint([(-40, -28), (-43, -58), (-30, -70), (0, -74), (30, -70), (43, -58), (40, -28), (0, -34)], tone, blur=0.5)
    d.paint([(10, -78), (48, -62), (44, -24), (18, -30)], max(8, tone - 34), strength=0.7, blur=5, inside=crown)
    d.paint([(-34, -60), (-14, -67)], tone + 50, strength=0.5, blur=3, line=6, inside=crown)
    d.paint([(-40, -33), (0, -40), (40, -33)], max(8, tone - 40), strength=0.9, blur=0.6, line=2)
    d.paint([(-35, -31), (0, -38), (35, -31), (26, -22), (0, -25), (-26, -22)], 26, blur=0.5)
    d.paint([(-26, -25.5), (0, -29.5), (18, -28)], 120, strength=0.6, blur=1, line=1.6)
    d.paint(ellipse(0, -52, 4.6, 4.6), 200, blur=0.4)
    d.paint(ellipse(0, -52, 2.2, 2.2), 90, blur=0.4)


def developed(grey, warm):
    """What a century does to a print."""
    size = grey.size
    grey = grey.filter(ImageFilter.GaussianBlur(0.8))
    edge = Drawing(size, 0)
    edge.place(size[0] / 2, size[1] / 2, 1)
    middle = edge.mask(ellipse(0, 0, size[0] * 0.56, size[1] * 0.58), 70)
    grey = Image.composite(grey, grey.point(lambda v: int(v * 0.62 + 26)), middle)
    grey = Image.blend(grey, noise(size, 2, 60), 0.055)
    grey = Image.blend(grey, noise(size, 60, 60), 0.05)
    grey = grey.point(lambda v: max(0, min(255, int((v - 44) * 1.3 + 14))))
    return tinted(grey, (38, 26, 18), (150, 118, 88) if warm else (140, 124, 104), (246, 232, 206) if warm else (240, 234, 220))


def mounted(photo, studio, font, dark=False):
    """On the card of the studio. Returns the card and where the photograph is on it."""
    w, h = photo.size
    size = (w + 90, h + 170)
    ground, gold = ((52, 44, 38), (196, 166, 112)) if dark else ((233, 223, 202), (128, 98, 62))
    card = Image.blend(Image.new("RGB", size, ground), Image.merge("RGB", [noise(size, 3, 40)] * 3), 0.05)
    draw = ImageDraw.Draw(card)
    draw.rounded_rectangle((16, 16, size[0] - 17, size[1] - 17), 14, outline=gold, width=2)
    draw.rectangle((42, 42, w + 47, h + 47), fill=tuple(int(c * 0.72) for c in ground))
    card.paste(photo, (45, 45))
    name, town = studio
    draw.text((size[0] / 2, h + 92), name, font=font(46), fill=gold, anchor="mm")
    draw.text((size[0] / 2, h + 130), town, font=font(26), fill=gold, anchor="mm")
    return card, (45, 45)


def studio(looks, name, font, size=(720, 920), warm=True, dark=False, tone=120):
    """A card with one or two people, and the region of each head."""
    d = Drawing(size, tone)
    d.image = backdrop(size, tone)
    spots = [(size[0] / 2, size[1] * 0.375, size[1] / 252)] if len(looks) == 1 else [
        (size[0] * 0.35, size[1] * 0.36, size[1] / 300), (size[0] * 0.655, size[1] * 0.44, size[1] / 312)]
    for (x, y, scale), look in zip(spots, looks):
        d.place(x, y, scale)
        person(d, look)
        if look.get("cap"):
            cap(d, look["cap"])
    card, (left, top) = mounted(developed(d.image, warm), name, font, dark)
    return card, [frame(x + left - 2 * s, y + top + 6 * s, s, 138, card.size) for x, y, s in spots]


# ---- who they are -----------------------------------------------------------------------------------------

SILHOUETTES = {
    "matej": dict(nose=3, brow=1, chin=1),
    "rozalie": dict(chin=-1, hair="bun", collar="dress", turn=-1),
    "frantisek": dict(nose=-1, brow=-1, chin=4, lip=1, turn=-1),
}
LOOKS = {
    "vaclav": dict(style="thin", hair=96, beard=128, moustache=(136, 0), wears="smock", cloth=54, old=True, wide=1.04),
    "anna": dict(style="bun", hair=112, woman=True, wears="shawl", cloth=52, old=True, wide=0.97),
    "josef": dict(style="parted", hair=52, moustache=(48, 5), wears="suit", cloth=52, jaw=1.06),
    "marie": dict(style="crown", hair=70, woman=True, wears="blouse", cloth=120, wide=0.95, mouth=9.5, brow=0.8),
    "antonin": dict(style="slick", hair=60, moustache=(60, 1), wears="uniform", cloth=112, cap=104, wide=0.98),
    "emma": dict(style="waves", hair=66, woman=True, wears="frock", cloth=74, wide=0.94, mouth=10, brow=0.75),
    "frank": dict(style="slick", hair=40, wears="suit", cloth=84, tie=60, jaw=1.08),
}
KUNOV, RAPIDS = ("Atelier Kunov", "A. Zeman"), ("Prairie Studio", "Cedar Rapids, Iowa")


def album(font):
    """Every picture with its title, date, place and who is on it where."""
    for who, look in SILHOUETTES.items():
        picture, region = silhouette(**look)
        yield picture, f"{who}, cut from paper", {"matej": "about 1850", "rozalie": "about 1850", "frantisek": "about 1860"}[who], "lhota", {who: region}
    for who, date, place, card in (
        ("vaclav", "about 1905", "kunov", KUNOV), ("anna", "about 1905", "kunov", KUNOV), ("josef", "1907-03", "kunov", KUNOV),
        ("marie", "about 1909", "rapids", RAPIDS), ("antonin", "1915", "kunov", KUNOV), ("emma", "about 1936", "rapids", RAPIDS),
        ("frank", "about 1938", "rapids", RAPIDS),
    ):
        late = who in ("emma", "frank")
        picture, regions = studio([LOOKS[who]], card, font, warm=not late, dark=who in ("marie", "antonin"))
        yield picture, f"{who}, portrait", date, place, {who: regions[0]}
    picture, regions = studio([LOOKS["josef"], LOOKS["marie"]], RAPIDS, font, size=(860, 920))
    yield picture, "Wedding of Josef and Marie", "1910-06-11", "rapids", dict(zip(("josef", "marie"), regions))
    yield forge(font), "The forge at Lhota number 7", "about 1900", "lhota", {}


# ---- the village ----------------------------------------------------------------------------------------

def forge(font):
    size = (1200, 800)
    d = Drawing(size, 206)
    d.image = Image.blend(d.image, noise(size, 130, 70), 0.22)
    d.place(0, 0, 1)
    d.paint([(-50, 420), (160, 350), (380, 392), (640, 318), (900, 380), (1250, 330), (1250, 900), (-50, 900)], 176, blur=5)
    d.paint([(-50, 470), (220, 430), (520, 462), (820, 410), (1250, 452), (1250, 900), (-50, 900)], 150, blur=3)
    for x, y, r in ((90, 420, 62), (160, 440, 48), (1010, 380, 84), (1090, 410, 66), (950, 420, 50)):
        for _ in range(26):
            d.paint(ellipse(x + random.gauss(0, r * 0.5), y + random.gauss(0, r * 0.42), r * 0.3, r * 0.26), random.randint(62, 112), strength=0.75, blur=2)
        d.paint([(x, y), (x + 3, y + r * 1.8)], 58, blur=1, line=9)
    ground = d.paint([(-50, 560), (300, 540), (700, 552), (1250, 536), (1250, 900), (-50, 900)], 136, blur=2)
    d.paint([(520, 580), (700, 575), (760, 640), (980, 820), (300, 820), (470, 660)], 186, blur=8, strength=0.85, inside=ground)
    # the house, its roof of shingles, and the forge at the end of it
    wall = d.paint([(300, 400), (720, 400), (720, 588), (300, 588)], 224, smooth=False, blur=0.6)
    d.paint([(540, 400), (720, 400), (720, 588), (600, 588)], 176, strength=0.6, blur=26, inside=wall)
    roof = d.paint([(268, 408), (356, 262), (690, 262), (752, 408)], 84, smooth=False, blur=0.6)
    for k in range(9):
        d.paint([(270 + k * 9, 400 - k * 16), (750 - k * 7, 400 - k * 16)], 54, strength=0.55, blur=0.6, line=2, smooth=False, inside=roof)
    for _ in range(150):
        x, y = random.uniform(270, 750), random.uniform(262, 404)
        d.paint([(x, y), (x, y + 13)], random.choice((58, 112)), strength=0.5, blur=0.4, line=2, smooth=False, inside=roof) if random.random() < 0.5 else None
    d.paint([(612, 288), (612, 176), (664, 176), (664, 292)], 118, smooth=False, blur=0.6)
    d.paint([(604, 168), (672, 168), (672, 184), (604, 184)], 84, smooth=False, blur=0.6)
    for k in range(9):
        d.paint(ellipse(640 + k * 26 + random.gauss(0, 6), 150 - k * 15, 22 + k * 7, 15 + k * 4), 232 if k % 2 else 170, strength=0.42, blur=9)
    for x in (352, 446):
        d.paint([(x, 452), (x + 46, 452), (x + 46, 512), (x, 512)], 58, smooth=False, blur=0.6)
        d.paint([(x + 23, 452), (x + 23, 512)], 214, line=4, smooth=False)
        d.paint([(x, 480), (x + 46, 480)], 214, line=4, smooth=False)
    door = d.paint([(548, 588), (548, 470), (576, 442), (640, 442), (668, 470), (668, 588)], 26, blur=0.8, smooth=False)
    d.paint(ellipse(618, 548, 30, 26), 226, strength=0.9, blur=11, inside=door)
    # an anvil on its block, and a wheel that waits against the wall
    d.paint([(716, 604), (762, 604), (766, 654), (712, 654)], 70, smooth=False, blur=0.6)
    d.paint([(690, 582), (706, 578), (782, 578), (782, 590), (758, 596), (756, 604), (722, 604), (720, 596)], 34, smooth=False, blur=0.5)
    wheel = ellipse(260, 556, 50, 50)
    d.paint([*wheel, wheel[0]], 52, line=8, blur=0.5)
    for k in range(4):
        x, y = [(50, 0), (35, 35), (0, 50), (-35, 35)][k]
        d.paint([(260 - x, 556 - y), (260 + x, 556 + y)], 58, line=5, smooth=False)
    d.paint(ellipse(260, 556, 10, 10), 40)
    for _ in range(90):
        x, y = random.uniform(-10, 1210), random.uniform(600, 800)
        if not 420 < x < 840:
            d.paint([(x, y), (x + random.uniform(-5, 5), y - random.uniform(10, 24))], random.choice((84, 104, 170)), strength=0.55, blur=0.5, line=2)
    card, _ = mounted(developed(d.image, True), ("Lhota, the forge at number 7", "Drawn for this example"), font)
    return card
