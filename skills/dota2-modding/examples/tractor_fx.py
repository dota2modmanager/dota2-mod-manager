"""The tractor's smoke, dust and engine.
    modkit open soundevents/game_sounds_heroes/game_sounds_disruptor.vsndevts_c sounds/weapons/hero/disruptor/preattack.vsnd_c --out work/stock
    python tractor_fx.py work/stock work/src      then: modkit make work/src --out work/mod
The hooves' sound event plays the engine's strokes, so they keep time with the clip by themselves."""
import os, re, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "scripts"))
from fx import GLOW, SMOKE, Fx
from synth import *

stock, src = sys.argv[1:3]
fx = Fx(src, "particles/modkit/tractor")
soot = dict(add=False, gravity=(0, 0, 210), drag=0.12, turn=(0, 360), spin=2, frames=5, fade_in=0.08, fade_out=0.7)
fx.sprites("exhaust_puff", SMOKE, count=(5, 7), life=(0.9, 1.5), size=(5, 8), grow=5.5, color=((30, 28, 30), (62, 58, 56)), alpha=(0.45, 0.75),
           inside=2, drift=(-50, -12, 120), drift_to=(-10, 12, 230), noise=5, **soot)
fx.sprites("exhaust_spit", GLOW, count=(3, 6), life=(0.15, 0.4), size=(1.5, 3), color=((255, 190, 70), (255, 110, 20)), drift=(-40, -25, 130),
           drift_to=(20, 25, 320), gravity=(0, 0, -260), bright=3)
fx.sprites("exhaust_flash", GLOW, count=1, life=0.09, size=17, color=(255, 140, 40), bright=1.5)
fx.group("exhaust", ["exhaust_puff", "exhaust_spit", "exhaust_flash"])
for side in (-1, 1):    # behind each of the back wheels
    fx.sprites(f"dust_{side}", SMOKE, count=(4, 6), life=(0.7, 1.3), size=(9, 16), grow=3.6, color=((120, 100, 74), (88, 74, 56)), alpha=(0.16, 0.34), add=False,
               offset=(-10, side * 62, 0), offset_to=(14, side * 48, 8), drift=(-170, -30, 10), drift_to=(-50, 30, 80), gravity=(0, 0, 45), drag=0.1,
               turn=(0, 360), frames=5, fade_in=0.15, fade_out=0.7)
    fx.sprites(f"clods_{side}", SMOKE, count=(5, 9), life=(0.35, 0.7), size=(1.6, 3.6), color=((52, 38, 24), (84, 64, 42)), alpha=(0.8, 1.0), add=False,
               offset=(-10, side * 62, 0), offset_to=(8, side * 50, 6), drift=(-330, -50, 90), drift_to=(-140, 50, 270), gravity=(0, 0, -780),
               turn=(0, 360), fade_out=0.15)
fx.group("dust", ["dust_-1", "dust_1", "clods_-1", "clods_1"])


def stroke(k):
    """One blow of a big single cylinder: the bang, the pipe it goes through, the loose tin around it."""
    bang = shape(band(noise(0.34), 45, 480), 0.002, 0.035) * 3 + shape(tone(0.34, 92 * k, 47 * k, saw=0.3), 0.002, 0.05)
    pipe = voice(bang, [(125 * k, 70, 1.3), (290 * k, 90, 0.8), (640 * k, 160, 0.3)])
    return drive(mix(bang * 0.5, pipe * 1.4, (0.012, ring(0.12, [880 * k, 1430 * k, 2210], 0.02) * 0.07), (0.04, shape(band(noise(0.1), 1200, 4200), 0.01, 0.02) * 0.10)), 1.8)


for i in range(5): save(f"{src}/sounds/modkit/tractor/stroke_{i + 1}.wav", stroke(1 + 0.05 * dice.uniform(-1, 1)), peak=0.8)
rev = mix(*[(at, stroke(1 + 0.5 * at), 0.5 + at) for at in np.cumsum(np.linspace(0.085, 0.03, 9))])
save(f"{src}/sounds/modkit/tractor/rev.wav", rev, f"{stock}/sounds/weapons/hero/disruptor/preattack.vsnd.wav", seconds=0.7)

path = "soundevents/game_sounds_heroes/game_sounds_disruptor.vsndevts"
text = open(f"{stock}/{path}", encoding="utf-8").read()


def play(event, files, **more):
    """Other files, and other values, for one event."""
    global text
    i = re.search(rf'"?{re.escape(event)}"? =\s*{{', text).start()
    j = text.index("\n\t}", i)
    body = re.sub(r"vsnd_files = (\[.*?\]|[^\n]*)", "vsnd_files = [" + ", ".join(f'"{f}"' for f in files) + "]", text[i:j], count=1, flags=re.S)
    for k, v in more.items(): body = re.sub(rf"\b{k} = [^\n]*", f"{k} = {v}", body)
    text = text[:i] + body + text[j:]


play("Hero_Disruptor.Footsteps", [f"sounds/modkit/tractor/stroke_{i}.vsnd" for i in range(1, 6)], volume=0.5, pitch=1.0, vsnd_duration=0.4)
play("Hero_Disruptor.PreAttack", ["sounds/modkit/tractor/rev.vsnd"], vsnd_duration=0.7)
os.makedirs(os.path.dirname(f"{src}/{path}"), exist_ok=True)
open(f"{src}/{path}", "w", encoding="utf-8", newline="\n").write(text)
