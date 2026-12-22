"""Contact sheet: many screenshots -> one downscaled PNG with captions.
Reading one sheet instead of N images keeps the conversation context small.

  python tools/live/sheet.py out.png a.png b.png c.png [--cols 4] [--w 480]

Each tile is scaled to width --w (default 480) and captioned with its file name."""
import sys, os
from PIL import Image, ImageDraw

args = sys.argv[1:]
def opt(name, default):
    if name in args:
        i = args.index(name); v = args[i + 1]; del args[i:i + 2]; return int(v)
    return default
cols, w = opt('--cols', 4), opt('--w', 480)
if len(args) < 2:
    sys.exit('usage: sheet.py out.png img... [--cols N] [--w PX]')
out, files = args[0], args[1:]
tiles = []
for f in files:
    im = Image.open(f).convert('RGB')
    im = im.resize((w, max(1, round(im.height * w / im.width))))
    cap = Image.new('RGB', (w, im.height + 18), (20, 20, 20))
    cap.paste(im, (0, 18))
    ImageDraw.Draw(cap).text((4, 3), os.path.basename(f)[:70], fill=(230, 230, 230))
    tiles.append(cap)
cols = min(cols, len(tiles))
rows = (len(tiles) + cols - 1) // cols
rh = [max(t.height for t in tiles[r * cols:(r + 1) * cols]) for r in range(rows)]
sheet = Image.new('RGB', (cols * w + (cols - 1) * 4, sum(rh) + (rows - 1) * 4), (0, 0, 0))
y = 0
for r in range(rows):
    for c, t in enumerate(tiles[r * cols:(r + 1) * cols]):
        sheet.paste(t, (c * (w + 4), y))
    y += rh[r] + 4
sheet.save(out)
print(f'{out}: {len(tiles)} tiles, {sheet.width}x{sheet.height}')
