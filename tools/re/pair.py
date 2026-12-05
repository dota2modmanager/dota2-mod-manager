"""pair.py <out.png> <id>...: the game's item page (ref/item_<id>.png, its 3D panel) beside our preview
(ref/our_<id>.png), both 600 px tall, one row per id."""
import sys
from PIL import Image, ImageDraw
H = 600
rows = []
for i in sys.argv[2:]:
    g = Image.open(f'ref/item_{i}.png').convert('RGB').crop((180, 100, 1083, 978))
    g = g.resize((round(g.width * H / g.height), H))
    try:
        o = Image.open(f'ref/our_{i}.png').convert('RGB')
        o = o.resize((round(o.width * H / o.height), H))
    except FileNotFoundError:
        o = Image.new('RGB', (350, H), (60, 0, 0))
    r = Image.new('RGB', (g.width + o.width + 8, H), (255, 255, 255))
    r.paste(g, (0, 0)); r.paste(o, (g.width + 8, 0))
    ImageDraw.Draw(r).text((6, 6), i, fill=(255, 255, 0))
    rows.append(r)
W = max(r.width for r in rows)
out = Image.new('RGB', (W, H * len(rows) + 8 * (len(rows) - 1)), (255, 255, 255))
for k, r in enumerate(rows):
    out.paste(r, (0, k * (H + 8)))
out.save(sys.argv[1])
