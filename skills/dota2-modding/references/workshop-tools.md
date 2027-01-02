# With Valve's Workshop Tools

No recipe needs them. They remain for two things `modkit` does not make: cloth and jiggle bones of your own. Someone
who has an older mod built with them will meet the traps below. Use `modkit` for everything else, since it
keeps what Valve's compiler changes.

```
modkit compile my_addon            # content/dota_addons/my_addon into game/dota_addons/my_addon
modkit pack "<game>/dota_addons/my_addon" --out x.vpk
```

This writes into the game's folder, so ask first.

## What the compiler does to your files

| What you see | Cause | Do |
|---|---|---|
| The hero runs many times too fast | The clip's travel (`m_movementArray`) is written one block a frame, and the game takes the speed of the first | Put your motion in with `modkit animate`, which leaves Valve's record of the travel alone |
| An effect of yours sits at the hero's feet | The compiler drops old field names without a word: `m_nControlPointNumber` of `C_OP_PositionLock`, `m_nCP` of `C_OP_MovementRotateParticleAroundAxis` | Write `m_TransformInput = { m_nType = "PT_TYPE_CONTROL_POINT" m_nControlPoint = 3 }`, or build the effect with `modkit make`, which keeps both. Check: `modkit open` the built file and look for the number |
| Nothing was compiled and nothing was said | Some 400 files in one call: the command line is longer than Windows allows | Name the sources in portions |
| An old material stays | A texture with a side that is not a power of two crashes the compiler, and the old `.vmat_c` is left | Delete the compiled files before you build again |
| Sequence numbers shifted | The decompiled model keeps sequences in folders, which changes their order | Order them by the numbers of `modkit model <hero>`; the doctor reports the rest |
| Files broken at random | One addon compiled twice at the same time | One at a time |

## Cloth of your own

A `ClothChain` in the slot's `.vmdl`, one chain per strand of bones, and collision spheres on the head and the back.

- **The chain hangs from a bone the mesh uses.** A vertex of the part has to be weighted to the hero's bone above the chain.
  Without one the compiler drops that bone, and a hat floated beside the head.
- **Hold it close.** A veil flew across the whole screen until each joint had a `stray_radius`: 3 units at the top of the
  chain to 22 at its end. Goal strength fell from 0.7 to 0.2, and air drag was 3.
- **Each joint rests on what is under it.** A veil whose whole rest pose followed the head went through the
  back in the ultimate. Hang the upper joint on the head and each lower one on its own vertebra.
- **The hero page has no cloth.** Look at it in a demo match.

For a tassel or the tip of a hat, a `JiggleBone` on the last bone alone is enough, stiff and small: 4 degrees,
stiffness 280, damping 16. More, and every turn of the head throws it.
