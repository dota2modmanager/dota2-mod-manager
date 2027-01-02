"""The golden dragon rifle's sounds: python rifle_sounds.py <folder of the game's wavs> <src folder>"""
import os, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "scripts"))
from synth import *

stock, src = (os.path.join(a, "sounds/weapons/hero/sniper") for a in sys.argv[1:3])


def like(name):
    return os.path.join(stock, name + ".vsnd.wav")


def shot(big=1.0):
    """A big-bore shot: the crack, the blow in the chest, the gas, the bolt's steel."""
    crack = shape(band(noise(0.5), 1800, 12000), 0.0004, 0.018)
    blow = shape(tone(0.6, 190, 42), 0.001, 0.07 * big) * 1.5
    body = shape(band(noise(0.7), 90, 900), 0.001, 0.05 * big) * 2.2
    steel = ring(0.5, [1730, 2590, 4120, 6350], 0.05) * 0.16
    return drive(mix(crack, blow, body, (0.055, steel)), 2.2)


def roar(seconds, pitch=72):
    """The dragon: a saw in a wide throat that opens and closes, breath over it."""
    growl = tone(seconds, pitch * 1.25, pitch * 0.72, wobble=0.05, wobble_rate=23, saw=0.9)
    growl *= 1 + 0.45 * np.sin(2 * np.pi * 31 * np.arange(len(growl)) / RATE)
    throat = voice(growl, [(430, 260, 1), (880, 300, 0.8), (1900, 700, 0.4), (3100, 900, 0.22)])
    breath = band(noise(seconds), 500, 5200) * 0.22
    return swell(throat / np.abs(throat).max() + breath, 0.24, 1.2)


fire = lambda s: swell(band(noise(s), 120, 2600) * (1 + 0.5 * np.repeat(noise(s / 400 + 0.01), 400)[:count(s)]), 0.15, 1.4)

save(f"{src}/sniper_attack.wav", room(mix(shot(), (0.02, fire(0.5), 0.10)), 0.9, 0.3), like("sniper_attack"), seconds=1.5)
save(f"{src}/sniper_assassinate.wav", room(mix(shot(1.9), (0.0, fire(1.9), 0.20), (0.07, roar(1.9), 0.85)), 2.2, 0.34, high=3800),
     like("sniper_assassinate"), seconds=4.1)
bolt = [(0.0, ring(0.2, [2100, 3350, 5200], 0.03), 0.5), (0.0, shape(band(noise(0.05), 1500, 8000), 0.0004, 0.008), 0.9)]
slide = swell(band(noise(0.16), 1400, 6500), 0.6) * 0.14
save(f"{src}/sniper_assassinate_load.wav", mix(*bolt, (0.07, slide), (0.24, ring(0.3, [1500, 2450, 3900], 0.05), 0.7),
     (0.24, shape(band(noise(0.08), 700, 6000), 0.0004, 0.012), 1.0), (0.3, roar(0.45, 96), 0.25)), like("sniper_assassinate_load"), seconds=0.78)
for i, k in ((1, 1.0), (2, 1.18)):
    coins = mix(*[(0.015 * n * k, ring(0.3, [2600 * k + 340 * n, 4100 + 520 * n, 6900], 0.045)) for n in range(4)])
    save(f"{src}/projectile_impact0{i}.wav", mix(shape(band(noise(0.35), 140, 2400), 0.0005, 0.03), shape(tone(0.3, 150 * k, 50), 0.001, 0.045) * 0.8,
         (0.01, coins, 0.10), (0.01, fire(0.4), 0.07)), like(f"projectile_impact0{i}"))
