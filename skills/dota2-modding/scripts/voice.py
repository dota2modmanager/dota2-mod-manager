"""Another throat for a hero's lines: every recording of a folder said again by something else.

    modkit open <the hero's vo files> --out work/vo
    blender -b --factory-startup --python voice.py -- work/vo work/src [--pitch 0.8] [--throat 0.85]
            [--breath 0.3] [--rasp 0.3] [--twin 0.3] [--room 0.3] [--only ally_01] [--part 1/3]

Blender is here for its MP3 reader and writer. pitch: 0.8 is lower by a fifth of its height. throat:
below 1 a larger head, above 1 a small one. breath: the words whispered along. rasp: a dry creak.
twin: a second voice an octave below. room: the echo of a crypt. Lengths stay, so the game's
subtitles and portrait still fit. Three Blenders at once, each with its --part, do 200 lines in 20 seconds. The lines stay Valve's recordings: say so in the credits."""
import glob, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import aud
import numpy as np
from synth import RATE, band, count, dice, loudness, room

args = sys.argv[sys.argv.index("--") + 1:]
source, out = map(os.path.abspath, args[:2])
opt = {args[i][2:]: args[i + 1] for i in range(2, len(args), 2)}
get = lambda k, d: float(opt.get(k, d))
N, HOP = 2048, 256
window = np.hanning(N + 1)[:-1]


def frames(x):
    x = np.pad(x, (N, N * 2))
    at = np.arange(0, len(x) - N, HOP)
    return np.fft.rfft(x[at[:, None] + np.arange(N)] * window, axis=1)


def sound(spec, n):
    total, norm = np.zeros(len(spec) * HOP + N), np.zeros(len(spec) * HOP + N)
    for i, part in enumerate(np.fft.irfft(spec, N, axis=1)):
        total[i * HOP:i * HOP + N] += part * window
        norm[i * HOP:i * HOP + N] += window ** 2
    return (total / np.maximum(norm, 0.1))[N:N + n]


def throat_of(size):
    """The slow outline of a spectrum: the throat's shape, without the cords' comb."""
    wave = np.fft.irfft(np.log(size + 1e-6), axis=1)
    wave[:, 60:-60] = 0
    return np.fft.rfft(wave, axis=1).real


def stretch(x, by):
    """Every frequency times `by`, the length kept (a phase vocoder, then reading it faster)."""
    spec = frames(x)
    at = np.arange(0, len(spec) - 1.01, 1 / by)
    low, part = at.astype(int), (at % 1)[:, None]
    size = np.abs(spec[low]) * (1 - part) + np.abs(spec[low + 1]) * part
    steady = 2 * np.pi * HOP * np.arange(N // 2 + 1) / N
    turn = np.angle(spec[low + 1]) - np.angle(spec[low]) - steady
    turn = steady + turn - 2 * np.pi * np.round(turn / (2 * np.pi))
    phase = np.cumsum(np.vstack([np.angle(spec[:1]), turn[:-1]]), axis=0)
    y = sound(size * np.exp(1j * phase), int(len(x) * by))
    return np.interp(np.arange(len(x)) * (len(y) / len(x)), np.arange(len(y)), y)


def say(x):
    n, pitch, size = len(x), get("pitch", 0.8), get("throat", 0.85)
    bins = np.arange(N // 2 + 1)
    want = throat_of(np.abs(frames(x)))
    want = np.array([np.interp(bins / size, bins, row) for row in want])       # the throat made larger

    def through(voice, mouth):
        spec = frames(voice)
        return sound(spec * np.exp(np.clip(mouth - throat_of(np.abs(spec)), -7, 7)), n)

    y = through(stretch(x, pitch), want)
    level = loudness(y)
    if get("twin", 0.3): y = y + get("twin", 0.3) * through(stretch(x, pitch / 2), want)
    if get("breath", 0.3):
        air = band(through(dice.standard_normal(n), want), 900, 9000)
        y = y + air * get("breath", 0.3) * level / max(loudness(air), 1e-6)
    if get("rasp", 0.3):
        t = np.arange(n) / RATE
        creak = 1 - get("rasp", 0.3) * (0.5 + 0.5 * np.sin(2 * np.pi * (34 * t + 0.6 * np.sin(2 * np.pi * 5 * t)))) ** 3 * 1.4
        y = np.tanh(y / max(np.abs(y).max(), 1e-6) * 2.2) * creak
    if get("room", 0.3): y = room(y, 1.1, get("room", 0.3), high=3200)
    return y


done = 0
part, parts = map(int, opt.get("part", "1/1").split("/"))
for path in sorted(glob.glob(source + "/**/*.*", recursive=True))[part - 1::parts]:
    if not path.endswith((".mp3", ".wav")) or opt.get("only", "") not in path: continue
    x = aud.Sound(path).rechannel(1).resample(RATE, 2).data()[:, 0].astype(float)
    if np.abs(x).max() < 1e-4: continue
    y = say(x)[:len(x) + count(0.35)]
    y[-count(0.05):] *= np.linspace(1, 0, count(0.05))
    y *= loudness(x) / loudness(y)
    y = np.tanh(y) if np.abs(y).max() > 0.95 else y
    to = os.path.join(out, os.path.relpath(path, source)).replace("\\", "/")
    to = to[:to.rindex(".")].removesuffix(".vsnd") + ".mp3"
    os.makedirs(os.path.dirname(to), exist_ok=True)
    aud.Sound.buffer(y[:, None].astype("f"), RATE).write(
        to, RATE, aud.CHANNELS_MONO, aud.FORMAT_S16, aud.CONTAINER_MP3, aud.CODEC_MP3, 96000)
    done += 1
print(f"{done} line(s) into {out}")
