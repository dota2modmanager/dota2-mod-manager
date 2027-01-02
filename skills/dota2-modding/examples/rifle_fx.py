"""The golden dragon rifle's own effects: python rifle_fx.py <src folder>, then modkit make.

The bullet of an attack is a molten bolt with a ribbon of fire and a spill of golden scales where it
lands; Assassinate sends a dragon along the same way. Every layer is written here, nothing is a
recoloured effect of the game."""
import math, os, sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "scripts"))
from fx import FIRE, GLOW, SMOKE, Fx

src = sys.argv[1]
fx = Fx(src, "particles/modkit/rifle")
ART = "materials/modkit/rifle"
HERO = "particles/units/heroes/hero_sniper"
GOLD, AMBER, EMBER, RED = (255, 206, 92), (255, 150, 36), (255, 92, 16), (120, 12, 2)


def art(name, im):
    path = os.path.join(src, *ART.split("/"), name + ".png")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    im.save(path)


def scale_picture():
    """One scale of the dragon, struck in gold."""
    n = 512
    m = Image.new("L", (n, n))
    d = ImageDraw.Draw(m)
    d.polygon([(256, 20), (430, 190), (396, 360), (256, 492), (116, 360), (82, 190)], fill=255)
    m = m.filter(ImageFilter.GaussianBlur(10)).point(lambda v: min(255, max(0, (v - 110) * 12)))
    ramp = Image.linear_gradient("L").resize((n, n)).rotate(28, fillcolor=128)
    im = Image.composite(Image.new("RGB", (n, n), (96, 40, 4)), Image.new("RGB", (n, n), (255, 228, 130)), ramp)
    d = ImageDraw.Draw(im)
    d.polygon([(256, 60), (256, 470), (128, 350), (104, 196)], fill=(226, 158, 42))
    d.polygon([(256, 60), (256, 200), (150, 210)], fill=(255, 244, 190))
    d.line([(256, 50), (256, 480)], fill=(92, 40, 6), width=12)
    out = im.filter(ImageFilter.GaussianBlur(2)).convert("RGBA")
    out.putalpha(m)
    return out.resize((128, 128), Image.LANCZOS)


def sight_picture():
    """The mark over Assassinate's target: a ring of scales, four fangs, a slit eye."""
    n, c = 2048, 1024
    light = Image.new("L", (n, n))
    d = ImageDraw.Draw(light)

    def at(r, a):
        return c + r * math.cos(math.radians(a)), c + r * math.sin(math.radians(a))

    for k in range(28):
        a = k * 360 / 28
        if min(abs((a - q + 180) % 360 - 180) for q in (0, 90, 180, 270)) > 9:
            d.polygon([at(900, a - 5.6), at(962, a), at(900, a + 5.6), at(806, a + 2)], fill=235)
            d.polygon([at(880, a - 3), at(930, a), at(830, a + 1)], fill=90)
    d.ellipse([c - 770, c - 770, c + 770, c + 770], outline=255, width=20)
    for a in (0, 90, 180, 270):
        d.polygon([at(1000, a - 6), at(1000, a + 6), at(560, a + 1.4), at(330, a), at(560, a - 1.4)], fill=255)
    for a in range(0, 360, 10):
        d.line([at(740, a), at(700 if a % 30 else 650, a)], fill=220, width=12)
    eye = Image.new("L", (n, n))
    e = ImageDraw.Draw(eye)
    e.ellipse([c - 560, c - 380, c + 200, c + 380], fill=255)
    other = Image.new("L", (n, n))
    ImageDraw.Draw(other).ellipse([c - 200, c - 380, c + 560, c + 380], fill=255)
    lens = ImageChops.darker(eye, other).rotate(90)
    rim = ImageChops.subtract(lens, lens.filter(ImageFilter.MinFilter(3)).resize((n * 15 // 16,) * 2).crop((-64, -64, n - 64, n - 64)))
    light = ImageChops.lighter(light, rim)
    ImageDraw.Draw(light).polygon([(c, c - 150), (c + 26, c), (c, c + 150), (c - 26, c)], fill=255)
    halo = light.filter(ImageFilter.GaussianBlur(34)).point(lambda v: int(v * 0.75))
    solid = ImageChops.lighter(light, halo)
    im = Image.merge("RGB", [Image.new("L", (n, n), 255), light.point(lambda v: 110 + v * 110 // 255), light.point(lambda v: 20 + v * 110 // 255)])
    im.putalpha(solid)
    return im.resize((512, 512), Image.LANCZOS)


def ring_picture():
    """A wave of fire: hard at the front, torn behind. The game's own ring pictures run to the edge of
    the square and show it once they are this large."""
    import numpy as np
    y, x = np.mgrid[-1:1:256j, -1:1:256j]
    far, turn = np.hypot(x, y), np.arctan2(y, x)
    torn = 0.10 * np.sin(turn * 9 + 1) * np.sin(turn * 5) + 0.05 * np.sin(turn * 23)
    back = np.clip((far - 0.52 - torn) / 0.3, 0, 1) ** 2
    front = np.clip((0.88 - far) / 0.06, 0, 1)
    light = np.uint8(255 * back * front)
    return Image.merge("RGBA", [Image.fromarray(light)] * 4)


art("ring", ring_picture())
art("scale", scale_picture())
art("sight", sight_picture())
SCALE, SIGHT, RING = (f"{ART}/{n}.vtex" for n in ("scale", "sight", "ring"))

# ---- the muzzle: a breath of fire out of the barrel ----
fx.sprites("muzzle_flash", GLOW, count=2, life=(0.1, 0.14), size=(70, 100), from_size=0.5, color=GOLD, bright=3)
fx.sprites("muzzle_fire", FIRE, count=18, life=(0.2, 0.38), size=(11, 18), from_size=0.6, grow=2.2, color=(GOLD, AMBER), fade_to=RED,
           alpha=(0.25, 0.5), drift=(120, -26, -20), drift_to=(560, 26, 34), drag=0.14, bright=4, animate=1.4, frames=10, turn=(0, 360), fade_in=0.05)
fx.sparks("muzzle_sparks", count=(12, 18), life=(0.15, 0.4), size=(1.5, 3), color=(GOLD, AMBER), drift=(200, -90, -60), drift_to=(800, 90, 120),
          gravity=(0, 0, -500), drag=0.06, bright=4)
fx.sprites("muzzle_smoke", SMOKE, count=6, life=(0.5, 0.9), size=(5, 9), grow=3.6, color=((52, 40, 32), (30, 24, 22)), alpha=(0.2, 0.4), add=False,
           drift=(30, -16, 0), drift_to=(170, 16, 40), gravity=(0, 0, 60), drag=0.1, turn=(0, 360), frames=5, fade_in=0.1)
fx.group("muzzle", ["muzzle_flash", "muzzle_fire", "muzzle_sparks", "muzzle_smoke"])

# ---- an attack: the bolt, its ribbon, scales where it lands ----
fx.sprites("bolt_glow", GLOW, at=3, lock=3, still=True, life=2, size=62, color=AMBER, bright=2, fade_out=0)
fx.ribbon("bolt_ribbon", "materials/particle/beam_fire_01.vtex", rate=130, at=3, inside=2, life=(0.34, 0.42), size=(15, 19), grow=0.1, color=GOLD,
          fade_to=RED, bright=3, scroll=300, noise=4, gravity=(0, 0, 40))
fx.sprites("bolt_embers", GLOW, rate=110, at=3, inside=8, life=(0.35, 0.8), size=(2.4, 5), grow=0.1, color=(GOLD, EMBER), speed=(10, 60),
           gravity=(0, 0, 90), noise=5, bright=3)
fx.sprites("hit_flash", GLOW, at=3, count=2, life=0.12, size=(60, 84), from_size=0.4, color=GOLD, bright=2.5)
fx.sprites("hit_fire", FIRE, at=3, count=16, life=(0.35, 0.65), size=(14, 24), from_size=0.5, grow=1.9, inside=8, color=(GOLD, AMBER), fade_to=RED,
           alpha=(0.2, 0.45), speed=(30, 120), gravity=(0, 0, 130), drag=0.12, bright=4, animate=1.1, frames=10, turn=(0, 360), fade_in=0.05)
fx.sprites("hit_scales", SCALE, at=3, count=(9, 13), life=(0.7, 1.1), size=(5, 9), color=((255, 255, 255), (255, 216, 150)), add=False, bright=1.6,
           speed=(70, 210), drift=(-180, -40, 90), drift_to=(-40, 40, 260), gravity=(0, 0, -700), drag=0.03, turn=(0, 360), spin=14, fade_out=0.25)
fx.sparks("hit_sparks", at=3, count=(12, 18), life=(0.2, 0.5), size=(1.5, 2.6), color=(GOLD, AMBER), speed=(160, 420), gravity=(0, 0, -600), drag=0.05, bright=4)
fx.group("hit", ["hit_flash", "hit_fire", "hit_scales", "hit_sparks"])
fx.projectile("attack", ["muzzle", "bolt_glow", "bolt_ribbon", "bolt_embers"], ["hit"], color=(255, 214, 110, 90), size=30)
fx.save_as(f"{HERO}/sniper_base_attack.vpcf", "attack")

# ---- Assassinate: the dragon itself ----
DRAGON = "models/modkit/rifle/dragon.vmdl"
fx.model("dragon", DRAGON, lock=3, size=1.7, life=6, yaw=0, sequence=2, speed_up=14, color=(255, 255, 255), fade_out=0)
fx.ribbon("dragon_fire", "materials/particle/beam_fire_01.vtex", rate=110, at=3, inside=10, life=(0.5, 0.65), size=(26, 34), grow=0.15, color=GOLD,
          fade_to=RED, bright=3, scroll=260, noise=9, gravity=(0, 0, 30))
fx.ribbon("dragon_wake", "materials/particle/beam_plasma_08.vtex", rate=90, at=3, inside=18, life=(0.7, 0.9), size=(10, 14), grow=0.1, color=AMBER,
          fade_to=RED, bright=2.5, scroll=-200, noise=16)
fx.sprites("dragon_flames", FIRE, rate=150, at=3, inside=14, life=(0.35, 0.65), size=(13, 22), from_size=0.5, grow=1.3, color=(GOLD, AMBER), fade_to=RED,
           alpha=(0.16, 0.34), speed=(10, 60), gravity=(0, 0, 150), bright=4, animate=1.1, frames=10, turn=(0, 360), fade_in=0.08, noise=4)
fx.sprites("dragon_scales", SCALE, rate=34, at=3, inside=16, life=(0.7, 1.1), size=(3.5, 6), color=((255, 255, 255), (255, 210, 140)), add=False, bright=1.7,
           speed=(20, 90), gravity=(0, 0, -260), turn=(0, 360), spin=12, fade_out=0.3)
fx.sprites("dragon_embers", GLOW, rate=130, at=3, inside=22, life=(0.5, 1.2), size=(1.8, 4.5), grow=0.1, color=(GOLD, EMBER), speed=(20, 110),
           gravity=(0, 0, 110), noise=7, bright=3)
fx.sprites("dragon_glow", GLOW, at=3, lock=3, still=True, life=6, size=150, color=(255, 128, 30), alpha=0.5, bright=1.4, fade_out=0)

fx.sprites("roar_ring", RING, count=1, life=0.35, size=130, from_size=0.1, bias=0.8, color=AMBER, fade_to=RED, bright=2.5)
fx.sprites("roar_fire", FIRE, count=36, life=(0.3, 0.7), size=(12, 22), from_size=0.5, grow=2, color=(GOLD, AMBER), fade_to=RED, alpha=(0.25, 0.5),
           drift=(160, -70, -40), drift_to=(900, 70, 90), drag=0.13, bright=4, animate=1.1, frames=10, turn=(0, 360), fade_in=0.05)
fx.group("roar", ["muzzle", "roar_ring", "roar_fire"])

fx.sprites("burst_flash", GLOW, at=3, count=3, life=(0.14, 0.24), size=(200, 270), from_size=0.3, color=GOLD, bright=2)
fx.sprites("burst_ring", RING, at=3, count=2, life=(0.35, 0.5), size=(190, 260), from_size=0.1, bias=0.85, color=(GOLD, AMBER), fade_to=RED, bright=2.5, turn=(0, 360))
fx.sprites("burst_fire", FIRE, at=3, count=46, life=(0.45, 1.0), size=(22, 40), from_size=0.4, grow=1.7, inside=20, color=(GOLD, AMBER), fade_to=RED,
           alpha=(0.2, 0.42), speed=(60, 330), gravity=(0, 0, 220), drag=0.13, bright=4, animate=0.9, frames=10, turn=(0, 360), fade_in=0.04)
fx.sprites("burst_scales", SCALE, at=3, count=(34, 42), life=(0.9, 1.6), size=(4, 8.5), color=((255, 255, 255), (255, 210, 140)), add=False, bright=1.7,
           speed=(170, 520), drift=(-120, -60, 120), drift_to=(60, 60, 420), gravity=(0, 0, -780), drag=0.03, turn=(0, 360), spin=16, fade_out=0.25)
fx.sparks("burst_sparks", at=3, count=(36, 46), life=(0.3, 0.8), size=(2, 4), color=(GOLD, AMBER), speed=(300, 900), gravity=(0, 0, -700), drag=0.05, bright=4)
fx.sprites("burst_smoke", SMOKE, at=3, count=14, life=(0.9, 1.7), size=(16, 28), grow=3, color=((48, 34, 28), (26, 20, 18)), alpha=(0.2, 0.4), add=False,
           speed=(40, 190), gravity=(0, 0, 110), drag=0.1, turn=(0, 360), frames=5, fade_in=0.12)
fx.group("burst", ["burst_smoke", "burst_flash", "burst_ring", "burst_fire", "burst_scales", "burst_sparks"])
fx.projectile("assassinate", ["roar", "dragon", "dragon_glow", "dragon_fire", "dragon_wake", "dragon_flames", "dragon_scales", "dragon_embers"], ["burst"],
              color=(255, 200, 90, 60), size=40, length=700)
fx.save_as(f"{HERO}/sniper_assassinate.vpcf", "assassinate")

# ---- the mark over the target: it turns in, holds and breathes ----
TO = {"_class": "C_OP_SetToCP"}
fx.sprites("sight_glow", GLOW, still=True, life=8, size=70, color=(255, 110, 20), alpha=0.35, fade_in=0.05, fade_out=0, ops=[TO])
fx.sprites("sight", SIGHT, still=True, life=8, size=46, from_size=3.2, bias=0.95, color=(255, 255, 255), bright=1.8, fade_in=0.03, fade_out=0,
           ops=[TO], children=["sight_glow"])
fx.save_as(f"{HERO}/sniper_crosshair.vpcf", "sight")
