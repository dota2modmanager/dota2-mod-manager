# Models of your own

`modkit mesh` puts a model from Blender into the game's file for a slot, a hero's body, a mount, a
courier or a building. It keeps that file's skeleton, animations, hitboxes, attachment points and
physics, so your model moves with every clip the game has. Valve's compiler is not involved.

```
modkit open models/heroes/sniper/sniper.vmdl_c models/heroes/sniper/weapon.vmdl_c --clips --out work/src
blender -b --factory-startup --python rifle.py                        # writes out/rifle.glb
modkit mesh models/heroes/sniper/weapon.vmdl out/rifle.glb --out work/mod
modkit pack work/mod --out rifle.vpk
modkit look rifle.vpk --hero sniper --out rifle.png
```

Three finished models to read and copy from: [tractor.py](../examples/tractor.py),
[rifle.py](../examples/rifle.py) (its picture is drawn by `rifle_art.py`), [reaper.py](../examples/reaper.py), sculpted on the
hero's own body.

A whole set for a hero: read [hero-skins.md](hero-skins.md) first.

## 1. Pick the slot and measure it

`modkit find models/heroes/<hero>/ vmdl_c` lists the body and the default items. Your part takes the place
of one of them. The body itself is `<hero>.vmdl`; a few heroes have an old model beside the one in use, and
`modkit look --hero <hero>` prints the right one. `scripts/measure.py weights <glb>...` tells which bones each part hangs on:
the second weapon of a pair may lie in another slot's model. Then measure; x is forward, y left, z up, a hero is
120 to 250 high:

```
blender -b --factory-startup --python scripts/measure.py -- bones work/src/models/heroes/sniper/sniper.glb <clip>
blender -b --factory-startup --python scripts/measure.py -- hands <hero.glb> <weapon bone> <clip> <weapon.glb>
blender -b --factory-startup --python scripts/measure.py -- draw <slot.glb> slot.png left
```

- **The box of the model you replace** is your scale.
- **A weapon is drawn in its own space.** `hands` says where both hands are in it. Sniper's right hand
  holds at x -23, the left at x 27 to 34 and 20 to one side: the grip and the fore-end go there.
- **Which side hits?** For a hammer, a pan or an axe head, look at two moments of the attack (`modkit look --clip
  <attack> --seconds 0.3`, then 0.5) and turn the model so that its face leads the swing.
- **A bone is rarely where the clips hold it.** Disruptor's mount bone stands at z 124 in the file, and the
  idle clip lowers it and tips it nose down by 9 degrees. A tractor drawn level came out tilted in the
  game. Build level, then turn the finished pieces back by the tilt of the idle, as the last lines
  of `tractor.py` do.

## 2. Model it

**A body, armour, a creature, a blade: [sculpting.md](sculpting.md).** Shapes that melt into one another, plates grown
out of the hero, a dense mesh baked into a light one. Read it before you build anything a hero wears.

**A machine, a gun, a wheel, a lamp:** the plain pieces of `scripts/kit.py`, below.

## 2a. Plain pieces with kit.py

`scripts/kit.py` is a small modelling kit in the game's units. A script with it is easier to correct
than a saved scene: change a number, run it again in five seconds.

| Call | Makes |
|---|---|
| `paint(name, color, metal, rough, glow, grain, wear, bump)` | a surface; `image` and `frame` lay a picture over an area |
| `box`, `ball`, `tube(path, radius)` | the plain solids; radius can change along the path |
| `plate(outline, plane, near, far)` | a flat shape cut from a board: a stock, a side panel |
| `blade(spine, edge, thick)` | a sharpened sheet: a scythe, a feather, a claw |
| `lathe(profile, at, axis)` | a turned shape: a wheel, a shade, a knob |
| `loft(sections)` | a skin over outlines: a hood, a helmet, a car's bonnet |
| `cut(piece, *tools)` | holes |
| `mirror(*pieces)` | the other side, left bones to right ones |
| `bend(piece, move)`, `turn(move)` | every point of a piece, or the finished model, moved by a function |
| `joints(glb)` | where the hero's bones are, to build limbs along them |
| `cover(glb, where, out, mat)` | part of the hero's body pushed outwards: armour and cloth that bend with him |
| `load(glb, mat, bone)` | a model of the game, or one with a licence, as pieces |
| `preview(out, turns, at, tall)` | a picture from several sides in two seconds, before any texture |
| `stand_in(light, *fine)` | a light piece for the game, painted from detailed ones |
| `joint(name, at, parent)`, `attach(name, at, bone)` | a bone and an effect point of your own |
| `finish(out, size)` | joins it, bakes one texture with worn edges and shadows, writes the glb |

Work from big to small: the silhouette in three or four pieces, `measure.py draw` from the picture's
side, compare, correct, and only then bolts and seams. 2 000 to 12 000 triangles and one 1024 or 2048 texture
(`modkit mesh --size 2048`) per slot are enough at the game's distance.

A model made by hand or downloaded works too, as a glb in metres with Blender's usual axes: name its
vertex groups after the hero's bones, or hang all of it on one bone with `--bone <name>`.

## 3. Bones

- **Rigid parts hang on one bone** (`bone="head"`). Cloth and skin take the body's weights: `cover` keeps
  them, and for a mesh of your own use Blender's Data Transfer from the body, four weights a vertex.
- **A bone the slot's file does not have but the hero does** works: `mesh` takes it from the hero's body.
- **A bone nobody has** stands still on the ground under the hero. The tractor's wheels hang on
  `tractor_ground`, so they stay down while the body rocks. `mesh` prints a note for each such bone; a
  typo in a bone's name ends up there too, so read the notes.
- **Weapons may carry chains or ribbons** on bones of their own (Axe's `chain_*`). They vanish with the old mesh
  unless you build new ones on those bones or pass `--keep`.
- **Cloth bones** (`beard_*`, `cape_*`, `skirt_*` on many heroes) are moved by physics. Good for a cape, bad for a
  mask.

## 4. Replacing the whole body

Replace `<hero>.vmdl` and each slot that should change. Parts you do not replace keep their place, so
build for the slots that hide or show the body: the skeleton has its skull in the head slot and ribs
in the body. Open the hands: a fist has to close round the weapon where `hands` says it is. The face's
morphs go with the old mesh; the hero then talks with a still face.

To add to a slot and keep what is there, pass `--keep`. To empty a slot, `modkit empty <slot path>`. Never empty
the body: its meshes carry the hitboxes, and a hero without them cannot be clicked. `mesh` keeps them.

## 5. Materials

`mesh` turns the glb's own material into one of the game: colour, normal map, metalness, roughness and
emission each go where `hero.vfx` reads them, and metal gets a cube map to mirror. What to know:

- **Dark metal needs bright edges.** From the game's camera a steel plate is a grey patch until `wear`
  lights its edges. Use `wear` near 1 and a second, lighter metal for trims. Cast iron, gunmetal and old leather are the other case:
  metal 0.3, rough 0.6, wear 0.5, or they come out as chrome.
- **`glow` from 0.3 to 1** lights a part by itself: eyes, runes, a lamp.
- **The game's own material:** `--material <name in the glb>=<path.vmat>`. Gold, ice and lava from other items
  are a `modkit find` away.
- **Tuning afterwards:** `modkit material <the vmat mesh wrote>` lists the parameters, `--set` changes them.

## 6. Effects, sounds, pictures

A model mod feels finished with its effects in tune. Recolour the hero's ([recolor.md](recolor.md)), put an
item's effects under the plain names with `copy`, swap the attack sound ([sounds.md](sounds.md)) and draw icons
from a `look` picture ([ui-pictures.md](ui-pictures.md)). Effects bound to attachment points still find them, since the
slot's file keeps its own; an effect at the tip of the old weapon may need a weapon as long as that.

## 7. Cloth over the body, a head in a hood

These took the longest on a full Necrophos set:

- **Push a cloak out of the body by rays**, from the axis outward to the farthest hit plus a margin, then
  smooth. Shrinkwrap crumples it. Check which bones its weights took: arm bones drag the cloak along,
  so move arm weights to the clavicle and the spine.
- **The game draws no back faces.** An open hood or sleeve needs walls: `loft(..., ends=False)` gives them
  by `thick`. When the head leans back you look into the hood, so fill it.
- **Hide what you cover.** Cut the body's head out with its translucency map (`scripts/uv_cut.py`), or replace the
  body's mesh.
- **Pose it on a dozen clips** (idle, run, attack, each cast, death) with `modkit look --clip <name>` and look for
  skin coming through.

## What does not work

Jiggle bones and cloth physics on bones of your own, with `modkit` alone. Move such a part with a clip
([animations.md](animations.md)), hang it on one of the hero's cloth bones, or build that one slot with Valve's compiler
([workshop-tools.md](workshop-tools.md)).
