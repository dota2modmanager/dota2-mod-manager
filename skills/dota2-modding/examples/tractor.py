# A tractor in place of Disruptor's mount, built after a catalog picture: about 12 400 triangles.
#   blender -b --factory-startup --python tractor.py
#   modkit mesh models/heroes/disruptor/mount.vmdl out/tractor.glb --out work/mod
#   modkit animate models/heroes/disruptor/disruptor.vmdl tractor.json --out work/mod
# To learn here: a match sews the mount into the hero, so nothing of it moves by itself. The wheels hang
# on bones of the old mount's legs and the engine on its neck, and tractor.json moves those bones in
# the clips of the hero's body: wheels held on the ground and turned on the run, an engine that shakes.
# The body hangs on the bone the rider sits on; `level` undoes the tilt the clips give that bone.
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "scripts"))
import math, kit
B = "Root_0"                                    # where the rider sits
G, BACK, FRONT, E = "knee_L1", "thigh_L1", "thigh_R1", "neck1"
red = kit.paint("red", (0.42, 0.008, 0.014), metal=0.15, rough=0.32, grain=0.06, wear=0.5)
dark = kit.paint("dark", (0.10, 0.006, 0.008), rough=0.7, grain=0.1, wear=0.2)
rubber = kit.paint("rubber", (0.014, 0.0135, 0.013), rough=0.95, grain=0.25, wear=0.35, bump=0.3, scale=0.6)
cream = kit.paint("cream", (0.60, 0.40, 0.11), rough=0.5, grain=0.10, wear=0.3)
steel = kit.paint("steel", (0.20, 0.21, 0.23), metal=0.8, rough=0.35, grain=0.2, wear=0.6)
black = kit.paint("black", (0.012, 0.012, 0.015), rough=0.5)
lamp = kit.paint("lamp", (1.0, 0.72, 0.30), glow=0.9, rough=0.2)
hide = kit.paint("seat", (0.05, 0.03, 0.02), rough=0.7, bump=0.25)

# the hood: a tall box with a rounded roof, lofted from back to front
def arch(x, w, z0, z1, r):
    p = [(x, -w, z0), (x, w, z0)]
    for k in range(7):
        a = math.pi / 2 * k / 6; p.append((x, w - r + r * math.cos(a), z1 - r + r * math.sin(a)))
    for k in range(7):
        a = math.pi / 2 * (1 + k / 6); p.append((x, -w + r + r * math.cos(a), z1 - r + r * math.sin(a)))
    return p
hood = kit.loft([arch(26, 24, 72, 160, 12), arch(30, 28, 68, 167, 14), arch(80, 30, 66, 180, 16), arch(122, 31, 64, 188, 17), arch(131, 30.5, 64, 187, 17), arch(135, 27, 68, 182, 15)], red, bone=E, smooth=35)
kit.cut(hood, *[kit.box((134, 0, 92 + 13 * i), (9, 40, 6), black, bevel=0, bone=B) for i in range(7)],
        *[kit.box((108, s * 31, 92 + 13 * i), (26, 7, 6), black, bevel=0, bone=B) for s in (1, -1) for i in range(7)])
kit.box((104, 0, 126), (52, 50, 100), black, bevel=0, bone=E)
for s in (1, -1):                                   # the badge of a house the picture has on the side
    kit.plate([(56, 104), (88, 104), (88, 130), (80, 130), (80, 138), (74, 138), (74, 130), (66, 130), (66, 138), (60, 138), (60, 130), (56, 130)], "xz", s * 28.0, s * 30.9, dark, bevel=0.4, bone=E)
kit.tube([(56, 14, 165), (56, 14, 180), (56, 14, 216)], [5, 3.2, 3.2], steel, 14, E)     # the exhaust
kit.tube([(56, 14, 205), (56, 14, 250)], [4.6, 4.6], steel, 14, E)
kit.tube([(112, 0, 182), (112, 0, 206), (112, 0, 210), (112, 0, 220)], [3.2, 2.6, 5, 2.5], red, 14, E)   # the radiator's cap

# the frame, the engine under the hood, the gearbox
kit.box((60, 0, 80), (170, 26, 20), red, bevel=4, bone=B)
kit.box((-20, 0, 92), (60, 44, 40), red, bevel=8, bone=B)
kit.box((52, 0, 96), (44, 40, 26), steel, bevel=3, bone=E)
for i in range(4): kit.tube([(38 + 10 * i, 18, 104), (38 + 10 * i, 27, 100), (38 + 10 * i, 27, 88)], 2.6, steel, 10, E)
kit.box((12, 0, 90), (48, 78, 4), dark, bevel=1.5, bone=B)                        # the floor
# the seat, back to the rider, and the wheel
kit.box((-22, 0, 142), (40, 42, 9), hide, bevel=4, bone=B, steps=3)
kit.box((-46, 0, 158), (8, 42, 30), hide, bevel=3.5, rot=(0, -12, 0), bone=B, steps=3)
kit.tube([(-22, 0, 108), (-22, 0, 140)], 6, steel, 12, B)
kit.tube([(34, 0, 140), (16, 0, 168)], 2.4, steel, 10, B)
ring = [(16 - 12 * math.cos(a) * 0.55, 15 * math.sin(a), 169 - 12 * math.cos(a) * -0.55 * -1.0) for a in [math.tau * k / 20 for k in range(20)]]
kit.tube(ring, 1.7, black, 8, B, closed=True)
for a in (0, 2.1, 4.2): kit.tube([(16, 0, 168), (16 - 6.4 * math.cos(a), 14.5 * math.sin(a), 169 - 6.4 * math.cos(a))], 1.1, steel, 6, B)
# mudguards over the back wheels
def guard(s):
    sec = []
    for k in range(13):
        a = math.radians(50 + 118 * k / 12); r0, r1 = 60, 64; x, z = -56, 52
        sec.append([(x + r * math.cos(a), y, z + r * math.sin(a)) for r, y in ((r0, s * 38), (r1, s * 36), (r1, s * 60), (r0 - 3, s * 63), (r0 - 3, s * 61.5), (r0, s * 58))])
    return kit.loft(sec, red, bone=G, smooth=40)
for s in (1, -1):
    guard(s)
    kit.plate([(-56 + 61 * math.cos(math.radians(a)), 52 + 61 * math.sin(math.radians(a))) for a in range(50, 169, 11)], "xz", s * 36, s * 38.5, red, bevel=0.3, bone=G)

# wheels stand on the ground while the body rocks with the rider
def wheel(x, y, r, w, hub, lugs, s, G):
    z = r
    kit.lathe([(hub, -w * .42), (r * .9, -w * .5), (r * .97, -w * .36), (r * .97, w * .36), (r * .9, w * .5), (hub, w * .42), (hub, -w * .42)], (x, y, z), "y", rubber, 40, G)
    kit.lathe([(hub + 1, -w * .40), (hub + 1, w * .44), (hub - 3, w * .46), (hub - 5, w * .2), (hub * .45, w * .12), (hub * .3, w * .34), (0, w * .36)] if s > 0 else
              [(hub + 1, w * .40), (hub + 1, -w * .44), (hub - 3, -w * .46), (hub - 5, -w * .2), (hub * .45, -w * .12), (hub * .3, -w * .34), (0, -w * .36)], (x, y, z), "y", cream, 36, G)
    for k in range(lugs):
        a = math.tau * k / lugs
        for h in (-1, 1):
            b = a + (math.pi / lugs if h > 0 else 0)
            o = kit.box((0, 0, 0), (r * .055, w * .5, r * .09), rubber, bevel=0.6, steps=1, bone=G)
            sk = math.radians(28) * h; yy = h * w * .24
            kit.bend(o, lambda px, py, pz, b=b, sk=sk, yy=yy: (x + (r * .93 + pz) * math.cos(b) - (px * math.cos(sk) - py * math.sin(sk)) * math.sin(b),
                                                       y + yy + px * math.sin(sk) + py * math.cos(sk), z + (r * .93 + pz) * math.sin(b) + (px * math.cos(sk) - py * math.sin(sk)) * math.cos(b)))
    for k in range(6):
        a = math.tau * k / 6; kit.ball((x + hub * .62 * math.cos(a), y + s * w * .2, z + hub * .62 * math.sin(a)), (3, 3, 3), steel, bone=G, detail=1)
for s in (1, -1):
    wheel(-56, s * 57, 52, 30, 33, 16, s, BACK)
    wheel(86, s * 42, 27, 17, 16, 14, s, FRONT)
kit.tube([(-56, -50, 52), (-56, 50, 52)], 8, steel, 14, BACK)
kit.tube([(86, -40, 27), (86, 40, 27)], 4.5, cream, 12, G)
kit.box((86, 0, 44), (15, 14, 56), red, bevel=3, bone=G)
a = math.radians(-9); c, n = math.cos(a), math.sin(a)          # the hero's clips hold Root_0 nose down by that much
level = lambda x, y, z: (-14 + (x + 14) * c + (z - 124.5) * n, y, 124.5 - (x + 14) * n + (z - 124.5) * c)
for p in kit.pieces(B) + kit.pieces(E): kit.bend(p, level)
print("the pipe ends at", [round(v, 1) for v in level(56, 14, 252)])   # for "points" in tractor.json
kit.finish("out/tractor.glb", blend="out/tractor.blend")
