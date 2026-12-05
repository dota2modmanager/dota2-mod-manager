# nofow.py <hdr dir> [fog r,g,b] [fog start,end,exp,max]: the game's frame without the fog of war, from what
# rd_hdr.py saved at the post pass (Dota's 417f62de...: fog of war, distance fog, tonemap in one Draw):
# t2.dds the scene's HDR colour, t1.dds its depth. Writes nofow.png beside them. The camera's constants
# (17500, 2493, -2500 for depth; tan 1.155 x 0.75 for the view) are the bench's 1920x1080 at fov 70;
# read them from the pass's cb0[29] and the projection if another camera took the frame.
import sys, numpy as np, cv2
d = sys.argv[1]
fc = np.array([float(x) for x in (sys.argv[2] if len(sys.argv) > 2 else '0.2705,1,0.63076').split(',')])
fs, fe, fx, fm = [float(x) for x in (sys.argv[3] if len(sys.argv) > 3 else '1250,3500,2,1').split(',')]
c = np.frombuffer(open(f'{d}/t2.dds', 'rb').read()[148:], dtype=np.float16).reshape(1080, 1920, 4)[:, :, :3].astype(np.float64)
raw = np.frombuffer(open(f'{d}/t1.dds', 'rb').read()[148:], dtype=np.uint32).reshape(1080, 1920)
w = 17500 / (2493 * (raw & 0xffffff) / 16777215.0 - 2500)
ys, xs = np.mgrid[0:1080, 0:1920]
dist = np.abs(w) * np.sqrt(1 + (((xs + 0.5) / 960 - 1) * 1.155) ** 2 + ((1 - (ys + 0.5) / 540) * 0.75) ** 2)
fog = np.minimum(np.clip((dist - fs) / (fe - fs), 0, 1) ** fx, fm)[..., None]
c = c + (fc - c) * fog
r2 = np.maximum(c, 0) * 0.6
t = (9.48 * np.maximum(c, 0) + 2.12) * r2 / (r2 * (0.72 * np.maximum(c, 0) + 5.92) + 1.9)
t = np.clip(t, 0, 1)
s = np.where(t <= 0.0031308, t * 12.92, 1.055 * t ** (1 / 2.4) - 0.055) * 255
cv2.imwrite(f'{d}/nofow.png', s[:, :, ::-1].clip(0, 255).astype(np.uint8))
print('wrote', f'{d}/nofow.png')
