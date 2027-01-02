# Sounds

A hero's sounds are sound events: named entries in a compiled `.vsndevts_c` file, each with a type,
volume, pitch and the `.vsnd` files it plays. Abilities, attacks and clips ask for events by name.
You change what an event plays, layer your sound on top of it, or add an event a clip of yours
asks for. You cannot make the game ask for an event it does not know.

## Which file

| Sound | File |
|---|---|
| Abilities, attack, death, in a match | `soundevents/game_sounds_heroes/game_sounds_<hero>.vsndevts_c` |
| Voice lines, and everything on the hero page and in the hero picker | `soundevents/voscripts/game_sounds_vo_<hero>.vsndevts_c` |
| Items that change a sound | `soundevents/game_sounds_items.vsndevts_c` and the item's own files |

The hero picker and the hero page load only the voice file. The Scream set's telephone ring sat in
the hero's main file and never played in the menu; moved to the voice file, it did.

```
modkit sounds <hero>                         every event: type and files
modkit sounds <hero> --vo                    the voice file
modkit sounds <hero> --show Hero_Necrolyte.DeathPulse
```

An event of type `dota_null_start` plays nothing (Necrophos' `Hero_Necrolyte.Death`). To give it
a sound, copy a real event with `--like`.

## Make the sound

- WAV, 16-bit PCM, 44100 Hz, or MP3. Mono for anything heard in the world, stereo for music and the
  interface.
- Peak around -1 dB (0.89), a short fade at the end against a click.
- Loudness against Valve's: a ring at the same peak as a scream sounded louder to the user. Lower
  the quieter-meant sound's peak (the Scream ring went to 0.40) and squeeze a scream that gets
  lost with a soft limiter (`np.tanh(x * 2.5) / np.tanh(2.5)`).
- Sources: your own recordings, synthesis (the Scream set made its death rattle and knife sounds
  from numpy: formant-filtered sawtooth, band-passed noise, a convolution reverb), or files with a
  licence that allows it. Film quotes and commercial sound effects are not yours to share; say so
  in the credits ([sharing.md](sharing.md)).

## Sounds from numbers, and another voice

`scripts/synth.py` has the building blocks: noise, tones that slide, bands, struck metal, a throat's formants, drive, a
room. `like=` gives the result the loudness of the file it replaces:

```python
from synth import *
crack = shape(band(noise(0.4), 1500, 9000), 0.0005, 0.03)
save("work/src/sounds/weapons/hero/sniper/sniper_attack.wav", mix(crack, (0.02, thump)), like="work/stock/sniper_attack.wav")
```

A sound that convinces has a start of a few milliseconds, a body and a tail in a room. Make three to five versions of
what plays often. Whole sets: [rifle_sounds.py](../examples/rifle_sounds.py), [reaper_sounds.py](../examples/reaper_sounds.py), and an engine in
[tractor_fx.py](../examples/tractor_fx.py).

`scripts/voice.py` says each of a hero's lines again with another throat: lower, hoarse, whispered along, in a
crypt. Lengths stay, so subtitles and the portrait still fit. 200 lines take 20 seconds in three Blenders:

```
modkit open sounds/vo/skywrath_mage --out work/vo
blender -b --factory-startup --python scripts/voice.py -- work/vo work/src --pitch 0.8 --throat 0.85 --rasp 0.3 --room 0.3 --part 1/3
```

## Change them

**Your sound instead of the game's file** is the short way. The sound keeps its event's volume and pitch:

```
modkit open sounds/weapons/hero/juggernaut/bladefury_stop.vsnd_c --out work/src     # wav or mp3
# put your recording under the same name
modkit make work/src --out work/mod
```

**Another set of files, a layer, a volume** is an edit of the events file:

```
modkit open soundevents/game_sounds_heroes/game_sounds_juggernaut.vsndevts_c --out work/src
# edit the text; your sound lies in work/src/sounds/mymod/chirp.wav
modkit make work/src --out work/mod
```

- `vsnd_files` lists the files, `.vsnd` at the end of each; several are played at random. Give `vsnd_duration`
  the length of the longest.
- To keep Valve's sound and play yours with it, copy the event under a new name with your file, and
  name that in the original's `soundevent_layer2` with `soundevent_layer2_on = 1.0`.
- Edit the file of today's game and keep the other events: yours replaces the whole file.

An events file and a sound made this way were played in the game and found in its recording.

## Traps

- **A file the game cannot read silences the hero.** The Scream set's first version rewrote
  `game_sounds_necrolyte.vsndevts_c` with a KV3 writer of its own. The game dropped the whole file in
  silence: every Necrophos sound was gone, Valve's included, and the console said nothing. `modkit make` writes a
  file the game takes; other tools may not.
- **A copied event drags its layers along.** Copy Valve's event and its `soundevent_layer2` comes
  with it: your sound then also plays the immortal's layer. Remove the layers from the copy.
- **An events file has no RERL block**, unlike most resources: tools that rewrite references fail
  on it.
- **One attack sound for two attacks.** The attack event plays on both attack clips; you cannot
  give one of them a different sound through the event.

## Check that it plays

Ears first: ask the user. Without them, the lab films the game with its sound ([testing.md](testing.md)), and
`modkit hear <your.wav> <recording.wav>` looks for yours in it. Play the event by name from a step,
`EmitGlobalSound('<event>')`, and film. The sample has to be shorter than the recording: cut three seconds
out of a piece of music. We found music, announcers and hero sounds this way with 0.8 to 0.99, and the same
recording without the mod gave 0.05. The game
plays many events a little higher or lower each time; `hear` tries that and names the pitch it found. A sound from a
place in the world scores lower, 0.35 to 0.6.
