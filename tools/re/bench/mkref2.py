# mkref.py: game reference frames out of the RenderDoc captures, at the capture's own settings and
# without the fog of war: deferred_post_process.vfx minus its fog-of-war grey and noise:
#   x = max(scene, 0) + bloom; x = mix(x, fog colour, min(saturate(distance * 0.000308 - 0.3846)^2, 1)); tonemap(x)
# Writes rdref/spot-<name>.png (1920x1080), the layout err.py crops.
import os
import numpy as np
from PIL import Image

lin = lambda s: np.where(s <= 0.04045, s / 12.92, ((s + 0.055) / 1.055) ** 2.4)
srgb = lambda x: np.where(x <= 0.0031308, x * 12.92, 1.055 * np.clip(x, 0, None) ** (1 / 2.4) - 0.055)
FOG = {'rune': [0.584079, 0.254152, 0.201556], 'mid': [0.371238, 0.630757, 0.672443],
       'base': [0.610496, 0.242281, 0.184475], 'river': [0.304987, 0.814847, 0.930111]}
NOFOG = os.environ.get('NOFOG')
os.makedirs('rdref2', exist_ok=True)
LATE = {'rune': (8921, 12306), 'mid': (8082, 11543), 'base': (4659, 6484), 'river': (7543, 9676)}
for cap, name in [('rune', 'rune_dire'), ('mid', 'mid'), ('base', 'dire_base'), ('river', 'river_bot')]:
    s = np.frombuffer(open(f'rd/ref/{cap}_1920x1080_0_2.bin', 'rb').read(), np.float16).reshape(1080, 1920, 4).astype(np.float32)[..., :3]
    b = np.frombuffer(open(f'rd/ref/{cap}_480x270_12_2.bin', 'rb').read(), np.uint8).reshape(270, 480, 4)[..., :3]
    b = np.asarray(Image.fromarray(b).resize((1920, 1080), Image.BILINEAR)).astype(np.float32) / 255
    x = np.maximum(s, 0) + lin(b)
    if not NOFOG:
        dep = (np.frombuffer(open(f'rd/ref/{cap}_depth.bin', 'rb').read(), np.uint32).reshape(1080, 1920) & 0xFFFFFF) / 16777215.0
        z = np.abs(17500 / (2493 * dep - 2500))
        xs = ((np.arange(1920) + 0.5) / 960 - 1) / 0.865815
        ys = (1 - (np.arange(1080) + 0.5) / 540) / 1.539226
        ray = np.sqrt(1 + xs[None, :] ** 2 + ys[:, None] ** 2)
        f = np.minimum(np.clip(z * ray * 0.000308 - 0.384615, 0, 1) ** 2, 1)[..., None]
        x = x + f * (np.array(FOG[cap], np.float32) - x)
    t = 0.6 * x * (9.48 * x + 2.12) / (0.6 * x * (0.72 * x + 5.92) + 1.9)
    # what the game draws over its post pass (glows, light rays, smoke): added as it adds it, in linear
    p0, p1 = (np.frombuffer(open(f'rd/ref/{cap}_post{e}.bin', 'rb').read(), np.uint8).reshape(1080, 1920, 4)[..., :3] / 255.0 for e in LATE[cap])
    t = np.clip(t, 0, 1) + lin(p1) - lin(p0)
    out = np.clip(srgb(np.clip(t, 0, 1)), 0, 1)
    Image.fromarray((out * 255 + 0.5).astype(np.uint8)).save(f'rdref2/spot-{name}.png')
    print(name, 'mean', round(float(out.mean() * 255), 2), 'fog max', 0 if NOFOG else round(float(f.max()), 3))
