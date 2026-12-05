# Compose a hero's backdrop several ways (as renderer/catalog/preview3d/backdrop.ts does) and score each
# against the game's screenshot on empty background boxes.
import numpy as np
from PIL import Image, ImageFilter
HEROES = {  # top, bottom, painting, wash, alpha
 'crystal_maiden': ('#182942', '#0a0f12', 'loadout_bg_ice_003_jpg', '#0029FF', 0.4),
 'tidehunter': ('#163b39', '#06120d', 'loadout_bg_water_002_jpg', '#00E0FF', 0.4),
 'marci': ('#201f31', '#0d0e13', 'loadout_bg_field_003_jpg', '#FF0000', 0.4),
}
BOXES = [(1150, 110, 1350, 200), (450, 660, 620, 860), (1150, 700, 1350, 860), (700, 110, 850, 200)]
hx = lambda h: np.array([int(h[i:i+2], 16) for i in (1, 3, 5)], float)
lin = lambda v: np.where(v / 255 <= 0.04045, v / 255 / 12.92, ((v / 255 + 0.055) / 1.055) ** 2.4)
srgb = lambda c: 255 * np.where(c <= 0.0031308, c * 12.92, 1.055 * np.clip(c, 0, None) ** (1 / 2.4) - 0.055)
def sat(c, s, linear=True):
    l = (c * [0.2126, 0.7152, 0.0722]).sum(-1, keepdims=True)
    return np.clip(l + (c - l) * s, 0, None)
def compose(h, order='sat_wash', wash_mode='lerp', space='linear'):
    top, bot, pic, wash, wa = HEROES[h]
    W, H = 960, 540
    p = Image.open(f'jail/ud/preview-backdrops/{pic}.webp').convert('RGB').resize((W, H)).filter(ImageFilter.GaussianBlur(3))
    P = np.asarray(p, float)
    fy = np.linspace(0, 1, H)[:, None, None]; fx = np.linspace(0, 1, W)[None, :, None]
    T, B = lin(hx(top)), lin(hx(bot)); G = T + (B - T) * fy
    Pl = lin(P); Wl = lin(hx(wash))
    def do_wash(x): return x + (Wl - x) * wa if wash_mode == 'lerp' else x * (1 + (Wl - 1) * wa)
    if order == 'sat_wash': Pl = do_wash(sat(Pl, 0.4))
    else: Pl = sat(do_wash(Pl), 0.4)
    m = np.clip(1 - np.hypot((fx - 0.5) / 0.75, fy / 0.8), 0, 1)
    C = G + (Pl - G) * 0.3 * m
    C = sat(C, 1.3)
    e = np.clip((np.hypot((fx - 0.5) / 0.8, (fy - 0.5)) - 0.2) / 0.8, 0, 1)
    C = C * (1 - e)
    return srgb(C)
def score(h, img):
    g = np.asarray(Image.open(f'ref/{h}_loadout.png').convert('RGB'), float)
    err = []
    for x0, y0, x1, y1 in BOXES:
        a = g[y0:y1, x0:x1].reshape(-1, 3).mean(0); b = img[y0//2:y1//2, x0//2:x1//2].reshape(-1, 3).mean(0)
        err.append(np.abs(a - b).mean())
    return np.mean(err), [tuple(int(v) for v in g[y0:y1, x0:x1].reshape(-1,3).mean(0)) for x0,y0,x1,y1 in BOXES[:1]], [tuple(int(v) for v in img[y0//2:y1//2, x0//2:x1//2].reshape(-1,3).mean(0)) for x0,y0,x1,y1 in BOXES[:1]]
for order in ('sat_wash', 'wash_sat'):
    for mode in ('lerp', 'mul'):
        r = {h: score(h, compose(h, order, mode)) for h in HEROES}
        print(order, mode, round(np.mean([v[0] for v in r.values()]), 1), {h: (round(v[0], 1), v[1], v[2]) for h, v in r.items()})
