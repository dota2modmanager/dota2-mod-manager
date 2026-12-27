# Testing a mod

Check in this order, cheapest first. Each step catches what the one before cannot, and each round
trip through the user costs them a game launch.

## 1. The doctor (seconds, no game)

```
mm-ci doctor my_mod.vpk
```

It reads the mod against the game's files and reports, with what the player would see:

- a model whose animation plays only with an activity modifier an item turns on (the hero stands
  still or plays the wrong clip without the item);
- a model whose sequence numbers differ from the game's model at that path (online, every
  animation after that number is wrong);
- a particle that hangs more children on itself than it hands control points to (the extra ones
  draw at the hero's feet or its first attachment);
- a particle child that neither the mod nor the game has, or that the file's reference list
  leaves out.

Fix every error and warning. It exits with 1 on an error, so scripts can stop on it.

## 2. A render (minutes, no game)

Blender with the compiled parts and the hero's armature, posed on the clips that matter, lit and
filmed the way the game does: EEVEE, the camera high behind the hero looking down steeply (the
game's sits 1134 units away), no back faces drawn (the game does not draw the inside of a hood), and the
body's translucency applied (parts you hid must be gone). A render like that found the hole under
the Scream mask before the game did. Render the front too: the game camera never shows the face.

Machine checks beat eyes for geometry: pose the model on a dozen clips and shoot rays
([custom-models.md](custom-models.md): clipping and holes).

## 3. In the game (about a minute, out of sight)

```
python gpui/tools/live/dota/lab.py stand juggernaut                      # the game as it is, to compare
python gpui/tools/live/dota/lab.py --mod my_mod.vpk stand juggernaut
python gpui/tools/live/dota/lab.py --mod my_mod.vpk attack juggernaut
python gpui/tools/live/dota/lab.py down
```

It starts Dota with that mod and no other on a Windows desktop that no monitor shows, cut off from the
user's Steam account. Dota stays up between commands, so the next one takes seconds; `down` closes it
and takes the mod out. It takes no mouse, key or focus, so the user can keep working. Steam has to run,
their own Dota has to be closed, and the first start needs clang or gcc.

| Command | For |
|---|---|
| `stand <hero>` | the hero from four sides, alone on an empty map |
| `walk <hero>` | he runs in a circle and the camera stays on him |
| `attack <hero>` | he hits something unseen: a sheet of the swings and two numbers, the swing and standing still |
| `cast <hero> 0` | his first ability, three seconds |
| `loadout <hero>` | his page under Heroes in the menu |
| `fps` | the game's own frame rate over seven places of the map |
| `log [word]` | the whole console, each kind of line once |

Each command answers one picture and `new errors`: what the console says with the mod and does not say
without it. Run the command once without `--mod` first. The whole list is at the top of `lab.py`.

Read the results:

- `attack`: an attack that plays moves the picture well more than standing still does. When the
  two numbers are close, look at the sheet before you call it broken;
- compare with a run without `--mod` before calling anything broken;
- `new errors` and `lab.py log`: complaints about your files' paths, sounds and materials,
  and `Attempting to use invalid particle definition "<your effect>"`, the only sign of an effect
  the game rejected: it draws nothing and the pictures cannot tell you why.

## 4. Find the cause, not a fix

When something looks wrong in the game, build test versions that each isolate one cause:

- **Flat colours per part** (`TAG` build): give every texture a flat, distinct colour. The Scream
  "bluish dotted line on the throat" was the body's own texels showing through; nothing else
  could have shown that.
- **Swap one block or one file for Valve's** and see if the problem goes. The head that turned
  backwards on the run was found by halving: Valve's whole ANIM fixed it, Valve's run clip alone
  did not, so it was the turns layer.
- **Compare with the plain hero** (the same command without `--mod`): Aghanim's blue sparks on Necrophos
  came from Valve's shared Scepter effect, present on every hero.

## 5. The user

Show pictures of the final version with what is not checked yet, and ask what to change. A big
set goes as one report at the end of each step, not one message per fix.
