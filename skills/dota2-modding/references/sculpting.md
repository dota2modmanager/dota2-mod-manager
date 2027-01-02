# Sculpting: bodies, armour, creatures, blades

Use `scripts/sculpt.py` for anything that lives, wears armour or should look forged. Use the plain pieces of
`scripts/kit.py` for machines, guns and furniture. Both end in the same `kit.finish`, and one model can mix them.

A hero put together from tubes and boxes reads as a heap of parts: thin limbs, plates that float, a
head too small for its hood. We made the winged reaper that way first and the user sent it back.
The second one grew out of the hero's own body and passes for Valve's work from the same camera.

## How it goes

```
modkit open models/heroes/skywrath_mage/skywrath_mage.vmdl_c --out work/src
blender -b --factory-startup --python examples/reaper.py -- work/src look      # pictures without textures, 40 seconds
blender -b --factory-startup --python examples/reaper.py -- work/src           # every piece baked
modkit mesh models/heroes/skywrath_mage/skywrath_mage.vmdl out/body.glb --size 2048 --out work/mod
```

```python
import kit, sculpt as s
hero  = s.body(BODY)            # the game's hero as a solid; the first run takes 20 seconds, then it is kept
soft  = hero.soft(3)            # the same without small muscles: what a plate is hammered over
steel = kit.paint("steel", (0.020, 0.022, 0.030), metal=0.95, rough=0.31, wear=0.8)
trim  = kit.paint("trim", (0.12, 0.118, 0.125), metal=0.95, rough=0.27, wear=0.9)
region = s.where(lambda x, y, z: abs(z - 180) - 15, (-60, -60, 160), (60, 60, 200))
parts = s.plate(soft, -1, 5, region, steel, trim, "spine3", chase=s.scrolls(17))
s.carve(parts + [(hero, None, "")], detail=0.6, tris=10000, like=hero)
kit.preview("out/look.png", turns=(0, 40, 180))
kit.finish("out/shoulders.glb", size=2048)
```

- **Shapes add up.** `ball`, `limb`, `box`, `board` (a blade, with its thickness as a function), `turned`, `skull`;
  `a + b`, `a - b`, `a & b`, `a.less(b, k)` with a rounded edge, `melt(a, b, k=4)` to let one flow into the other.
- **`plate` is armour**: a shell grown from the hero, its border rolled in a second metal, its field
  chased. `low=-1` sets it into the body, so nothing shows between.
- **`press` is relief**: `scrolls`, `folds`, `noise`, `studs`, or any function of the points.
- **`carve` cuts all parts as one body** and makes two meshes: a dense one the texture is taken from
  and a light one for the game. The rivets, the cracks and the chasing are in the normal map.
- **A part painted `None`** shapes the cut and goes: put the hero there under his own armour, and the faces
  between the two go with it.
- **Bones:** a name for a stiff plate, `""` for what should bend as the hero's skin does, a function of x, y, z for a
  tail or a cloak with a chain of bones.

## What makes it hold together

1. **Keep the hero's mass.** Leave his body under everything. His hands and feet already have the right
   size; grow them, give them claws (`tips` says where toes end), paint them anew.
2. **Silhouette first.** Look at `kit.preview` before any texture. Squint: shoulders wider than the waist, the
   weapon as tall as the hero, no part thinner than his wrist. A limb of radius 2 vanishes in a match.
3. **Overlap in rows.** Waist lames, the skirt, pauldrons: each row starts under the one above. Fill
   the gaps with cloth or mail, never with air.
4. **Four to six paints for the whole suit**, shared by all slots: a dark field metal, a lighter trim, a
   cloth, a skin, one thing that glows. Dark colours, 0.01 to 0.04 in linear light; the shine comes from `rough` near 0.3.
5. **Measure heads.** A hood is the skull plus 4 or 5 units on each side and no more.
6. **Repeat a motif.** The skull is the head, the belt's buckle and the joint of the scythe.
7. **Feathers and fur** are many thin pieces: draw one in detail and one of thirty triangles and
   pair them with `kit.stand_in(light, *fine)`.
8. **Hair is not.** Thin strands read as ropes. Take hair of Valve's, or carve a few thick locks that melt into one
   another ([hero-skins.md](hero-skins.md)).

## Numbers

| | detail | triangles | texture |
|---|---|---|---|
| body, cuirass, belt and legs | 0.6 | 8 000 to 12 000 | 2048 |
| head | 0.4 | 6 500 | 2048 |
| bracers | 0.5 | 5 000 | 1024 |
| weapon | 0.5 | 8 000 | 2048 |

Baking takes about a minute a piece. `KIT_ONLY="head staff"` runs only those, and three Blenders at once
are as many as eight cores carry.

## When it looks wrong

- **Lumpy chrome, dark holes, the far side showing through:** the faces look inward. Blender draws both
  sides and hides it; the game does not. `carve` stops with a message when a solid comes out like that.
- **Black spots:** the light mesh lies further from the dense one than `reach`. Give more `tris`.
- **A plate you did not draw under a hand or a wing:** the region had no limit on that side, and the
  shell grew from that limb too. Cap it: `np.abs(y) - 33`.
- **The first hero's face in your hood:** cut his head off the body with `s.half` and cap the drape below it.
