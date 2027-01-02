"""The skeleton's pictures out of its own models: ability icons and the hero's portraits.
    python reaper_icons.py <folder with the glbs> <out folder> [blender]
    modkit pictures skywrath_mage --from <out folder> --addon reaper --out work/mod"""
import os, shutil, subprocess, sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
glbs, out = sys.argv[1:3]
blender = sys.argv[3] if len(sys.argv) > 3 else shutil.which("blender")
shots = os.path.join(out, "shots")
os.makedirs(shots, exist_ok=True)
SHOTS = {       # name: models, how the camera stands
    "skull": (f"{glbs}/head.glb", "--turn 24 --tilt 2 --size 256x256 --share 0.35,1 --fill 1.1"),
    "scythe": (f"{glbs}/staff.glb", "--turn 0 --tilt 89 --roll -50 --size 256x256 --fill 1.2"),
    "wings": (f"{glbs}/wings.glb", "--turn 0 --tilt 8 --size 256x256 --fill 1.25"),
    "armour": (f"{glbs}/shoulders.glb", "--turn 15 --tilt 5 --size 256x256 --fill 0.98"),
    "bust": (",".join(f"{glbs}/{n}.glb" for n in ("body", "head", "shoulders")), "--turn 20 --tilt 2 --size 284x376 --share 0.72,1 --fill 1.45"),
}
runs = [subprocess.Popen([blender, "-b", "--factory-startup", "--python", f"{HERE}/../scripts/icon.py", "--", models,
                          f"{shots}/{name}.png", "--plate", "no", *how.split()], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for name, (models, how) in SHOTS.items()]
if any([r.wait() for r in runs]): sys.exit("Blender could not draw one of the pictures")
shot = {n: Image.open(f"{shots}/{n}.png").convert("RGBA") for n in SHOTS}
dice = np.random.default_rng(5)


def smoke(size, step):
    """Soft noise, drawn upwards like a flame."""
    x = sum(np.asarray(Image.fromarray(dice.random((max(2, size // s), max(2, size // s * 2))).astype("f"))
                       .resize((size, size), Image.BICUBIC)) * s for s in (step, step // 2, step // 4))
    return (x - x.min()) / (x.max() - x.min())


def ground(w, h, color, fire=1.0):
    """Dark, with cold fire rising behind the middle."""
    y, x = np.mgrid[-1:1:h * 1j, -1:1:w * 1j]
    n = np.asarray(Image.fromarray(smoke(256, 64).astype("f")).resize((w, h)))
    heat = np.clip(1.25 - np.hypot(x * 1.05, y * 0.9) + (n - 0.5) * 1.5, 0, 1.4) ** 1.7 * fire
    c = np.array(color, "f")
    px = np.array([6, 8, 16], "f") + heat[..., None] * c + np.clip(heat - 0.75, 0, 1)[..., None] * 190
    return Image.fromarray(np.uint8(np.clip(px, 0, 255))).convert("RGBA")


def lit(im, gain):
    a = np.asarray(im, "f").copy()
    a[..., :3] = np.clip((a[..., :3] / 255) ** 0.9 * 255 * gain, 0, 255)
    return Image.fromarray(np.uint8(a))


def put(back, thing, at=(0, 0), rim=(120, 215, 255)):
    """The thing with light round its edge."""
    layer = Image.new("RGBA", back.size); layer.paste(thing, at)
    edge = layer.getchannel("A").filter(ImageFilter.GaussianBlur(back.width / 32)).point(lambda v: int(v * 0.8))
    back.paste(Image.new("RGBA", back.size, (*rim, 255)), (0, 0), edge)
    back.alpha_composite(layer)
    return back


def icon(name, im):
    w = im.width
    d = ImageDraw.Draw(im); d.rectangle([0, 0, w - 1, w - 1], outline=(0, 0, 0, 255), width=w // 64)
    im = im.resize((128, 128), Image.LANCZOS)
    for tail in ("", "_alt1", "_alt2"):
        im.save(f"{spells}/skywrath_mage_{name}{tail}.png")


spells, heroes = (f"{out}/panorama/images/{d}" for d in ("spellicons", "heroes"))
for d in (spells, heroes + "/icons", heroes + "/selection"): os.makedirs(d, exist_ok=True)
BLUE, VIOLET, GREEN = (50, 130, 235), (140, 60, 235), (40, 200, 150)
icon("arcane_bolt", put(ground(256, 256, BLUE, 1.2), lit(shot["skull"], 1.1)))
icon("concussive_shot", put(ground(256, 256, VIOLET, 1.1), lit(shot["wings"], 1.3), rim=(200, 150, 255)))
icon("mystic_flare", put(ground(256, 256, BLUE, 0.9), lit(shot["scythe"], 1.25)))
icon("shield_of_the_scion", put(ground(256, 256, GREEN, 0.9), lit(shot["armour"], 1.3), rim=(120, 255, 210)))

seal = Image.new("L", (512, 512)); d = ImageDraw.Draw(seal)        # the seal: a ring of runes about a skull
for r, k in ((236, 10), (172, 7)): d.ellipse([256 - r, 256 - r, 256 + r, 256 + r], outline=255, width=k)
for i in range(12):
    a = i * np.pi / 6; c, s = np.cos(a), np.sin(a)
    spot = lambda u, v: (256 + c * (204 + u) - s * v, 256 + s * (204 + u) + c * v)
    for p, q in [((-20, 0), (20, 0))] + [(((-20, 10), (0, 0)), ((20, 12), (4, -2)), ((0, -14), (12, 10)))[(i + j) % 3] for j in range(2)]:
        d.line([spot(*p), spot(*q)], fill=255, width=8)
seal = seal.resize((256, 256), Image.LANCZOS)
back = ground(256, 256, VIOLET, 0.7)
for blur, c in ((9, (150, 70, 255)), (3, (190, 130, 255)), (0, (240, 225, 255))):
    back.paste(Image.new("RGBA", (256, 256), (*c, 255)), (0, 0), seal.filter(ImageFilter.GaussianBlur(blur)))
small = lit(shot["skull"], 1.1).resize((150, 150), Image.LANCZOS)
icon("ancient_seal", put(back, small, (53, 50), rim=(190, 130, 255)))

tall = put(ground(284, 376, BLUE, 0.55), lit(shot["bust"], 1.15))
tall.resize((142, 188), Image.LANCZOS).save(f"{heroes}/selection/npc_dota_hero_skywrath_mage.png")
wide = tall.crop((0, 60, 284, 220)).resize((128, 72), Image.LANCZOS); wide.save(f"{heroes}/npc_dota_hero_skywrath_mage.png")
face = shot["skull"].resize((32, 32), Image.LANCZOS); lit(face, 1.25).save(f"{heroes}/icons/npc_dota_hero_skywrath_mage.png")
