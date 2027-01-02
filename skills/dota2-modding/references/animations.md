# New motion

`modkit animate` writes clips into the game's model. It needs no tool of Valve's. Blender joins when keys
in a text file are not enough.

```
modkit look --hero axe --clip ? --out a.png                     # a name it does not have lists the clips
modkit animate models/heroes/axe/axe.vmdl moves.json --out work/mod
modkit pack work/mod --out x.vpk
modkit look x.vpk --hero axe --clip idle --seconds 0.9 --out a.png
```

The second command takes the mod's own model when `mesh` has already put one there, so run `mesh` first.

## Rules of the game

- **You change clips and never add one** to a model that has some. Online the server tells the client
  to play sequence number N of its own copy; one more in the list and each number behind it is wrong.
  `animate` keeps the list. A model without any clips gets its own.
- **Timing is part of the match.** The attack clip says when the projectile leaves, a cast clip when the
  spell fires. Keep the length and the moment of the hit, and change what the body does around it.
- **Two clips can share an activity**, such as two attacks picked at random. Change both. A star does it: `"attack*"`.
- **Items switch clips.** A hero in Necrophos' immortal shoulders runs `immosh_run_anim`. Ask what the player wears.
- **Clips win over sequences.** When a clip has the sequence's own name, the game plays that clip, whatever the sequence refers to.
- **Some models count differently.** An arcana's body numbers its clips in another order than the plain hero's. Put under the plain
  path as it is, it plays the wrong ones online: keep the plain model's list and change what its clips hold.
- **Cloth bones follow physics** (`beard_*`, `cape_*`, `skirt_*`) and ignore a clip.
- **What a hero wears is sewn into his body in a match** and loses its own bones and clips. A part that moves
  by itself has to hang on a bone of the **body** that nobody else uses, and the body's clips move that bone.
  The tractor's wheels hang on the legs of the mount it replaced. Pets, wards, couriers and items with
  `skip_model_combine` keep their own skeleton.

| The player sees | Activity |
|---|---|
| Standing, running, attack, death | ACT_DOTA_IDLE, ACT_DOTA_RUN, ACT_DOTA_ATTACK, ACT_DOTA_DIE |
| Q, W, E, R | ACT_DOTA_CAST_ABILITY_1 to _4 |
| Respawn | ACT_DOTA_SPAWN; its flash covers the first 0.4 s |
| Hero page | ACT_DOTA_LOADOUT |

## By keys: moves.json

```json
{ "clips": {
    "*":     { "bones": { "thigh_L1": { "hold": true } } },
    "*run*": { "bones": { "thigh_L1": { "hold": true, "spin": [0, 2, 0], "around": [-56, 0, 52] } },
               "events": [ { "at": 0.1, "particle": "particles/mine/dust.vpcf", "attachment": "attach_dust" } ] },
    "idle":  { "bones": { "head": { "turn": [[0, 0, 0, 0], [0.6, 0, 20, 0], [1.2, 0, 0, 0]] } } } },
  "points": { "attach_dust": { "bone": "Root_0", "at": [-92, 0, 8] } } }
```

A name with `*` stands for each clip like it, and an exact name goes over that.

| Word for a bone | Does |
|---|---|
| `turn` | keys `[second, roll, nod, look]` in degrees over what the clip does, about the hero's axes: x forward, y left, z up |
| `move` | keys `[second, x, y, z]` in units |
| `size` | keys `[second, scale]` |
| `spin` | whole turns in one run of the clip about x, y, z: wheels, blades, halos |
| `around` | the point it turns about, in the bind pose; a wheel's axle |
| `hold` | `true`: stays where the bind pose has it; `"<bone>"`: as if nailed to that bone |
| `own` | turns about the bone's own axes |
| `even` | steady speed between keys, without easing |

For a clip: `from` (start from another clip), `seconds` (stretch it), `loop`, `events` (`sound`, or `particle` with
`attachment`), and for a model that had none `play` (`["ACT_DOTA_IDLE"]`). `points` adds attachment points.

A loop has to end where it began: whole numbers in `spin`, the last key like the first.
[tractor.json](../examples/tractor.json) turns wheels, shakes an engine and throws dust.

## By hand or by script in Blender

```
modkit open models/heroes/axe/axe.vmdl_c --clips --out work/src
blender -b --factory-startup --python examples/flex.py -- work/src/models/heroes/axe/axe.glb work/flex.glb
```

with `{ "clips": { "idle": { "glb": "flex.glb", "action": "flex" } } }` as the recipe; the glb's path is counted
from the recipe's folder. [flex.py](../examples/flex.py) starts from Valve's idle and raises a fist over it. We took a clip
through Blender and back unchanged, and the pictures matched.

- Set the scene to 30 frames a second **before** the import.
- Start from Valve's action of the clip you replace. Never rename, add or remove bones.
- Turn a bone about the hero's axes, parents before children, and update the view layer in between.
- Ease in and out over 5 to 10 frames and give the loop its first pose back at the end.
- Fingers are bent in the bind pose already (the tips by 90 degrees on one hero). Set their angles outright and do not add to them.
- In numpy `u*p@u` means `(u*p)@u`. Write a projection as `u*(p@u)`, or arm bones stretch.
- The hand that holds the weapon carries it along. Move the free one, or turn the wrist against it.
- Export with `export_animation_mode="ACTIONS"` and only your own action left in the file.

## Check

Three moments of each changed clip with `look`, and the clip before and after it. Then the game:
`lab.py walk`, `attack` and `cast` ([testing.md](testing.md)). A hero standing in the bind pose means that the game refused the model: run
`modkit doctor`. Half of "is this broken?" ends at the same scene without the mod.
