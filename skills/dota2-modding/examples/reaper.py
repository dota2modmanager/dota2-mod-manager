# Skywrath Mage as a winged reaper, sculpted after a catalog picture: the body and six slots.
#   modkit open models/heroes/skywrath_mage/skywrath_mage.vmdl_c --out work/src
#   blender -b --factory-startup --python reaper.py -- work/src look      one picture of it all, no textures
#   blender -b --factory-startup --python reaper.py -- work/src           out/<slot>.glb (KIT_ONLY="head staff" for some)
#   modkit mesh models/heroes/skywrath_mage/skywrath_mage.vmdl out/body.glb --out work/mod, and ..._<slot>.vmdl for the slots
# To learn here: the hero's own body stays under everything and gives the mass; plates are shells
# grown out of it, in rows that overlap; cloth fills what is between; every slot shares the same four
# metals and cloths, so the pieces read as one suit.
import math, os, random, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "scripts"))
import numpy as np
import kit, sculpt as s
from mathutils import Vector as V

args = sys.argv[sys.argv.index("--") + 1:]; LOOK = "look" in args; random.seed(7)
BODY = os.path.abspath(args[0]) + "/models/heroes/skywrath_mage/skywrath_mage.glb"
J = {k: V(v) for k, v in kit.joints(BODY).items()}
only = os.environ.get("KIT_ONLY", "").split(); wanted = lambda n: not only or n in only
L = lambda a, b, t: V(a).lerp(V(b), t)

steel = kit.paint("steel", (0.020, 0.022, 0.030), metal=0.95, rough=0.31, grain=0.35, wear=0.8, bump=0.12, scale=0.5)
trim = kit.paint("trim", (0.120, 0.118, 0.125), metal=0.95, rough=0.27, grain=0.3, wear=0.9, bump=0.1, scale=0.6)
bone = kit.paint("bone", (0.150, 0.118, 0.078), rough=0.6, grain=0.5, wear=0.5, bump=0.3, scale=0.5, relief="cracks", cell=5, deep=0.4)
cloth = kit.paint("cloth", (0.0085, 0.0085, 0.0125), rough=0.92, grain=0.6, wear=0.5, bump=0.3, scale=0.3, relief="weave", cell=1.2, deep=0.35)
mail = kit.paint("mail", (0.016, 0.016, 0.020), metal=0.5, rough=0.5, grain=0.4, wear=0.4, relief="scales", cell=1.9, deep=0.7)
hide = kit.paint("hide", (0.030, 0.023, 0.018), rough=0.62, grain=0.5, wear=0.6, bump=0.3, scale=0.5, relief="scales", cell=3.6, deep=0.7)
dead = kit.paint("dead", (0.040, 0.030, 0.023), rough=0.6, grain=0.5, wear=0.7, bump=0.4, scale=0.9, relief="cracks", cell=4, deep=0.35)
horn = kit.paint("horn", (0.010, 0.009, 0.010), rough=0.28, grain=0.4, wear=0.9, bump=0.2, scale=0.5)
feather = kit.paint("feather", (0.0075, 0.0080, 0.0125), rough=0.6, grain=0.5, wear=0.8, bump=0.25, scale=0.4)
quill = kit.paint("quill", (0.020, 0.020, 0.027), rough=0.5, wear=0.6)
eye = kit.paint("eye", (0.22, 0.68, 1.0), glow=1.0)
rune = kit.paint("rune", (0.20, 0.55, 0.95), glow=0.8, rough=0.3)

hero = s.body(BODY); soft, puff = hero.soft(3), hero.soft(5.5)
chase = s.scrolls(17, seed=2.0)
Z = lambda lo, hi, pts=((-60, -70), (60, 70)): (pts[0] + (lo,), pts[1] + (hi,))
fine = 1.0 if not LOOK else 1.7


def done(name, parts, detail, tris, size, more=None):
    if not wanted(name): return
    if not LOOK: kit.reset()
    if parts: s.carve(parts, detail=detail * fine, tris=tris, like=hero)
    if more: more()
    if not LOOK: kit.finish(f"out/{name}.glb", size=size, name="reaper_" + name)


# ---- the body: the hero's own, gloved, in mail, on a bird's feet ----
def body():
    under = hero & s.half((0, 0, 203), (0, 0, 1))                       # his head makes room for the skull
    feet = s.where(lambda x, y, z: z - 57, *Z(-20, 57)); ends = [s.arr(J["wrist_" + S] + V((3, 0, -9))) for S in "LR"]
    hand = lambda p: np.min([np.sqrt(((p - c) ** 2).sum(-1)) for c in ends], 0) - 19
    far = lambda p: np.min([np.sqrt(((p - s.arr(J["toeBase_" + S])) ** 2).sum(-1)) for S in "LR"], 0)
    ring = lambda p: 0.5 + 0.5 * np.sin(far(p) * 1.05)                  # the plates over a bird's toes
    parts = []
    for S in "LR":
        for name, end in s.tips(hero, J["toeBase_" + S], [f"toe_{i}__{S}" for i in range(4)]):
            d = (end - J[name]).normalized(); out = V((d.x, d.y, 0)) + V((.35, 0, 0)); a = end - d * 4     # talons, thick at the root and hooked
            parts.append((s.limb([a, end + d * 4 + out * 2.5, end + d * 9 + out * 2, end + d * 14 - out * 1.5], [4.3, 3.7, 2.3, .3]), horn, name))
        for f in ("Index", "Mid", "Thumb"):
            if f"{f}_1_{S}" not in J: continue                          # the right fist is one piece round the staff
            a, b = J[f"{f}_1_{S}"], J[f"{f}_2_{S}"]; d = (b - a).normalized()
            parts.append((s.limb([b + d * 1.5, b + d * 6 + V((0, 0, -.5)), b + d * 11 + V((-1.5, 0, -2.5))], [2.5, 1.9, .25]), horn, f"{f}_2_{S}"))
            parts.append((s.ball(a, 6.0), steel, f"{f}_1_{S}"))
    foot = (hero & feet).grow(1.4).press(ring, .8)
    parts += [(foot, hide, ""), (s.Shape(lambda p: np.maximum(hero(p) - 1.3, hand(p)), hero.lo, hero.hi).press(s.noise(5, 1), .8), dead, ""), (under, mail, "")]
    done("body", parts, .6, 8000, 2048)


# ---- the head: a skull in a hood that fits it ----
def head():
    at, size = V((7.5, 0, 217.5)), 1.1
    sk, eyes = s.skull(); sk = s.placed(sk, at, size)
    shape = s.melt(s.ball((3, 0, 221), (38, 31, 40)), s.ball((-9, 0, 214), (28, 27, 36)), s.limb([(-10, 0, 232), (-21, 0, 226), (-26, 0, 217)], [8, 5, 1.5]), k=8)
    face = s.melt(s.ball((25, 0, 217), (46, 23.5, 34)), s.ball((22, 0, 204), (30, 20, 20)), k=5)
    fold = s.folds((1, 0, .35), 9, 3.0)
    hood = s.shell(shape, -3.0, 0, s.where(lambda x, y, z: 196 - z, (-60, -40, 190), (60, 40, 260))).less(face, 2.2).press(fold, 1.3)
    lip = s.shell(face, -.6, 2.6, shape.grow(1.2).less(shape.grow(-3.6), .5) & s.half((0, 0, 205), (0, 0, -1)))       # the hem round the face
    drape = s.shell(puff, -2, 5.0, s.where(lambda x, y, z: np.maximum.reduce([np.sqrt((x + 1) ** 2 + (y * .86) ** 2) - 24 + 2.5 * np.sin(np.arctan2(y, x + 1) * 9), 188 - z - .25 * np.abs(y), z - 203]),
                                                             (-40, -40, 176), (40, 40, 214))).press(fold, 2.0)
    dark = s.ball((-4, 0, 213), (20, 22, 26))
    parts = [(s.ball(at + V(e) * size, 3.6), eye, "head") for e in eyes] + [(sk, bone, "head"), (lip, cloth, "head"), (s.melt(hood, drape, k=5), cloth, ""), (dark, cloth, "head")]
    parts[-2] = (parts[-2][0], cloth, lambda x, y, z: {"head": min(1, max(0, (z - 199) / 9)), "spine3": 1 - min(1, max(0, (z - 199) / 9))})
    parts.append((hero & s.half((0, 0, 200), (0, 0, 1)), None, ""))
    done("head", parts, .42, 6500, 2048)


# ---- the cuirass and the pauldrons ----
def shoulders():
    arm = s.limb([J["bicep_L"] + V((0, 4, 2)), J["elbow_L"]], [13.5, 12]).both_sides()
    ay = np.abs; front = (0, 0, 0)
    breast = s.where(lambda x, y, z: np.maximum(z - 196 + .004 * y * y, 166 - 5 * np.exp(-(y / 7) ** 2) + .012 * y * y - z), *Z(150, 200)).less(arm, 2)
    parts = s.plate(soft, -1, 5.2, breast, steel, trim, "spine3", chase=chase, deep=.9)
    parts += [(s.limb([(18, 0, 160), (21, 0, 172), (19.5, 0, 186), (16, 0, 193)], [1.2, 2.4, 2.6, 1.4]), trim, "spine3")]           # the keel down the breast
    for i, (lo, hi, out) in enumerate(((158, 169, 3.6), (150, 161, 3.1), (142, 153, 2.6))):                                        # the waist: three lames under it
        r = s.where(lambda x, y, z, lo=lo, hi=hi: np.maximum(z - hi, lo + .010 * y * y - 3.5 * np.exp(-(y / 6) ** 2) - z), *Z(135, 172)).less(arm, 2)
        parts += s.plate(soft, -1, out, r, steel, trim, "spine2" if i == 0 else "spine1", border=1.7, roll=.9)
    c = J["bicep_L"] + V((-.5, 5, 3)); a = V((0, .70, -.71)); P = []
    along = lambda x, y, z: (y - c.y) * a.y + (z - c.z) * a.z
    dome = s.melt(s.limb([c, c + a * 20], [20.5, 17.0]), s.ball(c + V((0, -10, 2)), (38, 26, 30)), k=6)
    for i, (lo, hi, grow) in enumerate(((-34, 5, 1.2), (1, 14, 0), (10, 23, -1.2))):                                             # the cap, and two lames slid under it
        r = s.where(lambda x, y, z, lo=lo, hi=hi: np.maximum.reduce([along(x, y, z) - hi + 3.0 * np.cos(x * .30) * (1 if i else .6) + .008 * x * x, lo - along(x, y, z), 13.5 - y]), (-40, 8, 150), (40, 70, 225))
        P += s.plate(dome.grow(grow), -2.6, 0, r, steel, trim, "bicep_L" if i else "clavicle_L", border=2.6, roll=1.7, chase=chase if i == 0 else None, deep=1.3)
    fin = s.board([(-17, 0), (17, 0), (20, 7), (12, 13), (9, 10), (4, 19), (0, 15), (-5, 21), (-9, 12), (-14, 15), (-19, 7)], c + V((-1, -12, 15)), [(1, 0, 0), (0, -.28, .96), (0, .96, .28)], lambda u, v, d: np.minimum(5, 1 + d * .8), 1)
    P += [(fin, steel, "clavicle_L")]                                                                                              # the guard that stands by the neck
    for x, y, up, out, r in ((-11, 10, 15, 11, 3.6), (1, 12, 20, 15, 4.2), (13, 9, 14, 11, 3.4)):                                  # horns
        b = c + V((x, y, 11)); P.append((s.limb([b + V((0, -3, -4)), b + V((x * .15, out * .5, up * .45)), b + V((x * .35, out, up))], [r, r * .62, .2]), horn, "clavicle_L"))
        P.append((s.limb([b + V((0, -1.5, -1)), b + V((x * .04, out * .14, up * .12))], [r * 1.35, r * 1.2]), trim, "clavicle_L"))
    sk, eyes = s.skull(); t = s.axes((.55, .75, .05)); at = c + V((11.5, 15, 2))                                                    # a small skull on the front of each
    parts += s.both(P)
    parts += s.both([(s.shell(soft, 2.5, 6.5, s.where(lambda x, y, z: np.maximum(np.abs(z - 198 - .12 * x) - 3.5, np.sqrt(x * x + y * y) - 24), (-30, -30, 185), (30, 30, 210))), trim, "spine3")])[:1]
    sleeve = s.shell(soft, -1, 2.4, s.limb([J["bicep_L"], L(J["bicep_L"], J["elbow_L"], .95)], [17, 15])).press(s.folds((.2, .5, -1), 7, 1.0), 1.6)
    parts += s.both([(sleeve, cloth, "")])
    parts.append((hero, None, ""))
    done("shoulders", parts, .62, 10000, 2048)


# ---- the arms ----
def bracers():
    e, w = J["elbow_L"], J["wrist_L"]; d = (w - e).normalized(); o = (V((-.45, .85, .2)) - d * (V((-.45, .85, .2)).dot(d))).normalized(); long = (w - e).length
    on = lambda x, y, z: (x - e.x) * d.x + (y - e.y) * d.y + (z - e.z) * d.z
    tube = s.limb([e - d * 4, w + d * 5], [19, 15]); P = []
    r = s.where(lambda x, y, z: np.maximum(on(x, y, z) - long * .96, long * .12 - on(x, y, z)), (-60, 0, 90), (80, 100, 200)) & tube
    P += s.plate(soft, -1, 4.8, r, steel, trim, "elbow_L", chase=chase, deep=.8)
    ridge = s.limb([L(e, w, .16) + o * 12.5, L(e, w, .5) + o * 11.5, L(e, w, .92) + o * 9.5], [3.0, 2.5, 1.6]); P.append((ridge, trim, "elbow_L"))
    for t, h, k in ((.24, 15, 3.0), (.47, 13, 2.7), (.70, 10, 2.3)):
        a = L(e, w, t) + o * 11; P.append((s.limb([a, a + o * h * .5 - d * 1.5, a + o * h - d * 6], [k, k * .62, .2]), horn, "elbow_L"))
    cop = s.ball(e + o * 2, (25, 25, 25)); r = s.half(e + o * 2, -o).grow(0) & s.ball(e + o * 2, 30)
    P += s.plate(cop, -2.5, 0, r, steel, trim, "elbow_L", border=2.2); P.append((s.limb([e + o * 13, e + o * 20 - d * 3, e + o * 27 - d * 9], [4, 2.5, .2]), horn, "elbow_L"))
    done("bracers", s.both(P) + [(hero, None, "")], .5, 5000, 1024)


# ---- the waist, the hips and the legs ----
def belt():
    parts = []; sk, eyes = s.skull(); at = V((25.5, 0, 136.5)); k = .66
    parts += [(s.ball(at + V(e) * k, 1.9), eye, "root") for e in eyes] + [(s.placed(sk, at, k), trim, "root")]
    ring = s.where(lambda x, y, z: np.maximum(np.abs(z - 141) - 4.2, np.sqrt(x * x + y * y) - 34), (-36, -36, 130), (36, 36, 150)); parts += s.plate(soft, -1, 5.0, ring, steel, trim, "root", border=1.6)
    edge = lambda x, y: np.arctan2(y, x + 2)
    for i, (lo, hi) in enumerate(((125, 138), (114, 128), (102, 117))):                 # the skirt of plates: rows that widen as they go down
        over = puff.grow(1.5 + 1.7 * i)
        r = s.where(lambda x, y, z, lo=lo, hi=hi: np.maximum.reduce([z - hi, lo - 4.5 * np.abs(np.cos(edge(x, y) * 3 + i * 1.57)) - z, 5.5 - y * (1 + .0 * x), np.abs(y) - 34]), (-34, 0, 90), (34, 36, 142))
        parts += s.both(s.plate(over, -.6, 2.6, r, steel, trim, "root" if i == 0 else "thigh_L", border=2.0, roll=1.1, chase=chase if i < 2 else None, deep=.7))
    wave = s.folds((0, 0, 1), 7, 5.0)
    def sheet(front):                                                                  # torn cloth before and behind
        sg = 1 if front else -1
        surface = lambda y, z: sg * ((22.5 if front else 18) + (140 - z) * .07 - .02 * y * y) + 1.5 * np.sin(y * .75 + z * .03)
        tear = lambda y: (84 if front else 76) + 7 * np.sin(y * 1.9) * np.cos(y * .7) + 5 * np.sin(y * 3.7)
        return s.where(lambda x, y, z: np.maximum.reduce([np.abs(x - surface(y, z)) - 1.3, np.abs(y) - 9.5 - (140 - z) * .07, z - 141, tear(y) - z]) * .8, (-36, -20, 64), (36, 20, 142)).press(wave, .9)
    parts += [(sheet(True), cloth, "root"), (sheet(False), cloth, "root")]
    chain = [J[f"skirt_tail_R{i}C0"] for i in range(4)]
    def tail_bones(x, y, z):
        t = min(2.999, max(0, sum(min(1, max(0, (V((x, 0, z)) - a).dot(b - a) / (b - a).length_squared)) for a, b in zip(chain, chain[1:])))); i = int(t)
        return {f"skirt_tail_R{i}C0": 1 - (t - i), f"skirt_tail_R{i + 1}C0": t - i}
    end = chain[3] + (chain[3] - chain[2]) * 1.1; pts = chain + [end]
    for j, (y, w, back) in enumerate(((0, 10, 1.0), (8, 9, .92), (-8, 9, .92), (15, 8, .78), (-15, 8, .78))):                       # the tail: five broad feathers
        line = [L(a, a, 0) + V((0, y * (.55 + .28 * i), 2.0 - abs(y) * .22)) for i, a in enumerate(pts)]; line[-1] = L(line[-2], line[-1], back)
        parts.append((s.moved(s.limb([(p.x, p.y, p.z * 5.5) for p in line], [w * .7, w, w * 1.1, w, 1.5]), lambda p: p * s.arr((1, 1, 5.5)), (-95, -45, 70), (5, 45, 140)), feather, tail_bones))
    P = []; kn, an, th = J["knee_L"], J["ankle_L"], J["thigh_L"]
    leg = s.where(lambda x, y, z: 1.0 - y, (-40, 0, 40), (40, 45, 135))
    P += s.plate(soft, -1, 5.0, s.where(lambda x, y, z: np.maximum.reduce([z - 120, 98 + .02 * (x - 3) ** 2 - z, 1.0 - y, y - 33]), (-40, 0, 88), (40, 45, 124)), steel, trim, "thigh_L", chase=chase, deep=.8)
    P += s.plate(soft, -1, 4.8, s.where(lambda x, y, z: np.maximum.reduce([z - 86 - 5 * np.exp(-((y - 13) / 6) ** 2) * (x > 0), 55 - 4 * np.exp(-((y - 12) / 5) ** 2) * (x > 0) - z, 1.0 - y]), (-40, 0, 46), (40, 45, 95)), steel, trim, "knee_L", chase=chase, deep=.9)
    k0 = kn + V((2.5, 0, 1)); cop = s.melt(s.ball(k0, (27, 25, 27)), s.ball(k0 + V((6, 0, 1)), (18, 15, 18)), k=5)
    P += s.plate(cop, -2.8, 0, s.where(lambda x, y, z: np.maximum(k0.x - 3 - x, .5 - y), (-20, 0, 70), (40, 45, 115)), steel, trim, "knee_L", border=2.4, roll=1.4)
    P.append((s.limb([k0 + V((13, 0, 1)), k0 + V((19, 0, 6)), k0 + V((22, 0, 15))], [4.2, 2.7, .25]), horn, "knee_L"))
    P.append((s.limb([L(kn, an, .22) + V((11, 0, 0)), L(kn, an, .55) + V((10.5, 0, 0)), L(kn, an, .88) + V((8.5, 0, 0))], [2.2, 2.2, 1.4]), trim, "knee_L"))
    parts += s.both(P) + [(hero, None, "")]; done("belt", parts, .65, 12000, 2048)


# ---- the wings: a thick arm, four rows of feathers ----
W = [J[f"lt_wing20_{i}_L"] for i in range(7)]; TIP = W[6] + V((5, 30, -4))
def plume(a, dr, l, wd, on, off, lean):
    """One feather hanging from a: a vane with slits torn into its edge, a shaft down its middle. The game gets a plain
    one."""
    dr = V(dr).normalized(); sd = V((.15, dr.z, -dr.y)).normalized(); slit = random.sample(range(4, 10), 2)
    xs = a.x + off; lay = lambda x, y, z: (x + xs + (a.z - z) * lean + 3.0 * math.sin((a.z - z) * .035), y, z)
    def vane(n, torn):
        sp, ed, mid = [], [], []
        for i in range(n):
            t = i / (n - 1); cv = a + dr * l * t + sd * 6 * t * t; gap = torn and i in slit
            wi = wd * math.sin(math.pi * min(1, t * .785 + .2)) ** .5 * (.62 if gap else 1)
            sp.append(cv - sd * wi * .46); ed.append(cv + sd * wi * .56 - dr * (4 if gap else 0)); mid.append(cv)
        return kit.bend(kit.blade([(p.y, p.z) for p in sp], [(p.y, p.z) for p in ed], [2.4 * (1 - .6 * i / n) for i in range(n)], feather, on, "yz", 0), lay), mid
    fine_, mid = vane(11, True)
    q = kit.bend(kit.tube([(0, p.y, p.z) for p in mid[:-1]], [1.5 * (1 - .75 * i / 11) for i in range(10)], quill, 5, on), lay)
    light, _ = vane(4, False)
    return [light, fine_, q]


def wings():
    def rows():
        P = []; path = [(W[1], 1), (W[2], 2), (W[3], 3), (W[4], 4), (W[5], 5), (W[6], 6), (TIP, 6)]
        for cnt, ln, wd, off, lean in ((27, 1.5, 24, 0, .10), (23, 1.15, 23, -3.5, -.16), (24, .85, 21, 4.5, .24), (22, .52, 19, 6.5, .16), (22, .5, 19, -6.5, -.10)):
            for k in range(cnt):
                t = (k + .3) / cnt * (len(path) - 1); i = min(int(t), len(path) - 2); (a, on), (b, _) = path[i], path[i + 1]; at = L(a, b, t - i); q = k / (cnt - 1)
                long = (36 + 44 * math.sin(math.pi * (q * .8 + .12)) + 14 * q) * ln * random.uniform(.88, 1.08)
                P.append(plume(at, (0, -.35 + 1.55 * q ** 1.4, -1 + .75 * q ** 2), long, wd * (1 - .25 * q), f"lt_wing20_{on}_L", off, lean))
        for three in P:
            kit.stand_in(*kit.mirror(*three, bones=(("lt_wing20_", "lt_wing21_"), ("_L", "_R")))); kit.stand_in(*three)
    names = [f"lt_wing20_{i}_L" for i in range(7)]; parts = []
    down = s.noise(3.2, 2.0); tuft = lambda p: np.abs(np.sin(p[..., 1] * .55 + 2 * down(p))) * np.abs(np.sin(p[..., 2] * .42 + 2 * down(p)))
    for i, (a, b, ra, rb) in enumerate(zip(W, W[1:] + [TIP], (9, 10, 10.5, 9.5, 8.5, 7, 5.2), (10, 10.5, 9.5, 8.5, 7, 5.2, 1.5))): parts.append((s.limb([a, b], [ra, rb]).press(tuft, 2.2), feather, names[i]))
    hook = W[3] + V((2, -3, 4)); parts.append((s.limb([hook, hook + V((3, -5, 13)), hook + V((9, -4, 26))], [5, 3.4, .3]), horn, names[3]))
    hook = W[5] + V((2, 0, 4)); parts.append((s.limb([hook, hook + V((3, 2, 9)), hook + V((8, 5, 17))], [3.6, 2.3, .3]), horn, names[5]))
    other = [(m, p, b.replace("lt_wing20_", "lt_wing21_").replace("_L", "_R")) for (m, p, _), (_, _, b) in zip(s.both(parts)[len(parts):], parts)]
    done("wings", parts + other, .8, 4500, 2048, rows)


# ---- the scythe: the slot's shaft runs along x ----
def staff():
    S = "staff_1"; bow = lambda x: 3.2 * math.sin((x + 116) / 246 * math.pi * 1.5 + .5); parts = []
    grip = s.limb([(-112 + 14 * i, bow(-112 + 14 * i), 0) for i in range(14)], [3.0] + [3.3] * 12 + [3.6])
    wrap = lambda p: np.abs(np.sin(p[..., 0] * .62 + np.arctan2(p[..., 2], p[..., 1]) * .5)); parts.append((grip.press(wrap, .8), cloth, S))
    for x in (-98, -58, 20): parts.append((s.turned([(0, -4), (4.6, -4), (5.6, -2), (4.8, 0), (5.6, 2), (4.6, 4), (0, 4)], (x, bow(x), 0), (1, .03, 0)).grow(.4), trim, S))
    parts.append((s.melt(s.limb([(-108, bow(-108), 0), (-116, 1, 0), (-136, 0, 0)], [4.6, 5.4, .3]), *[s.limb([(-114, 1, 0), (-120, 7 * c, 7 * n), (-112, 11 * c, 11 * n)], [2.5, 1.8, .2]) for c, n in ((1, 0), (-.5, .87), (-.5, -.87))], k=2), steel, S))
    spine = []                                                                         # a backbone holds the blade
    for i in range(7):
        x = 62 + 8.2 * i; r = 5.6 + .55 * i; c = V((x, bow(x), 0))
        spine += [s.turned([(0, -3.2), (r, -3.2), (r * .82, 0), (r, 3.2), (0, 3.2)], c, (1, .03, 0)).grow(.5)]
        for cc, nn in ((1, 0), (-.45, .89), (-.45, -.89)): spine.append(s.limb([c, c + V((4, r * 1.25 * cc, r * 1.25 * nn)), c + V((9, r * 1.9 * cc, r * 1.9 * nn))], [2.6, 1.9, .5]))
    parts.append((s.melt(*spine, k=1.6), bone, S))
    sk, eyes = s.skull(); t = s.axes((.35, -.94, 0), (.94, .35, 0)); at, k = V((126, 1, 0)), 1.0; turn_ = s.arr(t)
    parts[:0] = [(s.ball(at + V((turn_.T @ s.arr(e)).tolist()) * k, 3.3), eye, S) for e in eyes]; parts.insert(2, (s.placed(sk, at, k, t), bone, S))
    for n in (1, -1): parts.append((s.limb([(126, 6, n * 8), (136, 17, n * 15), (151, 24, n * 14), (163, 23, n * 8)], [4.6, 3.8, 2.4, .3]), horn, S))
    def arc(r, a0, a1, cx, cy, n=19): return [(cx + r * math.cos(math.radians(a0 + (a1 - a0) * i / (n - 1))), cy + r * math.sin(math.radians(a0 + (a1 - a0) * i / (n - 1)))) for i in range(n)]
    back = arc(128, 36, -60, 16, -66); inner = arc(84, 36, -60, 16, -70); cut = [(a + (p[0] - a) * (i / 18) ** 2.6, b + (p[1] - b) * (i / 18) ** 2.6) for i, ((a, b), p) in enumerate(zip(inner, back))]
    barbs = []
    for i, p in enumerate(back[:-1]):
        barbs.append(p)
        if i in (3, 6, 9, 12):
            q = back[i + 1]; n = V((p[0] - 16, p[1] + 66)).normalized(); barbs.append((p[0] + n.x * 15 + (q[0] - p[0]) * 1.5, p[1] + n.y * 15 + (q[1] - p[1]) * 1.5)); barbs.append((L((*p, 0), (*q, 0), .7).x, L((*p, 0), (*q, 0), .7).y))
    outline = barbs + [back[-1]] + cut[::-1]; flat = np.eye(3)
    rad = lambda u, v: np.sqrt((u - 16) ** 2 + (v + 67) ** 2)
    blade = s.board(outline, (0, 0, 0), flat, lambda u, v, d: np.minimum(9.5, .5 + d * .85) - 2.6 * np.exp(-((rad(u, v) - 116) / 3.2) ** 2), .5).press(s.scrolls(19, .13, 4.0), .55)
    marks = []                                                                         # runes cut along the fuller, lit from inside
    for i in range(9):
        a = math.radians(20 - 7.0 * i); c = V((16 + 107 * math.cos(a), -67 + 107 * math.sin(a), 0)); u, v = V((-math.sin(a), math.cos(a), 0)), V((math.cos(a), math.sin(a), 0))
        for p, q in (((-2.6, 0), (2.6, 0)), ((-2.6, 0), (-.4, 3)), ((2.6, 0), (.4, -3)))[: 2 + i % 2]: marks.append(s.limb([c + u * p[1] + v * p[0], c + u * q[1] + v * q[0]], [.75, .75]))
    slab = s.where(lambda x, y, z: np.abs(z) - 5.35, (0, -230, -6), (170, 60, 6)); flatmarks = s.Shape(lambda p: np.maximum(np.min([m(p * s.arr((1, 1, 0))) for m in marks], 0), slab(p)), (40, -230, -6), (170, 60, 6))
    parts.insert(0, (flatmarks & blade.grow(.5), rune, S)); parts.append((blade, steel, S))
    hook = [(112, 6), (122, 22), (118, 42), (102, 62), (78, 74), (92, 54), (98, 38), (98, 22), (100, 8)]
    parts.append((s.board(hook, (0, 0, 0), flat, lambda u, v, d: np.minimum(8, .5 + d * 1.1), .5), steel, S))
    done("staff", parts, .5, 8000, 2048)


for make in (body, head, shoulders, bracers, belt, wings): make()
if LOOK:
    kit.preview("out/look.png", turns=(0, 40, 180), tall=270); kit.preview("out/head.png", turns=(0, 40, 90), at=(0, 0, 205), tall=90)
    kit.preview("out/legs.png", turns=(0, 40, 180), at=(0, 0, 75), tall=160); kit.reset()
staff()
if LOOK and wanted("staff"): kit.preview("out/staff.png", turns=(270,), tilt=89, width=1100); kit.preview("out/haft.png", turns=(270, 270), at=(100, -10, 0), tall=110, tilt=70)
