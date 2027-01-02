"""The skeleton's spells and blows: python reaper_sounds.py <folder of the game's wavs> <src folder>"""
import os, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "scripts"))
from synth import *

stock, src = (os.path.join(a, "sounds/weapons/hero/skywrath") for a in sys.argv[1:3])


def put(name, x, seconds):
    save(f"{src}/{name}.wav", x, f"{stock}/{name}.vsnd.wav", seconds=seconds)


def howl(seconds, low=210, high=420, peak=0.3):
    """A soul going by: three throats a little apart, mostly breath."""
    out = 0
    for k in (1, 1.013, 0.752):
        n = count(seconds); t = np.linspace(0, 1, n, endpoint=False)
        pitch = (low + (high - low) * np.exp(-((t - peak) / 0.22) ** 2)) * k * (1 + 0.02 * np.sin(2 * np.pi * 5.5 * t * seconds + k * 9))
        cords = 2 * ((np.cumsum(pitch) / RATE) % 1) - 1
        out = out + voice(cords, [(420, 200, 1), (980, 260, 0.6), (2500, 600, 0.25)])
    return swell(out / np.abs(out).max() * 0.6 + band(noise(seconds), 500, 2600) * 0.16, peak, 1.3)


def bones(seconds, many, pitch=1.0):
    """A rattle: dry knocks that do not ring, closer together at the start."""
    knocks = []
    for i in range(many):
        at = seconds * (i / many) ** 1.3 * 0.9 + dice.random() * 0.01
        p = pitch * dice.uniform(700, 1700)
        knocks.append((at, ring(0.08, [p, p * 1.71, p * 2.9], 0.009) + shape(band(noise(0.08), 900, 5000), 0.0003, 0.004) * 0.7, dice.uniform(0.4, 1) * (1 - 0.6 * i / many)))
    return mix(*knocks)


boom = lambda s, p=95: shape(tone(s, p, 34), 0.002, s / 7)
put("preattack", mix(bones(0.25, 5), (0, swell(band(noise(0.28), 300, 2500), 0.6) * 0.15)), 0.55)
for i, p in ((1, 1.0), (2, 1.15), (3, 0.88)):
    put(f"projectile_impact0{i}", room(mix(boom(0.3, 130 * p), bones(0.22, 7, p), (0, howl(0.45, 260 * p, 380 * p, 0.15), 0.4)), 0.5, 0.35), 0.75)
put("arcane_bolt_cast", room(mix(howl(1.5, 190, 430, 0.25), (0, boom(0.5), 0.8), (0.03, bones(0.35, 8), 0.5)), 1.8, 0.4), 3.2)
put("arcane_bolt_target", room(mix(boom(0.7), (0, bones(0.5, 16), 0.9), (0.02, howl(1.1, 170, 360, 0.1), 0.8)), 1.5, 0.4), 2.4)
put("concussive_shot_cast", room(mix(boom(0.5, 120), (0, swell(band(noise(0.9), 150, 1800), 0.25), 0.3), (0.05, howl(1.2, 260, 520, 0.2), 0.7)), 1.4, 0.35), 2.4)
put("concussive_shot_target", room(mix(boom(0.9, 110), (0, shape(band(noise(0.5), 80, 1500), 0.001, 0.05), 0.8), (0.03, bones(0.6, 20, 0.8), 0.8)), 1.8, 0.4), 2.7)
toll = ring(3.0, [196, 311, 466, 587, 932], 0.9)
put("ancient_seal", room(mix(toll, (0, boom(0.6), 0.7), (0.1, howl(1.6, 120, 170, 0.3), 0.6)), 2.0, 0.35), 3.3)
put("mystic_flare_cast", room(mix((0, howl(1.9, 150, 560, 0.7)), (1.0, boom(0.8)), (1.0, toll[:count(1.5)], 0.3)), 1.5, 0.35), 2.9)
storm = sum(np.roll(howl(3.2, 170 + 60 * i, 330 + 80 * i, 0.3 + 0.2 * i), count(0.2 * i)) for i in range(3))
put("mystic_flare", room(mix(storm, (0, bones(2.8, 60), 0.35), (0, boom(1.2), 1.2)), 1.5, 0.35), 3.8)
put("empyrean", room(mix(toll, (0, howl(2.2, 200, 480, 0.3), 0.8)), 2.0, 0.4), 3.6)
put("mystic_flare_target", room(mix(boom(0.25, 140), (0, bones(0.15, 5), 0.8)), 0.4, 0.3), 0.6)
