# Centre of the highlighted hero tile on Dota's hero grid (teal border, after typing a name).
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert('RGB'); W, H = im.size; px = im.load()
xs, ys = [], []
for y in range(150, 880, 2):
    for x in range(250, 1680, 2):
        r, g, b = px[x, y]
        if g > 105 and abs(g - b) < 12 and r < 40 and g - r > 80: xs.append(x); ys.append(y)
if len(xs) < 40: print('none'); sys.exit(1)
xs.sort(); ys.sort(); m = len(xs) // 2
print(xs[m], ys[m])
