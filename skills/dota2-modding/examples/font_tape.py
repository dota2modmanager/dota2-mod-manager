"""A font of torn strips of tape, after a picture of a catalog mod: python font_tape.py tape.ttf"""
import math, os, random, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "scripts"))
from font import SKELETON, Font, lines

UNIT, THICK, GAP = 700 / 6, 74, 74


def strip(a, b, dice):
    """One straight strip: it runs a little past both ends, and the ends are torn at a slant."""
    (ax, ay), (bx, by) = a, b
    length = math.hypot(bx - ax, by - ay)
    ux, uy = ((bx - ax) / length, (by - ay) / length)
    # a tilt of a degree or two, as a hand lays it
    tilt = math.radians(dice.uniform(-1.6, 1.6))
    ux, uy = ux * math.cos(tilt) - uy * math.sin(tilt), ux * math.sin(tilt) + uy * math.cos(tilt)
    out = []
    for along, side in ((0, -1), (0, 1), (length, 1), (length, -1)):
        past = dice.uniform(0.05, 0.55) * THICK * (1 if along else -1)
        half = THICK / 2 * dice.uniform(0.88, 1.08) * side
        out.append((ax + ux * (along + past) - uy * half, ay + uy * (along + past) + ux * half))
    return out


font = Font("Tape", space=230)
for char in SKELETON:
    dice = random.Random(ord(char))
    strokes = [[(x * UNIT * 0.86, y * UNIT) for x, y in s] for s in lines(char)]
    shift = GAP - min(x for s in strokes for x, _ in s)
    wide = max(x for s in strokes for x, _ in s) + shift + GAP
    shapes = [strip((a[0] + shift, a[1]), (b[0] + shift, b[1]), dice) for s in strokes for a, b in zip(s, s[1:])]
    font.glyph(char, wide, shapes)
font.small_capitals()
font.save(sys.argv[1])
