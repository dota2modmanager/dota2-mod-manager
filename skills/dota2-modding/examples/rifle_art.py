# the rifle's picture, drawn from nothing: gold ground, a knotwork border, a dragon breathing fire forward
import math, os, random
from PIL import Image, ImageDraw, ImageFilter, ImageChops
import numpy as np
random.seed(5); W, H = 2048, 512; S = 2; w, h = W * S, H * S
X0, X1, Z0, Z1 = -64, 64, -30, 2          # game units the picture covers
px = lambda x, z: ((x - X0) / (X1 - X0) * w, (Z1 - z) / (Z1 - Z0) * h)
u = w / (X1 - X0)
yy, xx = np.mgrid[0:h, 0:w]; t = xx / w
def mix(a, b, k): return np.array(a)[None, None] * (1 - k[..., None]) + np.array(b)[None, None] * k[..., None]
k1 = np.clip((t - .25) / .45, 0, 1); k2 = np.clip((t - .72) / .25, 0, 1)
bg = mix((196, 160, 28), (232, 150, 20), k1) * (1 - k2[..., None]) + np.array((196, 44, 10)) * k2[..., None]
rng = np.random.default_rng(3); n = Image.fromarray((rng.random((18, 72)) * 255).astype('uint8')).resize((w, h), Image.BICUBIC)
bg = bg * (.68 + .5 * np.array(n)[..., None] / 255); im = Image.fromarray(np.clip(bg, 0, 255).astype('uint8')); d = ImageDraw.Draw(im)
# small scales over the ground
for r in range(0, int(h / (1.5 * u)) + 1):
    for c in range(int(w / (2.2 * u)) + 1):
        x, y = (c + (r % 2) / 2) * 2.2 * u, r * 1.5 * u; d.arc([x - 1.1 * u, y - 1.2 * u, x + 1.1 * u, y + 1.2 * u], 10, 170, fill=(118, 84, 10), width=max(1, int(.12 * u)))
# knotwork: two strands that pass over each other
def knot(x0, x1, z, amp, step, col):
    for ph in (0, math.pi):
        p = [px(x0 + i * .1, z + amp * math.sin((x0 + i * .1) / step * math.pi + ph)) for i in range(int((x1 - x0) / .1))]
        d.line(p, fill=(60, 34, 4), width=int(1.15 * u), joint='curve'); d.line(p, fill=col, width=int(.6 * u), joint='curve')
knot(-62, 62, -1.2, .9, 3.2, (250, 214, 92)); knot(-62, -36, -25.6, .9, 3.2, (238, 196, 60))
# fire, back to front, in front of the jaws
def flame(x, z, l, a, col):
    p = []
    for i in range(13):
        s = i / 12; ww = l * .16 * math.sin(math.pi * s ** .7) ; q = math.sin(s * 5 + x) * l * .07
        p.append((s, ww + q, -ww + q))
    ca, sa = math.cos(a), math.sin(a); at = lambda s, o: px(x + s * l * ca - o * sa, z + s * l * sa + o * ca)
    d.polygon([at(s, o) for s, o, _ in p] + [at(s, o) for s, _, o in reversed(p)], fill=col)
for col, m, n_ in (((120, 16, 4), 1.25, 34), ((226, 66, 8), 1.0, 40), ((255, 150, 20), .7, 36), ((255, 232, 120), .4, 26)):
    for i in range(n_):
        x = 24 + 34 * (i / n_) ** .9 + random.uniform(-1, 1); flame(x, -8 + random.uniform(-5, 5) * (.5 + (x - 20) / 50), random.uniform(7, 12) * m, random.uniform(-.35, .35), col)
# the dragon: a body winding from the butt to the front, thick in the middle
def spine(s):  # s 0..1 tail to head
    x = -60 + 82 * s; return x, -12.5 + 6.4 * math.sin(s * 11.0 + .6) * (1 - .45 * s)
N = 420; pts = [spine(i / N) for i in range(N + 1)]; rad = [.5 + 3.0 * math.sin(math.pi * min(1, (i / N) * .82 + .03)) ** .9 for i in range(N + 1)]
def normal(i): a, b = pts[max(i - 1, 0)], pts[min(i + 1, N)]; l = math.hypot(b[0] - a[0], b[1] - a[1]); return -(b[1] - a[1]) / l, (b[0] - a[0]) / l
def band(k0, k1, col):
    A = [px(p[0] + normal(i)[0] * rad[i] * k0, p[1] + normal(i)[1] * rad[i] * k0) for i, p in enumerate(pts)]; B = [px(p[0] + normal(i)[0] * rad[i] * k1, p[1] + normal(i)[1] * rad[i] * k1) for i, p in enumerate(pts)]
    for i in range(N): d.polygon([A[i], A[i + 1], B[i + 1], B[i]], fill=col)
def wing(i, l, up, tilt):
    x, z = pts[i]; tips = [(x - l * math.cos(a) * 1.15, z + up * l * math.sin(a)) for a in (tilt + .25, tilt + .62, tilt + .98, tilt + 1.35)]; root = (x + 4, z)
    for grow, col in ((.55, (38, 18, 2)), (0, (172, 60, 10))):
        o = [root]
        for a, b in zip(tips, tips[1:] + [(x - 2, z)]):
            o += [a, ((a[0] + b[0]) / 2 * .62 + root[0] * .38, (a[1] + b[1]) / 2 * .62 + root[1] * .38)]
        cx, cz = sum(p[0] for p in o) / len(o), sum(p[1] for p in o) / len(o)
        d.polygon([px(p[0] + (p[0] - cx) * grow * .12, p[1] + (p[1] - cz) * grow * .16) for p in o], fill=col)
    for a in tips: d.line([px(*root), px(*a)], fill=(38, 18, 2), width=int(.55 * u)); d.line([px(*root), px(*a)], fill=(255, 196, 64), width=int(.25 * u))
wing(int(N * .60), 15, 1, .1); wing(int(N * .42), 10, -1, .15)
band(-1.28, 1.28, (36, 18, 2)); band(-1, 1, (214, 120, 14)); band(-1, -.35, (250, 220, 120)); band(.45, 1, (150, 62, 8))
for i in range(4, N - 4, 4):                          # the body's own scales, belly plates, back spikes
    x, z = pts[i]; nx, nz = normal(i); r = rad[i]
    for o in (-.1, .35, .78):
        q = px(x + nx * r * o, z + nz * r * o); e = r * .27 * u; d.arc([q[0] - e, q[1] - e, q[0] + e, q[1] + e], 200, 20, fill=(84, 32, 2), width=max(1, int(.14 * u)))
    d.line([px(x - nx * r, z - nz * r), px(x - nx * r * .4, z - nz * r * .4)], fill=(150, 96, 20), width=max(1, int(.12 * u)))
    if i % 12 == 4: d.polygon([px(x + nx * r * 1.0 - .8, z + nz * r), px(x + nx * r * 1.0 + .7, z + nz * r), px(x + nx * r * 2.0 - 1.1, z + nz * r * 2.0)], fill=(60, 22, 2))
hx, hz = pts[-1]                                       # the head, jaws open towards the fire
def poly(o, col, g=0): d.polygon([px(hx + a + (a - 3) * g, hz + b + b * g) for a, b in o], fill=col)
up = [(-3, 3.2), (-1, 4.6), (2, 4.2), (5, 3.0), (9.5, 2.6), (10.4, 1.4), (8.5, .8), (3, .4), (-1, -.4)]; lo = [(-3, -3), (0, -3.6), (4, -4.2), (8.4, -4.4), (8.8, -3.5), (4, -2.4), (-1, -.4), (-3, 1)]
for o in (up, lo): poly(o, (36, 18, 2), .12)
poly(up, (226, 130, 18)); poly(lo, (196, 96, 12)); poly([(-1, 3.9), (2, 3.7), (6, 2.5), (3, 2.4)], (255, 214, 110))
for a in (3.4, 5, 6.6, 8.2): poly([(a, .8), (a + 1, .8), (a + .5, -.9)], (255, 250, 226)); poly([(a - .4, -2.9 - (a - 3) * .18), (a + .5, -3.1 - (a - 3) * .18), (a, -1.7)], (255, 250, 226))
for b in (0, 1.5): poly([(-1.5 - b, 3.4 - b), (.5 - b, 4.0 - b), (-7 - b, 7.2 - b * 2.2)], (36, 18, 2)); poly([(-1.3 - b, 3.5 - b), (0 - b, 3.9 - b), (-6.2 - b, 6.8 - b * 2.2)], (252, 226, 150))
e = px(hx + 2.4, hz + 2.6); d.ellipse([e[0] - .75 * u, e[1] - .6 * u, e[0] + .75 * u, e[1] + .6 * u], fill=(30, 6, 0)); d.ellipse([e[0] - .5 * u, e[1] - .4 * u, e[0] + .5 * u, e[1] + .4 * u], fill=(255, 60, 10))
im = im.resize((W, H), Image.LANCZOS); os.makedirs('out', exist_ok=True); im.save('out/rifle_art.png')
