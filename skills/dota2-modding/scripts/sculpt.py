"""Sculpting in numbers, inside Blender: solids that grow together, armour that grows out of the hero.

    import kit, sculpt as s
    hero = s.body("work/src/.../hero.glb")                    # the hero as a volume
    chest = s.shell(hero.soft(3), 2, 6, s.box((0,0,170), (60,60,44)), rim=(2.5, 1.5))     # a fitted plate
    kit_piece = s.carve([(chest, steel, ""), (hero, skin, "")], detail=0.5, tris=6000)

A Shape answers how far any point lies from its surface, below zero inside. So shapes join (a + b),
take away (a - b), keep what they share (a & b), melt into one another (s.melt), swell (.grow), take a
pattern (.press) without a seam or a polygon to mind. carve() turns them into a dense mesh to bake from and a light
one for the game. Units and axes are the game's: x forward, y to the hero's left, z up."""
import math, os, sys

import bpy, bmesh
import numpy as np
import openvdb
from mathutils import Vector
from mathutils.bvhtree import BVHTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import kit

F = np.float32
FAR = 16.0
arr = lambda p: np.asarray(p, F)


def smin(a, b, k):
    """The lesser of two, rounded over k units where they meet."""
    if k <= 0: return np.minimum(a, b)
    h = np.maximum(k - np.abs(a - b), 0) / k
    return np.minimum(a, b) - h * h * h * k / 6


smax = lambda a, b, k: -smin(-a, -b, k)


class Shape:
    def __init__(self, f, lo, hi): self.f, self.lo, self.hi = f, arr(lo), arr(hi)
    def __call__(self, p):
        """Worked out only near the shape; further than FAR from its box, the way to the box will do."""
        q = np.maximum(np.maximum(self.lo - p, p - self.hi), 0); far = np.sqrt((q * q).sum(-1)); near = far < FAR
        if near.all(): return self.f(p)
        if near.any(): far[near] = self.f(p[near])
        return far
    def __add__(a, b): return melt(a, b, k=0)
    def __and__(a, b): return Shape(lambda p: np.maximum(a(p), b(p)), np.maximum(a.lo, b.lo), np.minimum(a.hi, b.hi))
    def __sub__(a, b): return Shape(lambda p: np.maximum(a(p), -b(p)), a.lo, a.hi)
    def both(a, b, k=1.0): return Shape(lambda p: smax(a(p), b(p), k), np.maximum(a.lo, b.lo), np.minimum(a.hi, b.hi))
    def less(a, b, k=1.0):
        """Taken away with a rounded edge."""
        return Shape(lambda p: smax(a(p), -b(p), k), a.lo, a.hi)
    def grow(a, by): return Shape(lambda p: a(p) - by, a.lo - by, a.hi + by)
    def press(a, pattern, high, reach=None):
        """The surface raised by high * pattern(points), pattern 0..1 (or -1..1)."""
        h = abs(high)
        return Shape(lambda p: a(p) - high * pattern(p), a.lo - h, a.hi + h)
    def both_sides(a):
        """What is drawn on the hero's left, on the right as well."""
        lo, hi = a.lo.copy(), a.hi.copy(); far = max(abs(lo[1]), abs(hi[1])); lo[1], hi[1] = -far, far
        return Shape(lambda p: a(p * arr((1, 0, 1)) + np.abs(p) * arr((0, 1, 0))), lo, hi)


# ---- solids ----

def _ends(points, r):
    p = arr(points); r = np.max(r)
    return p.min(0) - r, p.max(0) + r


def ball(at, size):
    """An ellipsoid: size is its whole width along x, y, z, or one number."""
    c, r = arr(at), arr(np.broadcast_to(size, 3)) / 2

    def f(p):
        q = (p - c) / r; k0 = np.sqrt((q * q).sum(-1)); k1 = np.sqrt(((q / r) ** 2).sum(-1))
        return np.where(k0 < 0.1, -r.min(), k0 * (k0 - 1) / np.maximum(k1, 1e-6))
    return Shape(f, c - r, c + r)


def limb(points, radii, melt_=None):
    """A round limb through points, its radius given at each: arms, tails, horns, roots, bones."""
    pts, rad = arr(points), arr(np.broadcast_to(radii, len(points)))

    def f(p):
        best = None
        for a, b, ra, rb in zip(pts, pts[1:], rad, rad[1:]):
            d = b - a; t = np.clip(((p - a) @ d) / max(float(d @ d), 1e-9), 0, 1)
            e = np.sqrt(((p - a - t[..., None] * d) ** 2).sum(-1)) - (ra + (rb - ra) * t)
            best = e if best is None else smin(best, e, melt_ if melt_ is not None else min(ra, rb) * 0.5)
        return best
    return Shape(f, *_ends(pts, rad))


def box(at, size, round_=0.0, turn=None):
    """turn: three axes (rows) the box lies along; see axes()."""
    c, h = arr(at), arr(size) / 2 - round_; m = arr(turn) if turn is not None else np.eye(3, dtype=F)

    def f(p):
        q = np.abs((p - c) @ m.T) - h
        return np.sqrt((np.maximum(q, 0) ** 2).sum(-1)) + np.minimum(q.max(-1), 0) - round_
    r = np.abs(m.T) @ (h + round_)
    return Shape(f, c - r, c + r)


def axes(forward, up=(0, 0, 1)):
    """Three rows: along `forward`, sideways, and the up that is left."""
    x = Vector(forward).normalized(); y = Vector(up).cross(x).normalized(); return [tuple(x), tuple(y), tuple(x.cross(y))]


def half(at, out):
    """Everything behind a plane: `out` points to what is left out."""
    c, n = arr(at), arr(out); n = n / np.linalg.norm(n)
    return Shape(lambda p: (p - c) @ n, (-1e4,) * 3, (1e4,) * 3)


def board(outline, at, turn, thick, round_=0.0, edge=None):
    """A flat shape cut from a board: outline [(a, b)...] on the axes turn[0], turn[1]. thick may be a
    function of (a, b), which is how a blade gets its bevel: thick where the back is, 0 at the edge."""
    pts, c, m = arr(outline), arr(at), arr(turn)
    far = np.linalg.norm(pts, axis=1).max() + (thick if isinstance(thick, (int, float)) else 10)

    def flat(q):
        best, sign = np.full(q.shape[:-1], 1e9, F), np.ones(q.shape[:-1], F)
        for i in range(len(pts)):
            a, b = pts[i - 1], pts[i]; e, w = b - a, q - a
            t = np.clip((w @ e) / max(float(e @ e), 1e-9), 0, 1)
            best = np.minimum(best, ((w - t[..., None] * e) ** 2).sum(-1))
            c1, c2, c3 = q[..., 1] >= a[1], q[..., 1] < b[1], e[0] * w[..., 1] > e[1] * w[..., 0]
            sign = np.where((c1 & c2 & c3) | (~c1 & ~c2 & ~c3), -sign, sign)
        return sign * np.sqrt(best)

    def f(p):
        q = (p - c) @ m.T; d = flat(q[..., :2])
        t = thick(q[..., 0], q[..., 1], -d) if callable(thick) else thick
        return smax(d, np.abs(q[..., 2]) - t / 2, round_)
    return Shape(f, c - far, c + far)


def turned(profile, at, along):
    """A lathe's work: profile [(radius, height)...] as a closed outline about the axis `along`."""
    a = axes(along); side = board([(max(r, -1), h) for r, h in profile], (0, 0, 0), np.eye(3), 1e4); c, m = arr(at), arr(a)
    far = max(math.hypot(r, h) for r, h in profile)

    def f(p):
        q = (p - c) @ m.T; r = np.sqrt(q[..., 1] ** 2 + q[..., 2] ** 2)
        return side(np.stack([r, q[..., 0], np.zeros_like(r)], -1))
    return Shape(f, c - far, c + far)


def melt(*shapes, k=3.0):
    """One solid of many, their meeting filled over k units: muscle, bone, one body."""
    def f(p):
        out = shapes[0](p)
        for s in shapes[1:]: out = smin(out, s(p), k)
        return out
    return Shape(f, np.min([s.lo for s in shapes], 0), np.max([s.hi for s in shapes], 0))


def moved(shape, move, lo, hi):
    """The shape read at move(points): a twist, a bend, a turn. lo, hi: where it ends up."""
    return Shape(lambda p: shape(move(p)), lo, hi)


def placed(shape, at, size=1.0, turn=None):
    """A shape drawn round 0,0,0 put elsewhere, larger or smaller, along axes()."""
    c, m = arr(at), arr(turn) if turn is not None else np.eye(3, dtype=F)
    r = np.linalg.norm(np.maximum(np.abs(shape.lo), np.abs(shape.hi))) * size
    return Shape(lambda p: shape((p - c) @ m.T / size) * size, c - r, c + r)


def where(f, lo, hi):
    """A region by a formula of x, y, z, below zero inside: np.maximum(z - 190, 160 - 0.3 * abs(y) - z)."""
    return Shape(lambda p: np.asarray(f(p[..., 0], p[..., 1], p[..., 2]), F), lo, hi)


# ---- a model of the game as a volume ----

class Volume(Shape):
    def __init__(self, grid, lo, step, skin=None):
        self.grid, self.step, self.skin = grid.astype(F), step, skin
        super().__init__(self.read, lo, arr(lo) + (arr(grid.shape) - 1) * step)

    def read(self, p):
        q = (p - self.lo) / self.step; top = arr(self.grid.shape) - 1.001
        c = np.clip(q, 0, top); out = np.sqrt(((q - c) ** 2).sum(-1)) * self.step
        i = c.astype(np.int32); t = c - i; g = self.grid; x, y, z = i[..., 0], i[..., 1], i[..., 2]; u, v, w = t[..., 0], t[..., 1], t[..., 2]
        return out + (((g[x, y, z] * (1 - w) + g[x, y, z + 1] * w) * (1 - v) + (g[x, y + 1, z] * (1 - w) + g[x, y + 1, z + 1] * w) * v) * (1 - u)
                      + ((g[x + 1, y, z] * (1 - w) + g[x + 1, y, z + 1] * w) * (1 - v) + (g[x + 1, y + 1, z] * (1 - w) + g[x + 1, y + 1, z + 1] * w) * v) * u)

    def soft(self, units):
        """The same body with its small forms smoothed away: what a plate is hammered over."""
        g, n = self.grid, units / self.step; r = max(1, int(n * 2.5)); k = np.exp(-0.5 * (np.arange(-r, r + 1) / n) ** 2); k = (k / k.sum()).astype(F)
        for ax in range(3):
            pad = np.pad(g, [(r, r) if a == ax else (0, 0) for a in range(3)], mode="edge"); n0 = g.shape[ax]
            g = sum(k[i] * np.take(pad, np.arange(i, i + n0), axis=ax) for i in range(2 * r + 1))
        return Volume(g, self.lo, self.step, self.skin)


def _triangles(ob):
    me = ob.data; me.calc_loop_triangles(); v = np.empty(len(me.vertices) * 3, F); me.vertices.foreach_get("co", v)
    t = np.empty(len(me.loop_triangles) * 3, np.int32); me.loop_triangles.foreach_get("vertices", t)
    return v.reshape(-1, 3), t.reshape(-1, 3)


def body(glb, step=1.5, room=14.0, keep=None):
    """A GLB of the game (`modkit open`) as a Volume that also knows the hero's weights. Holes under
    worn items do no harm: inside is told by the angle the surface takes up. keep(x, y, z) -> bool
    leaves parts of it out."""
    obs = kit.load(glb); had = len(kit._pieces) - len(obs)
    verts, tris, groups, n = [], [], [], 0
    for o in obs:
        v, t = _triangles(o)
        names = {g.index: g.name for g in o.vertex_groups}
        groups += [{names[g.group]: g.weight for g in x.groups if g.weight > 0.01} for x in o.data.vertices]
        verts.append(v); tris.append(t + n); n += len(v)
    for o in obs: bpy.data.objects.remove(o)
    del kit._pieces[had:]
    v, t = np.concatenate(verts), np.concatenate(tris)
    if keep: t = t[[bool(keep(*c)) for c in v[t].mean(1)]]
    lo = v[t].min((0, 1)) - room; shape = np.ceil((v[t].max((0, 1)) + room - lo) / step).astype(int) + 1
    tree = BVHTree.FromPolygons(v.tolist(), t.tolist())
    saved = f"{glb}.{hash((step, room, len(t), float(v.sum()))) & 0xffffffff:x}.npy"       # the slow half is done once a model
    if os.path.exists(saved): return Volume(np.load(saved), lo, step, (tree, v, t, groups))
    pts = (np.stack(np.meshgrid(*map(np.arange, shape), indexing="ij"), -1).reshape(-1, 3) * step + lo).astype(F)
    far = np.fromiter((tree.find_nearest(p)[3] for p in pts.tolist()), F, len(pts))
    inside = np.zeros(len(pts), bool); near = np.nonzero(far < step * 1.8)[0]; a, b, c = v[t[:, 0]], v[t[:, 1]], v[t[:, 2]]
    for i in range(0, len(near), 1500):
        p = pts[near[i:i + 1500], None]; A, B, C = a - p, b - p, c - p
        la, lb, lc = (np.sqrt((q * q).sum(-1)) for q in (A, B, C))
        det = (A * np.cross(B, C)).sum(-1); low = la * lb * lc + (A * B).sum(-1) * lc + (B * C).sum(-1) * la + (C * A).sum(-1) * lb
        inside[near[i:i + 1500]] = np.abs(np.arctan2(det, low).sum(-1)) > math.pi      # half of the whole sphere
    sign, known = np.where(inside, -1, 1).reshape(shape), (far < step * 1.8).reshape(shape)
    for _ in range(max(shape)):                                                        # deeper in: as the neighbour is
        if known.all(): break
        for ax in range(3):
            for d in (1, -1):
                k2, s2 = np.roll(known, d, ax), np.roll(sign, d, ax); new = k2 & ~known; sign[new] = s2[new]; known |= new
    grid = (far.reshape(shape) * sign).astype(F); np.save(saved, grid)
    return Volume(grid, lo, step, (tree, v, t, groups))


def shell(over, low, high, where, rim=None, soft=0.6):
    """A plate lying over a shape from `low` to `high` units above it, kept inside `where` (a Shape).
    rim=(width, height): its border is rolled, which is most of what makes a plate read as steel."""
    def f(p):
        w = where(p); d = over(p); top = high
        if rim: top = high + rim[1] * np.sqrt(np.clip(1 - ((w + rim[0] * 0.9) / rim[0]) ** 2, 0, 1))
        return smax(smax(d - top, low - d, soft), w, soft)
    more = high + (rim[1] if rim else 0)
    return Shape(f, np.maximum(over.lo, where.lo) - more, np.minimum(over.hi, where.hi) + more)


def plate(over, low, high, region, steel, trim, bone="", border=2.4, roll=1.3, chase=None, deep=0.8):
    """A whole plate for carve(): the field, chased with a pattern, and its rolled border in another metal."""
    field = shell(over, low, high, region.grow(-border * 0.7))
    if chase: field = field.press(chase, deep)
    return [(shell(over, low - 0.3, high + roll, region.less(region.grow(-border), 0.6), soft=1.1), trim, bone), (field, steel, bone)]


def both(parts):
    """The parts of the hero's left side on the right one too, their bones' names turned with them."""
    other = lambda b: b[:-2] + "_R" if b.endswith("_L") else b
    flip = lambda s: Shape(lambda p: s(p * arr((1, -1, 1))), s.lo * arr((1, 0, 1)) - s.hi * arr((0, 1, 0)), s.hi * arr((1, 0, 1)) - s.lo * arr((0, 1, 0)))
    return list(parts) + [(flip(s), m, other(b) if isinstance(b, str) else b) for s, m, b in parts]


def skull():
    """A human skull about 27 units high looking along x, its middle at 0,0,0: (bone, the two eyes' places)."""
    two = lambda s: s.both_sides()
    head = melt(ball((-2.5, 0, 4.5), (26, 20, 21)), two(limb([(8.6, 7.4, 2.6), (10.2, 4.0, 4.6), (10.0, 0, 3.4)], [1.7, 1.9, 1.7])),
                two(limb([(8.6, 7.2, -2.6), (4, 9.4, -2.2), (-3, 9.3, -0.8)], [1.9, 1.5, 1.2])), ball((6.0, 0, -4.6), (11, 11.5, 9)), k=3.0)
    jaw = melt(two(limb([(-1.5, 8.6, -3), (-0.5, 8.4, -10.5), (6, 5.6, -14.4), (10.2, 0, -15)], [1.6, 2.0, 2.0, 2.3])), k=1)
    head = head.less(two(ball((11.5, 4.5, 0.4), (10, 7.4, 6.6))), 1.4).less(two(ball((12, 1.2, -4.0), (7, 2.6, 5.4))), 0.8)
    head = head.less(two(ball((5, 12.4, 2), (13, 7, 9))), 3.0)
    up, low = [], []
    for i in range(6):
        a = math.radians(6 + 13.5 * i); x, y = 4.2 + 7.4 * math.cos(a), 5.9 * math.sin(a)
        up.append(limb([(x - 0.3, y, -7.4), (x, y, -10.4)], [1.05, 0.8])); low.append(limb([(x - 0.2, y, -13.6), (x, y, -11.1)], [0.95, 0.75]))
    return melt(head, two(melt(*up, *low, k=0.25)), jaw, k=0.5), [(7.2, 4.3, 0.4), (7.2, -4.3, 0.4)]


def tips(like, base, bones):
    """Where the hero's skin ends along each bone, seen from `base`: the ends of toes and fingers."""
    _, v, _, groups = like.skin; b = arr(base); out = []
    for name in bones:
        own = [i for i, g in enumerate(groups) if g.get(name, 0) > 0.5]
        if own: q = v[own]; out.append((name, Vector(q[np.argmax(((q - b) ** 2).sum(1))].tolist())))
    return out


# ---- patterns: 0..1 over points ----

_dice = np.random.default_rng(11).random((32, 32, 32)).astype(F)


def noise(scale, seed=0.0, octaves=3):
    def f(p):
        out, amp, q = 0, 1, p / scale + seed * 7.3
        for _ in range(octaves):
            i = np.floor(q).astype(np.int32); t = q - i; t = t * t * (3 - 2 * t); i &= 31; j = (i + 1) & 31
            c = lambda a, b, d: _dice[a[..., 0], b[..., 1], d[..., 2]]
            u, v, w = t[..., 0], t[..., 1], t[..., 2]
            out = out + amp * (((c(i, i, i) * (1 - w) + c(i, i, j) * w) * (1 - v) + (c(i, j, i) * (1 - w) + c(i, j, j) * w) * v) * (1 - u)
                               + ((c(j, i, i) * (1 - w) + c(j, i, j) * w) * (1 - v) + (c(j, j, i) * (1 - w) + c(j, j, j) * w) * v) * u)
            amp, q = amp * 0.5, q * 2.03
        return out / (2 - 2 ** (1 - octaves))
    return f


def scrolls(size, width=0.16, seed=0.0):
    """Flowing raised lines, the same on both sides of the hero: chased steel."""
    n = noise(size, seed, 1)
    return lambda p: np.clip(1 - np.abs(((n(p * arr((1, 0, 1)) + np.abs(p) * arr((0, 1, 0))) * 5) % 1) - 0.5) / width, 0, 1) ** 0.7


def folds(axis, size, seed=0.0):
    """Cloth hanging: long waves along `axis`."""
    n = noise(size * 2.5, seed, 2); a = arr(axis) / np.linalg.norm(axis)
    return lambda p: 0.5 + 0.5 * np.sin((n(p - (p @ a)[..., None] * a * 0.85) * 14))


def studs(points, size):
    """Round heads at points."""
    c = arr(points)
    def f(p):
        d = np.full(p.shape[:-1], 1e9, F)
        for q in c: d = np.minimum(d, ((p - q) ** 2).sum(-1))
        return np.sqrt(np.clip(1 - d / size ** 2, 0, 1))
    return f


# ---- shapes to meshes ----

def _mesh(f, lo, hi, h):
    n = 8; lo = arr(lo) - 2 * h; blocks = np.ceil((arr(hi) + 2 * h - lo) / (n * h)).astype(int)
    at = np.stack(np.meshgrid(*map(np.arange, blocks), indexing="ij"), -1).reshape(-1, 3)
    mid = f((lo + (at + 0.5) * n * h).astype(F)); near = np.abs(mid) < min(n * h * 1.45 + 3, FAR - 1)
    g = openvdb.FloatGrid(3 * h)
    for b in at[~near & (mid < 0)]: g.fill(tuple(int(x) for x in b * n), tuple(int(x) for x in b * n + n - 1), -3 * h)
    cell = np.stack(np.meshgrid(*[np.arange(n)] * 3, indexing="ij"), -1).reshape(-1, 3); near = at[near]
    for i in range(0, len(near), 400):
        part = near[i:i + 400]; d = f((lo + (part[:, None] * n + cell) * h).reshape(-1, 3).astype(F))
        for b, x in zip(part, np.clip(d, -3 * h, 3 * h).reshape(-1, n, n, n)): g.copyFromArray(x.astype(F), ijk=tuple(int(q) for q in b * n))
    v, quads = g.convertToQuads(isovalue=0.0)
    return v * h + lo, quads


def _object(name, v, faces):
    me = bpy.data.meshes.new(name); me.from_pydata(v.tolist(), [], faces.tolist()); me.update()
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o


def carve(parts, detail=0.5, tris=4000, like=None, smooth=True):
    """Solids into one piece for kit.finish. parts: (shape, paint, bone) from the most important on;
    they are cut as one body, each face painted as the solid it lies on. A bone's name makes that part
    stiff; "" lets it bend as the hero's own skin does there (`like`: the Volume of sculpt.body); a function of
    (x, y, z) that answers {bone: share} is for a tail or a cloak with a chain of bones.
    detail: the size in units of the least thing kept; tris: what the game gets, the rest goes into its normal map.
    A part with the paint None is what the others lie on: it shapes the cut and then goes, and with it every
    face nobody could see. Put the hero there under his own armour."""
    shapes = [s for s, _, _ in parts]
    whole = lambda p: np.min([s(p) for s in shapes], 0)
    v, q = _mesh(whole, np.min([s.lo for s in shapes], 0), np.max([s.hi for s in shapes], 0), detail)
    if not len(q): raise SystemExit("carve: nothing there, check the solids' places")
    which = np.argmin([s(v[q].mean(1).astype(F)) for s in shapes], 0)
    shown = np.array([m is not None for _, m, _ in parts])[which]; q, which = q[shown], which[shown]
    used = np.unique(q); new = np.zeros(len(v), int); new[used] = np.arange(len(used)); v, q = v[used], new[q]
    high = _object("high", v, q); me = high.data
    paints = list(dict.fromkeys(m for _, m, _ in parts if m is not None))
    for m in paints: me.materials.append(bpy.data.materials[m])
    me.polygons.foreach_set("material_index", np.array([paints.index(m) if m is not None else 0 for _, m, _ in parts])[which]); me.shade_smooth()
    low = high.copy(); low.data = me.copy(); low.name = "low"; bpy.context.scene.collection.objects.link(low)
    bm = bmesh.new(); bm.from_mesh(low.data); seen = set()                              # crumbs a cut left behind
    for start in bm.verts:
        if start in seen: continue
        group, todo = [], [start]; seen.add(start)
        while todo:
            x = todo.pop(); group.append(x)
            for e in x.link_edges:
                y = e.other_vert(x)
                if y not in seen: seen.add(y); todo.append(y)
        if len(group) < 60: bmesh.ops.delete(bm, geom=group, context='VERTS')
    bm.to_mesh(low.data); bm.free()
    mod = low.modifiers.new("less", 'DECIMATE'); mod.ratio = min(1, tris / (len(low.data.polygons) * 2)); mod.use_collapse_triangulate = True
    bpy.context.view_layer.objects.active = low; bpy.ops.object.select_all(action='DESELECT'); low.select_set(True); bpy.ops.object.modifier_apply(modifier="less")
    v = np.empty(len(low.data.vertices) * 3, F); low.data.vertices.foreach_get("co", v); v = v.reshape(-1, 3)
    which = np.argmin([s(v) if m is not None else np.full(len(v), 1e9) for s, m, _ in parts], 0); groups = {}
    for i, (p, k) in enumerate(zip(v.tolist(), which)):
        bone = parts[k][2]
        for b, w in (bone(*p) if callable(bone) else {bone: 1.0} if bone else weights(like, p)).items():
            (groups.get(b) or groups.setdefault(b, low.vertex_groups.new(name=b))).add([i], w, 'REPLACE')
    tree = BVHTree.FromPolygons([x.co[:] for x in me.vertices], [x.vertices[:] for x in me.polygons])
    off = [tree.find_nearest(x.center)[3] for x in low.data.polygons]; low["off"] = float(np.percentile(off, 99.5))
    b2 = bmesh.new(); b2.from_mesh(me)
    if all(m is not None for _, m, _ in parts) and b2.calc_volume(signed=True) < 0: raise SystemExit("carve: the solid came out inside out")
    b2.free()
    high.hide_render = True; low["bone"], low["weights"], low["high"] = "", "", high.name
    kit._pieces.append(low)
    print(f"carved {len(me.polygons) * 2} triangles down to {len(low.data.polygons)}")
    return low


def weights(like, p):
    """The hero's own weights at the nearest place of its skin."""
    if like is None or not like.skin: raise SystemExit('carve: a part with no bone needs like=sculpt.body(...)')
    tree, v, t, groups = like.skin; at, _, i, _ = tree.find_nearest(p); tri = t[i]
    d = np.array([1 / (np.linalg.norm(v[k] - arr(at)) + 1e-3) for k in tri]); d /= d.sum(); out = {}
    for k, w in zip(tri, d):
        for b, x in groups[k].items(): out[b] = out.get(b, 0) + float(w) * x
    return dict(sorted(out.items(), key=lambda x: -x[1])[:4])
