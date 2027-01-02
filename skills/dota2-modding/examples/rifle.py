# A bolt-action rifle with a dragon on it for Sniper, built after a catalog picture: about 4 500 triangles.
#   python rifle_art.py          draws out/rifle_art.png (Pillow and numpy)
#   blender -b --factory-startup --python rifle.py
#   modkit mesh models/heroes/sniper/weapon.vmdl out/rifle.glb --out work/mod
# To learn here: one picture laid flat over the whole side (paint's image and frame), holes cut with
# solids, a weapon drawn standing and laid into the slot's space by turn() at the end.
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "scripts"))
import math, kit
# the gun is drawn standing: x to the muzzle, y to its left, z up; laid into the slot at the end
art = kit.paint("art", (0.5, 0.4, 0.05), glow=0.32, metal=0.2, rough=0.38, grain=0.05, wear=0.35, image=os.path.abspath("out/rifle_art.png"), frame=("xz", -64, -30, 64, 2))
black = kit.paint("black", (0.022, 0.022, 0.024), metal=0.35, rough=0.5, grain=0.15, wear=0.55)
steel = kit.paint("steel", (0.055, 0.056, 0.062), metal=0.85, rough=0.32, grain=0.15, wear=0.6)
pad = kit.paint("pad", (0.012, 0.012, 0.012), rough=0.9, bump=0.4, scale=1.2)
glass = kit.paint("glass", (0.01, 0.16, 0.10), rough=0.05, metal=0.3, glow=0.35, wear=0)
brass = kit.paint("gold", (0.75, 0.42, 0.06), metal=0.9, rough=0.25, wear=0.5)
B = "WeaponRoot_0"
# the chassis: butt, cheek, thumb hole, grip, guard, forend
body = kit.plate([(-60, -2.0), (-60, -27), (-54, -28), (-46, -25.5), (-35, -18.5), (-31.5, -17.5), (-28, -24), (-25.5, -28.5), (-20, -28.5), (-17.2, -25), (-15.5, -17.5), (-12, -14.6),
                  (4, -14.2), (16, -13.2), (46, -12.0), (60, -10.4), (62, -8.5), (62, -3.4), (-12, -3.4), (-17, -5.0), (-24, -5.4), (-30, -2.2), (-34, -.8), (-55, -.8)], "xz", -4.0, 4.0, art, bevel=1.3, steps=3, bone=B)
kit.cut(body, kit.plate([(-37, -7), (-30, -7.5), (-27, -10.5), (-28.5, -15), (-33, -15.5), (-37.5, -12.5), (-39, -9.5)], "xz", -9, 9, black, bevel=0, bone=B),
        kit.box((-40.5, 0, -23.5), (17, 20, 6), black, bevel=0, rot=(0, -32, 0), bone=B))
kit.box((-61.2, 0, -14.6), (3.6, 7.6, 26), pad, bevel=1.4, bone=B)
kit.box((-45, 0, .1), (19, 6.4, 2.6), black, bevel=1.1, bone=B)                      # the cheek rest
for x in (-50, -40): kit.tube([(x, 0, -4), (x, 0, 0)], 1.1, steel, 10, B)
kit.tube([(-15.5, 0, -15), (-15, 0, -20), (-11, 0, -21.6), (-3, 0, -21), (-1, 0, -18), (-1, 0, -14)], .8, black, 8, B)
kit.tube([(-9, 0, -14), (-8.3, 0, -17), (-9.6, 0, -19.4)], .7, steel, 8, B)
kit.box((7, 0, -19), (15, 5.4, 13), black, bevel=.9, rot=(0, 6, 0), bone=B)         # the magazine
for i in range(3): kit.box((7, 0, -16.5 - 2.6 * i), (13.4, 6, .9), steel, bevel=.25, rot=(0, 6, 0), bone=B, steps=1)
# receiver, bolt, barrel, brake
kit.tube([(-25, 0, -1.6), (-22, 0, -1.6), (24, 0, -1.6), (27, 0, -1.6)], [2.6, 3.7, 3.7, 3.0], black, 24, B)
kit.box((0, 0, 1.6), (46, 4.6, 3), black, bevel=.7, bone=B)
kit.box((3, 3.3, -.8), (14, 1.4, 3), steel, bevel=.4, bone=B)
kit.tube([(-19, 0, -1.6), (-19, -6.5, -3.4), (-19.6, -9.6, -5.6)], [1.1, .8, .8], steel, 10, B); kit.ball((-19.8, -10.6, -6.4), (3.4, 3.4, 3.4), black, bone=B, detail=2)
kit.tube([(25, 0, -1.6), (34, 0, -1.6), (128, 0, -1.6)], [2.9, 2.1, 1.55], steel, 20, B)
for k in range(6):                                                                  # flutes read as dark lines
    a = math.tau * k / 6 + .3; kit.tube([(40, 2.0 * math.cos(a) * .96, -1.6 + 2.0 * math.sin(a) * .96), (112, 1.62 * math.cos(a), -1.6 + 1.62 * math.sin(a))], .26, brass if k % 3 == 0 else black, 5, B)
kit.tube([(126, 0, -1.6), (127, 0, -1.6), (139, 0, -1.6), (140, 0, -1.6)], [2.0, 2.8, 2.8, 2.3], black, 20, B)
for x in (129.5, 133, 136.5): kit.box((x, 0, -1.6), (1.5, 6.1, 2.2), steel, bevel=.3, bone=B, steps=1)
# the scope
zs = 9.4
kit.tube([(-35, 0, zs), (-34.6, 0, zs), (-27, 0, zs), (-23, 0, zs), (8, 0, zs), (18, 0, zs), (30, 0, zs), (30.6, 0, zs)], [3.5, 3.9, 3.9, 2.5, 2.5, 4.4, 4.6, 4.2], black, 28, B)
for x, r in ((-35.1, 3.1), (30.7, 3.9)): kit.tube([(x - .15, 0, zs), (x + .15, 0, zs)], r, glass, 24, B)
for x, r in ((-26.6, 3.98), (-33.5, 3.98), (28.6, 4.68)): kit.tube([(x - .4, 0, zs), (x + .4, 0, zs)], r, brass, 28, B)
for x in (-15, 5): kit.tube([(x - 1.6, 0, zs), (x + 1.6, 0, zs)], 3.2, steel, 20, B); kit.box((x, 0, 4.6), (3.6, 4.4, 5), steel, bevel=.6, bone=B)
kit.lathe([(1.9, 2.3), (1.9, 5), (1.6, 5.5), (0, 5.5)], (-5, 0, zs), "z", black, 18, B); kit.lathe([(1.9, 2.3), (1.9, 4.6), (1.6, 5), (0, 5)], (-5, 0, zs), "y", black, 18, B)
# the bipod, folded forward
for s in (1, -1):
    kit.tube([(56, s * 3.6, -9), (66, s * 4.3, -9.6), (67, s * 4.3, -9.6), (88, s * 4.7, -10.6)], [1.1, 1.1, .8, .8], black, 10, B)
    kit.tube([(69 + .0, s * 4.35, -9.7), (84, s * 4.65, -10.4)], 1.15, steel, 8, B); kit.box((90, s * 4.7, -10.8), (4.4, 1.8, 2.6), pad, bevel=.5, bone=B)
kit.box((56, 0, -9.6), (6, 8.6, 3.4), black, bevel=.7, bone=B)
for x, z in ((-52, -6), (-52, -20), (-20, -9), (18, -8.6), (50, -7.6)):
    for s in (1, -1): kit.lathe([(1.2, 0), (1.2, .5), (.8, .8), (0, .5)] if s > 0 else [(1.2, 0), (1.2, -.5), (.8, -.8), (0, -.5)], (x, s * 4, z), "y", steel, 10, B)
kit.turn(lambda x, y, z: (x, z, -y))
kit.finish("out/rifle.glb", blend="out/rifle.blend")
