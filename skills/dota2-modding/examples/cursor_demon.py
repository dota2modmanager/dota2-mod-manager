"""A cursor set drawn with code, after a picture of a catalog mod: a horned demon's head whose horn
is the point. python cursor_demon.py <folder>, then modkit cursor <folder> --out demon.zip"""
import json, os, sys
from PIL import Image, ImageChops, ImageDraw, ImageFilter

BIG, OUT = 768, 96      # drawn eight times larger and shrunk: that is what makes the edges smooth
folder = sys.argv[1]
os.makedirs(folder, exist_ok=True)
U = BIG / 32            # shapes are in the 32 units of the smallest cursor


def shape(points, grow=0):
    m = Image.new("L", (BIG, BIG))
    ImageDraw.Draw(m).polygon([(x * U, y * U) for x, y in points], fill=255)
    if grow:
        m = m.filter(ImageFilter.GaussianBlur(grow * U / 2)).point(lambda v: min(255, max(0, (v - 20) * 12)))
    return m


def shade(mask, top, bottom):
    """A colour running from the top left to the bottom right, inside the mask."""
    ramp = Image.linear_gradient("L").resize((BIG, BIG)).rotate(35, expand=False, fillcolor=128)
    im = Image.composite(Image.new("RGBA", (BIG, BIG), bottom + (255,)), Image.new("RGBA", (BIG, BIG), top + (255,)), ramp)
    im.putalpha(mask)
    return im


SKULL = [(7, 9), (11, 6.5), (17, 7.5), (22, 11), (25, 15), (24, 19), (27, 24), (22, 23), (21, 28), (17.5, 24), (13, 26), (13, 21.5), (7.5, 20), (9, 16), (5.5, 13)]
HORN = [(0.6, 0.6), (7, 4.2), (12, 7), (13.5, 11.5), (8, 12.5), (4.5, 7.5)]
HORN2 = [(18, 7.5), (21.5, 3), (28.5, 2), (26, 5.5), (25.5, 11), (22, 12)]
EAR = [(5.5, 13), (1.5, 13.5), (4, 16), (2.5, 19.5), (8, 18.5)]
EYES = [[(9.5, 13.2), (14.2, 14.2), (12.8, 17), (10, 16)], [(17, 14.8), (21.8, 15.6), (20.5, 18.6), (17.2, 17.4)]]
MAW = [(12.5, 20.5), (20.5, 22), (19.5, 23.5), (17.5, 22.9), (16.4, 25), (15, 22.4), (13, 23)]
RIDGE = [[(2.6, 2.6), (8, 5.6), (11, 8), (8.2, 7.6)], [(9, 9.5), (13, 8), (16.5, 9.2), (12.5, 11)], [(18, 10), (21.5, 12.6), (23, 15), (19.5, 13)], [(22, 6), (26.5, 3.4), (24, 7), (23, 10)]]


def head(light, mid, dark, glow, lit):
    full = ImageChops.lighter(shape(SKULL), ImageChops.lighter(shape(HORN), ImageChops.lighter(shape(HORN2), shape(EAR))))
    edge = full.filter(ImageFilter.GaussianBlur(U * 0.45)).point(lambda v: 255 if v > 12 else 0).filter(ImageFilter.GaussianBlur(U * 0.12))
    im = Image.new("RGBA", (BIG, BIG))
    if lit:     # the halo: what tells an enemy or a friend under the cursor
        halo = full.filter(ImageFilter.GaussianBlur(U * 1.5)).point(lambda v: min(215, v * 2))
        im = Image.merge("RGBA", [Image.new("L", (BIG, BIG), c) for c in glow] + [halo])
    im.alpha_composite(Image.merge("RGBA", [Image.new("L", (BIG, BIG), c) for c in (14, 5, 24)] + [edge]))
    im.alpha_composite(shade(full, mid, dark))
    for horn in (HORN, HORN2, EAR):
        im.alpha_composite(shade(shape(horn), light, dark))
    for r in RIDGE:
        im.alpha_composite(shade(shape(r), (255, 244, 255), light))
    im.alpha_composite(shade(shape(MAW), (20, 4, 30), (20, 4, 30)))
    for e in EYES:
        im.alpha_composite(shade(shape(e, 0.5), (18, 4, 28), (18, 4, 28)))
        im.alpha_composite(shade(shape(e), (255, 255, 255), glow))
    return im


def badge(im, points, colour):
    """A sign over the lower right corner, in a dark rim."""
    im.alpha_composite(shade(shape(points, 1.5), (10, 4, 16), (10, 4, 16)))
    im.alpha_composite(shade(shape(points), tuple(min(255, c + 70) for c in colour), colour))


def ring(im, box, width, colour, bar=False):
    d = ImageDraw.Draw(im)
    box = [v * U for v in box]
    for w, c in ((width + 1.6, (10, 4, 16, 255)), (width, colour + (255,))):
        grow = (w - width) / 2 * U
        d.ellipse([box[0] - grow, box[1] - grow, box[2] + grow, box[3] + grow], outline=c, width=round(w * U))
        if bar:
            k = (box[2] - box[0]) * 0.17
            d.line([box[0] + k, box[1] + k, box[2] - k, box[3] - k], fill=c, width=round(w * U))


def claws(light, dark, glow):
    """Four talons round the point of a spell."""
    im = Image.new("RGBA", (BIG, BIG))
    talon = [(2.2, 2.2), (10.5, 5.5), (13.4, 13.4), (8.4, 11.6), (5.5, 10.5)]
    for turn in range(4):
        one = Image.new("RGBA", (BIG, BIG))
        halo = shape(talon).filter(ImageFilter.GaussianBlur(U * 0.9)).point(lambda v: v * 3 // 4)
        one.alpha_composite(Image.merge("RGBA", [Image.new("L", (BIG, BIG), c) for c in glow] + [halo]))
        one.alpha_composite(shade(shape(talon, 1.1), (14, 5, 24), (14, 5, 24)))
        one.alpha_composite(shade(shape(talon), light, dark))
        one.alpha_composite(shade(shape([(3.6, 3.6), (9.6, 6.6), (11.4, 11.4), (7.6, 7.6)]), (255, 244, 255), light))
        im.alpha_composite(one.rotate(90 * turn))
    return im


PURPLE = ((196, 148, 255), (118, 62, 206), (48, 18, 98), (168, 84, 255))
RED = ((255, 168, 150), (206, 44, 50), (88, 8, 24), (255, 50, 40))
GREEN = ((196, 255, 160), (64, 170, 60), (12, 74, 34), (90, 255, 90))
SWORD = [(31, 17), (30.6, 21.5), (24.4, 27.7), (25.8, 29.1), (24.2, 30.7), (21.6, 28.1), (18.9, 30.8), (17.3, 29.2), (20, 26.5), (17.4, 23.9), (19, 22.3), (20.4, 23.7), (26.6, 17.5)]
CROSS = [(22, 18), (26, 18), (26, 22), (30, 22), (30, 26), (26, 26), (26, 30), (22, 30), (22, 26), (18, 26), (18, 22), (22, 22)]
STEP = [(18.5, 17.5), (24.5, 17.5), (24.5, 24), (30.5, 26), (30.5, 30), (18.5, 30)]

done = {}
done["default"] = head(*PURPLE, False)
done["default_enemy"], done["default_team"], done["coach"] = head(*RED, True), head(*GREEN, True), head(*GREEN, False)
done["db_default"] = done["db_default_highlight"] = done["default"]
for name, look in (("attack_default", PURPLE), ("attack_enemy", RED), ("attack_team", GREEN)):
    done[name] = head(*look, True)
    badge(done[name], SWORD, (226, 40, 36))
done["attack_illegal"] = head((190, 184, 200), (110, 104, 124), (40, 36, 52), (150, 150, 160), False)
ring(done["attack_illegal"], (15.5, 15.5, 30.5, 30.5), 2.4, (235, 24, 24), True)
done["learn_ability"] = head(*PURPLE, True)
badge(done["learn_ability"], CROSS, (246, 178, 20))
done["move"] = head(*PURPLE, False)
badge(done["move"], STEP, (230, 226, 240))
done["spell_default"] = claws(*PURPLE[0:3:2], PURPLE[3])
done["spell_enemy"] = claws(*RED[0:3:2], RED[3])
done["spell_team"] = claws(*GREEN[0:3:2], GREEN[3])
done["spell_illegal"] = claws((190, 184, 200), (40, 36, 52), (150, 150, 160))
ring(done["spell_illegal"], (8, 8, 24, 24), 2.4, (235, 24, 24), True)
done["spell_walkto"] = claws(*PURPLE[0:3:2], PURPLE[3])
badge(done["spell_walkto"], [(x - 8.5, y - 8) for x, y in STEP], (230, 226, 240))

spots = {}
for name, im in done.items():
    im.resize((OUT, OUT), Image.LANCZOS).save(os.path.join(folder, f"cursor_{name}.png"))
    spots[f"cursor_{name}"] = [0.5, 0.5] if name.startswith("spell") else [0.02, 0.02]
json.dump(spots, open(os.path.join(folder, "hotspots.json"), "w"), indent=1)
