"""cmp.py <game_loadout.png> <ours.png>... : MAE over rows 120:640 and luminance percentiles of the hero box."""
import sys
import numpy as np
from PIL import Image
def crop_game(p):
    im = Image.open(p).convert('RGB'); w, h = im.size
    cw = round(h * 420 / 726); x = (w - cw) // 2
    return np.asarray(im.crop((x, 0, x + cw, h)).resize((420, 726), Image.LANCZOS), float)
def ours(p):
    im = Image.open(p).convert('RGB')
    return np.asarray(im.resize((420, 726), Image.LANCZOS) if im.size != (420, 726) else im, float)
def lum(a): return (a * [0.2126, 0.7152, 0.0722]).sum(2)
g = crop_game(sys.argv[1]); gl = lum(g[160:600, 110:310])
print('game', ' '.join(f'{v:.0f}' for v in np.percentile(gl, [25, 50, 75, 95])))
for p in sys.argv[2:]:
    o = ours(p); ol = lum(o[160:600, 110:310])
    print(f'{abs(o - g)[120:640].mean():5.1f}', ' '.join(f'{v:.0f}' for v in np.percentile(ol, [25, 50, 75, 95])), p.split('/')[-1])
