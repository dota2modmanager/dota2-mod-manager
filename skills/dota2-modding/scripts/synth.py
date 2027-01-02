"""Sounds from numbers: small tools over numpy for a hero's or a weapon's sounds.

    from synth import *
    crack = shape(band(noise(0.4), 1500, 9000), 0.0005, 0.03)
    save("work/src/sounds/weapons/hero/sniper/sniper_attack.wav", mix(crack, (0.02, thump)), like="stock.wav")

Everything is a mono float array at 44100 Hz. `like` gives the sound the loudness of a WAV, usually
the game's own file it replaces (`modkit open` writes it)."""
import os, wave

import numpy as np

RATE = 44100
dice = np.random.default_rng(7)


def count(seconds):
    return int(seconds * RATE)


def noise(seconds):
    return dice.standard_normal(count(seconds))


def tone(seconds, start, end=None, wobble=0.0, wobble_rate=6.0, saw=0.0):
    """A sine sliding from one pitch to another; `saw` mixes in the harmonics of a growl."""
    t = np.linspace(0, 1, count(seconds), endpoint=False)
    pitch = start * (((end or start) / start) ** t) * (1 + wobble * np.sin(2 * np.pi * wobble_rate * t * seconds))
    turn = np.cumsum(pitch) / RATE
    out = np.sin(2 * np.pi * turn)
    return out if not saw else out * (1 - saw) + saw * (2 * (turn % 1) - 1)


def shape(x, attack, half, hold=0.0):
    """Up in `attack` seconds, held, then quieter by half every `half` seconds."""
    t = np.arange(len(x)) / RATE
    return x * np.minimum(1, t / max(attack, 1e-5)) * 0.5 ** (np.maximum(0, t - attack - hold) / half)


def swell(x, peak=0.5, power=2.0):
    """Grows to `peak` (a share of its length) and dies away."""
    t = np.linspace(0, 1, len(x))
    return x * np.where(t < peak, (t / peak) ** power, ((1 - t) / (1 - peak)) ** power)


def band(x, low, high, soft=0.25):
    """What lies between two pitches, with soft edges."""
    f = np.fft.rfft(x)
    hz = np.maximum(np.fft.rfftfreq(len(x), 1 / RATE), 1)
    keep = 1 / (1 + (low / hz) ** (2 / soft)) / (1 + (hz / high) ** (2 / soft))
    return np.fft.irfft(f * keep, len(x))


def ring(seconds, pitches, half=0.15):
    """Struck metal, bone or glass: pitches that do not fit one another, the high ones die first."""
    return sum(shape(tone(seconds, p), 0.0005, half * pitches[0] / p) / (i + 1) for i, p in enumerate(pitches))


def voice(x, formants):
    """A throat over any sound: [(pitch, width, loudness), ...]. 700/1200/2600 is "a", 300/870/2240 "oo"."""
    return sum(g * band(x, p - w / 2, p + w / 2, 0.15) for p, w, g in formants)


def drive(x, much=2.5):
    return np.tanh(x / (np.abs(x).max() + 1e-9) * much) / np.tanh(much)


def room(x, seconds=1.2, wet=0.3, low=150, high=5000):
    """An echoing place: its answer is noise dying away."""
    answer = band(shape(noise(seconds), 0.002, seconds / 7), low, high)
    answer /= np.sqrt((answer ** 2).sum())
    n = len(x) + len(answer)
    far = np.fft.irfft(np.fft.rfft(x, n) * np.fft.rfft(answer, n), n)
    far[:len(x)] += x / max(wet, 1e-6) * 1.0
    return far * wet


def mix(*layers):
    """Arrays, or (seconds to wait, array), or (seconds, array, loudness)."""
    parts = [(0, l, 1) if isinstance(l, np.ndarray) else (*l, 1)[:3] for l in layers]
    out = np.zeros(max(count(at) + len(x) for at, x, _ in parts))
    for at, x, loud in parts:
        out[count(at):count(at) + len(x)] += x * loud
    return out


def read(path):
    with wave.open(path) as w:
        x = np.frombuffer(w.readframes(w.getnframes()), "<i2").reshape(-1, w.getnchannels()).mean(1) / 32768
        rate = w.getframerate()
    return x if rate == RATE else np.interp(np.arange(0, len(x) / rate, 1 / RATE), np.arange(len(x)) / rate, x)


def loudness(x):
    """The loudest tenth of a second, which is what an ear goes by."""
    n = count(0.1)
    if len(x) <= n: return float(np.sqrt(np.mean(x ** 2)))
    run = np.cumsum(np.concatenate([[0], x ** 2]))
    return float(np.sqrt((run[n:] - run[:-n]).max() / n))


def save(path, x, like=None, peak=0.89, seconds=None):
    if seconds:
        x = x[:count(seconds)]
    fade = min(len(x) // 4, count(0.03))
    x = x.copy()
    x[-fade:] *= np.linspace(1, 0, fade)
    x *= peak / np.abs(x).max()
    if like:
        want = loudness(read(like))
        for _ in range(8):  # louder than its peak allows: squeezed, not clipped
            x = np.tanh(x * want / loudness(x) / peak) * peak
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with wave.open(path, "wb") as w:
        w.setnchannels(1), w.setsampwidth(2), w.setframerate(RATE)
        w.writeframes((x * 32767).astype("<i2").tobytes())
    print(f"{path}: {len(x) / RATE:.2f} s, peak {np.abs(x).max():.2f}, loudness {loudness(x):.3f}")
