# compare.py <out dir>: per setting and spot, what the game changes against what the preview changes.
# game shots <out>/shots/step-<name>-<spot>.png (1920x1080, HUD masked), ours <out>/ours/step-<name>-<spot>.png
# (window 1600x1000, the map at (146,104,1058,958) = the game's middle 1153 columns).
import sys, os, json
import numpy as np
from PIL import Image
out = sys.argv[1]
SPOTS = ['rune_dire', 'mid', 'dire_base', 'river_bot']
GX = (1920 - 1153) // 2
# the part of the game's frame free of HUD, in the 1153x1080 crop
Y0, Y1, X0, X1 = 45, 860, 0, 1330 - GX
def game(name, spot):
    p = f'{out}/shots/step-{name}-{spot}.png'
    if not os.path.exists(p): return None
    a = np.asarray(Image.open(p).convert('RGB').crop((GX, 0, GX + 1153, 1080)), np.float32)
    return a[Y0:Y1, X0:X1]
def ours(name, spot):
    p = f'{out}/ours/step-{name}-{spot}.png'
    if not os.path.exists(p): return None
    a = np.asarray(Image.open(p).convert('RGB').crop((146, 104, 1058, 958)).resize((1153, 1080)), np.float32)
    return a[Y0:Y1, X0:X1]
def blocks(d, n=24):
    h, w = d.shape[:2]; d = d[:h // n * n, :w // n * n]
    return d.reshape(h // n, n, w // n, n, 3).mean((1, 3))
steps = [s['name'] for s in json.load(open(f'{out}/steps.json'))]
rows = []
noise = {}
for spot in SPOTS:
    gb, gb2, ob, ob2 = game('base', spot), game('base2', spot), ours('base', spot), ours('base2', spot)
    noise[spot] = (float(np.abs(blocks(gb2 - gb)).mean()) if gb is not None and gb2 is not None else 0.0,
                   float(np.abs(blocks(ob2 - ob)).mean()) if ob is not None and ob2 is not None else 0.0)
for name in steps:
    if name in ('base', 'base2'): continue
    for spot in SPOTS:
        g, gb, o, ob = game(name, spot), game('base', spot), ours(name, spot), ours('base', spot)
        if g is None or o is None or gb is None or ob is None: continue
        gd, od = blocks(g - gb), blocks(o - ob)
        G, O = float(np.abs(gd).mean()), float(np.abs(od).mean())
        ng, no = noise[spot]
        sig_g, sig_o = G > max(1.0, 2 * ng), O > max(1.0, 2 * no)
        c = float(np.corrcoef(gd.ravel(), od.ravel())[0, 1]) if sig_g and sig_o else float('nan')
        if not sig_g and not sig_o: v = 'ok (no change)'
        elif sig_g and not sig_o: v = 'MISSING'
        elif sig_o and not sig_g: v = 'EXTRA'
        else: v = 'ok' if c > 0.5 and 0.5 < O / G < 2 else 'MISMATCH'
        rows.append((name, spot, G, O, ng, no, c, v))
print(f"{'setting':42} {'spot':10} {'game':>6} {'ours':>6} {'noiseG':>6} {'noiseO':>6} {'corr':>5}  verdict")
for r in rows:
    print(f"{r[0]:42} {r[1]:10} {r[2]:6.2f} {r[3]:6.2f} {r[4]:6.2f} {r[5]:6.2f} {r[6]:5.2f}  {r[7]}")
json.dump([dict(zip(['setting', 'spot', 'game', 'ours', 'noise_game', 'noise_ours', 'corr', 'verdict'], r)) for r in rows], open(f'{out}/verdict.json', 'w'), indent=1)
