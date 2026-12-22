"""Entities of a map near a game point, from a text dump of its entity lump.

  python tools/live/ents.py <dump.txt> <game_x> <game_y> [radius=300]

Make the dump with ValveResourceFormat's CLI (Source2Viewer-CLI):
  Source2Viewer-CLI -i "<game>/dota/maps/dota.vpk" -f maps/dota/entities/default_ents.vents_c -o ents
  Source2Viewer-CLI -i ents/maps/dota/entities/default_ents.vents_c -a > ents.txt
Prints each entity's class, origin (game units), model and particle effect."""
import math, re, sys

if len(sys.argv) < 4:
    sys.exit(__doc__)
dump, x0, y0 = sys.argv[1], float(sys.argv[2]), float(sys.argv[3])
radius = float(sys.argv[4]) if len(sys.argv) > 4 else 300.0
text = open(dump, encoding="utf-8", errors="replace").read()
for block in text.split("keyValues3Data =")[1:]:
    cls = re.search(r'\bclassname = "([^"]+)"', block)
    at = re.search(r'\n\s*origin = \[ ([-\d.]+), ([-\d.]+), ([-\d.]+) \]', block)
    if not cls or not at:
        continue
    x, y, z = map(float, at.groups())
    if math.hypot(x - x0, y - y0) > radius:
        continue
    model = re.search(r'\bmodel = resource_name:"([^"]*)"', block) or re.search(r'\bmodel = "([^"]*)"', block)
    effect = re.search(r'effect_name = (?:resource_name:)?"([^"]*)"', block)
    print(cls.group(1), round(x), round(y), round(z), model.group(1) if model else "", effect.group(1) if effect else "")
