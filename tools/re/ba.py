"""ba.py <out.png> <id>...: the game's item page, our preview before (ref/v1/our_<id>.png) and now, one row per id."""
import sys
from PIL import Image, ImageDraw
H = 500
rows = []
for i in sys.argv[2:]:
    ims = [Image.open(f'ref/item_{i}.png').convert('RGB').crop((180, 100, 1083, 978))]
    for p in (f'ref/v1/our_{i}.png', f'ref/our_{i}.png'):
        try: ims.append(Image.open(p).convert('RGB'))
        except FileNotFoundError: ims.append(Image.new('RGB', (300, H), (60, 0, 0)))
    ims = [m.resize((round(m.width * H / m.height), H)) for m in ims]
    r = Image.new('RGB', (sum(m.width for m in ims) + 16, H), (255, 255, 255))
    x = 0
    for m in ims: r.paste(m, (x, 0)); x += m.width + 8
    ImageDraw.Draw(r).text((6, 6), i, fill=(255, 255, 0))
    rows.append(r)
W = max(r.width for r in rows)
out = Image.new('RGB', (W, H * len(rows) + 8 * (len(rows) - 1)), (255, 255, 255))
for k, r in enumerate(rows): out.paste(r, (0, k * (H + 8)))
out = out.resize((out.width * 2 // 5, out.height * 2 // 5))
out.save(sys.argv[1])
