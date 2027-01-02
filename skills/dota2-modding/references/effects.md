# Effects of your own

`scripts/fx.py` writes particle effects as text that `modkit make` compiles. For Valve's effects in
another colour read [recolor.md](recolor.md); this page is for shapes the game does not have.

```python
from fx import Fx, FIRE, SMOKE, SPARK, GLOW
fx = Fx("work/src", "particles/modkit/rifle")
fx.sprites("flash", GLOW, count=1, life=0.12, size=90, color=(255, 190, 60))
fx.sprites("fire", FIRE, rate=70, during=0.25, life=(0.4, 0.7), size=(8, 14), at=3, drift=(20, 60))
fx.group("impact", ["flash", "fire"])
fx.save_as("particles/units/heroes/hero_sniper/sniper_base_attack_explosion.vpcf", "impact")
```

Read the top of the script for the rest. Whole sets: [rifle_fx.py](../examples/rifle_fx.py) (a fire bolt with a dragon),
[reaper_fx.py](../examples/reaper_fx.py) (a flying skull), [tractor_fx.py](../examples/tractor_fx.py) (smoke and mud).

## Where to hang them

The game starts only effects it knows, so save your group under the path of one of those. Or start it
from a clip's event ([animations.md](animations.md)) at an attachment point, as the tractor's exhaust does.

| Control point | In a projectile | In a cast or a hit |
|---|---|---|
| 0 | where it starts | the unit that started it |
| 1 | the target | its target, or a radius: open Valve's file and see |
| 2 | speed in x | |
| 3 | the bullet, when `projectile` moves it | |

## What never ends

The game starts a cast's or a hit's effect and lets it go. What does not end by itself stays there for the rest of the
match: rings on the ground wherever the ability was used, a picture under the hero after his ultimate.

- **A stream needs `during`** (`rate=` without it has no end), or use `count=`. `save_as` prints a note when one is missing.
- **Without a limit only in what the game stops itself:** what flies in a `projectile`, a hero's ambient, a toggle, a channel.
- **Every particle needs a life**, a single picture too.

## On a body or a weapon

`lock=0` holds a particle at the point, and it still lags when the hero turns. `lock_turn=True` turns it along
(`m_bLockRot`). For particles born on the model itself add `C_OP_LockToBone`.

## What makes one look good

- **Three layers:** a flash that lasts a tenth of a second, a body, and a few stray sparks that outlive it.
- **Two colours, light to dark,** from the model's own palette.
- **Short.** A hit 0.3 to 0.6 s, a trail under a second. A long glow hides the fight.
- **Dark smoke needs `add=False`.** Added light cannot be dark.
- **A picture with a hard edge** shows its square when it grows. Draw a ring that fades to nothing before the border.
- **Start small and dim.** Wide additive sprites turn into white sheets on a bright map.
- **A light paints the hero.** `C_OP_RenderDeferredLight` in an effect on his body colours the whole model: nearly
  black is enough.
- **Same size and place as Valve's effect** when it shows a radius. Players read the game by it.

## Seeing them

`modkit sheet <words> --mod x.vpk --kind effect --seconds 0.3 --out a.png` draws them without the game; `--cp 2=400,0,0` gives the
number the game would set. Effects that lie on the ground or wait for a target may come out empty there.

In the game two things look like a broken mod and are the test's fault:

- **Red crosses:** a script started an effect the game had not loaded. Start it with an `info_particle_system` entity.
- **A black picture:** its colour comes from a control point (7 in the pings) and has to be set in the same call
  that creates it.
