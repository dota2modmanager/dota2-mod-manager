"""The skeleton's own effects: a soul's skull for Arcane Bolt, a wisp for the plain attack.
    python reaper_fx.py <src folder>      then: modkit make <src folder> --out work/mod"""
import os, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "scripts"))
from fx import FIRE, GLOW, SMOKE, Fx

fx = Fx(sys.argv[1], "particles/modkit/reaper")
HERO = "particles/units/heroes/hero_skywrath_mage"
SKULL = "models/heroes/witchdoctor/witchdoctor_skull.vmdl"
PALE, SOUL, DEEP = (205, 244, 255), (70, 170, 255), (34, 46, 190)
COLD = dict(color=(PALE, SOUL), fade_to=DEEP)

fx.sprites("cast_flash", GLOW, count=2, life=(0.1, 0.2), size=(40, 60), color=SOUL, bright=2)
fx.sprites("cast_fire", FIRE, count=10, life=(0.3, 0.55), size=(8, 14), from_size=0.5, grow=1.8, **COLD, alpha=(0.25, 0.5), drift=(40, -40, -20),
           drift_to=(260, 40, 60), drag=0.12, bright=4, animate=1.1, frames=10, turn=(0, 360), fade_in=0.05)
fx.group("cast", ["cast_flash", "cast_fire"])


def souls(name, size, long):
    """What trails behind: a wavering ribbon, cold flames that rise, sparks."""
    fx.sprites(f"{name}_glow", GLOW, at=3, lock=3, still=True, life=6, size=size * 5, color=SOUL, alpha=0.6, bright=1.5, fade_out=0)
    fx.ribbon(f"{name}_ribbon", "materials/particle/beam_plasma_08.vtex", rate=110, at=3, inside=size * 0.3, life=(long * 0.8, long), size=(size, size * 1.3),
              grow=0.1, color=SOUL, fade_to=DEEP, bright=3, scroll=220, noise=10, gravity=(0, 0, 40))
    fx.sprites(f"{name}_flames", FIRE, rate=90, at=3, inside=size * 0.5, life=(long * 0.6, long), size=(size * 0.6, size), from_size=0.5, grow=1.4, **COLD,
               alpha=(0.2, 0.42), speed=(5, 40), gravity=(0, 0, 130), bright=4, animate=1.1, frames=10, turn=(0, 360), fade_in=0.08, noise=4)
    fx.sprites(f"{name}_motes", GLOW, rate=80, at=3, inside=size, life=(0.5, 1.1), size=(1.5, 4), grow=0.1, color=(PALE, SOUL), speed=(10, 70),
               gravity=(0, 0, 80), noise=8, bright=3)
    return [f"{name}_{p}" for p in ("glow", "ribbon", "flames", "motes")]


def burst(name, k):
    """Where it lands: cold fire, splinters of bone, smoke that goes up."""
    fx.sprites(f"{name}_flash", GLOW, at=3, count=2, life=(0.12, 0.2), size=(70 * k, 95 * k), from_size=0.4, color=SOUL, bright=2.4)
    fx.sprites(f"{name}_fire", FIRE, at=3, count=int(16 * k), life=(0.4, 0.8), size=(13 * k, 22 * k), from_size=0.5, grow=1.8, inside=8, **COLD,
               alpha=(0.2, 0.45), speed=(30, 150 * k), gravity=(0, 0, 170), drag=0.12, bright=4, animate=1.0, frames=10, turn=(0, 360), fade_in=0.05)
    fx.sparks(f"{name}_sparks", at=3, count=int(14 * k), life=(0.25, 0.6), size=(1.5, 2.6), color=(PALE, SOUL), speed=(140, 420 * k), gravity=(0, 0, -500),
              drag=0.05, bright=4)
    fx.sprites(f"{name}_smoke", SMOKE, at=3, count=int(7 * k), life=(0.8, 1.4), size=(12 * k, 20 * k), grow=2.8, color=((26, 30, 48), (14, 16, 30)),
               alpha=(0.2, 0.4), add=False, speed=(20, 90), gravity=(0, 0, 130), drag=0.1, turn=(0, 360), frames=5, fade_in=0.12)
    return [f"{name}_{p}" for p in ("smoke", "flash", "fire", "sparks")]


fx.projectile("attack", ["cast", *souls("wisp", 11, 0.5)], burst("touch", 0.8), color=(*SOUL, 90), size=22)
fx.save_as(f"{HERO}/skywrath_mage_base_attack.vpcf", "attack")
fx.model("skull", SKULL, lock=3, size=1.5, life=10, color=(150, 215, 255), fade_out=0)
fx.projectile("bolt", ["cast", "skull", *souls("soul", 20, 0.8)], burst("howl", 1.7), color=(*SOUL, 110), size=34)
fx.save_as(f"{HERO}/skywrath_mage_arcane_bolt.vpcf", "bolt")
