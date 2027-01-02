# Recolouring: effects, materials, textures, icons

## A hero's effects

```
modkit recolor necrolyte 190,6,6 --out work/mod
modkit pack work/mod --out necro_red.vpk
modkit doctor necro_red.vpk
```

This rewrites the colours written in the hero's particles (`particles/units/heroes/hero_<hero>/`
and `particles/status_fx/status_effect_<hero>*`). Add an item's folder with
`--include particles/econ/items/<hero>/<item>/`.

It works in two passes. The first gives every colour the target's hue
and keeps its own saturation and brightness; the second scales saturation and brightness toward
the target. A single pass that rotates hues by one angle fails on heroes whose effects span
several hues: Necrophos' greens run from yellow-green to teal and came out purple and orange.
`--one-pass` exists for heroes with one hue. Colours with almost no saturation (white cores,
greys) stay as they are, which keeps the bright centres of effects bright.

Colours the recolour cannot reach. Tell the person which of these their hero has before you call
the mod done (for Necrophos: the Ghost Shroud ring and the status effect's colour warp):

- **Colours drawn in a texture.** A projected material (Necrophos' Ghost Shroud ring on the
  ground, `materials/particle/projected_spirit`) is a picture. `modkit open` the texture, `paint` it, `make` it:
  it goes back under its own name with its alpha and format kept.
- **Colour warps.** A status effect may colour the model through a shared 3D lookup texture
  (`colorwarp_morphling1` serves eleven effects). Do not repaint the shared one: point the status
  effect at a lookup that already has your colour (Bloodseeker's `colorwarp_rupture` is red).
  `modkit warp` does it:

  ```
  modkit find colorwarp --ext vtex_c
  modkit warp particles/status_fx/status_effect_necrolyte_spirit.vpcf_c materials/models/heroes/statuseffects/colorwarp_rupture.vtex --out work/mod
  ```
- **White particles over a coloured picture.** The effect sets no colour, so the recolour passes it by: `modkit open` its
  texture and `paint` that, under a name of your own when others use it.
- **The light an effect throws on the ground** (`C_OP_RenderDeferredLight`), often in an attack's root file. Look at
  the attack at night.
- **Gem colours** of arcanas, which the game sets at play time ([items-from-game.md](items-from-game.md)).

What the recolour can make worse, seen on red:

- **Additive overbright clips to orange.** An additive renderer drawn at x3-x4 brightness over
  itself pushes red past white, with green rising first. Lower the overbright (x1.2-2), and remove
  the small green component from colours (184,44,44 drifts orange when clipped).
- **Additive red on green grass looks yellow.** Thin or remove wide additive haze layers.
- **MOD2X renderers multiply what is under them by twice their colour.** Pure red there zeroes the
  green and blue of the ground and fills the screen with red fog. `modkit recolor` keeps every
  channel of those particles at 30% of the strongest and says how many it lifted; a recolour made
  another way has to do the same.
- **Switching an additive layer to alpha blending** drew black squares: the textures have no alpha.

## Effects of your own: new particles, an immortal's version, other models in an effect

A recolour keeps Valve's shapes. For new ones (sparks on a cast, lights round a weapon, other
objects in a vortex) you write or swap particles. `modkit open <effect>.vpcf_c` gives the text, `modkit make`
turns it back. Effects written from nothing are easier with a script: [effects.md](effects.md). The same rule holds as for files:
the game starts only effects it knows.

- **Hang yours as children of an effect the game starts.** An ability's own top-level effect, or the
  hero's ambient, which always runs. Open the top-level file, add your `m_ChildRef`s to its `m_Children`,
  and put your own files beside it under any name. A child gets the parent's control points: an
  ability's effect may put the hero on CP1, not CP0; read the parent's operators for the number.
- **Write them the way Valve's current files are written.** Open one of Valve's recent effects
  (`m_nBehaviorVersion = 12`) and copy its operators. Old and new forms live side by side there:
  `C_INIT_CreateWithinSphere` with `m_nControlPointNumber`, and `C_INIT_CreateWithinSphereTransform` with
  `m_TransformInput = { m_nType = "PT_TYPE_CONTROL_POINT" m_nControlPoint = N }` and float inputs
  (`{ m_nType = "PF_TYPE_LITERAL" m_flLiteralValue = 40.0 }`). `make` keeps either as you wrote it. Do not mix the fields of
  one with the class of the other. A class the game has dropped (`C_INIT_RandomLifeTime`) makes the whole effect an
  `invalid particle definition`. Valve's own compiler is stricter: [workshop-tools.md](workshop-tools.md).
  `C_INIT_CreateOnModel` with `m_HitboxSetName` (a hero's sets: `default`, `hands`, `head`,
  `feet`...) spawns on the hero's body or hands.
- **Check every new effect in the game's log.** `console.log` names each one the game refused.
- **Bursts for a cast, not a stream.** A continuous emitter in a child of an ability's charge effect
  runs as long as that effect does, and left particles lying round the hero after the cast. Give a cast
  an instantaneous emitter, short lives and few particles.
- **An item's version for every player.** `modkit copy` the immortal's top-level effect for the ability
  to the plain effect's name; its children stay at their own paths. Recolour them
  with `--include particles/econ/items/<hero>/<item>/` and ship them too. Items' top-level files often
  hold no colour of their own, so the recolour skips them: take those from pak01.
- **Other objects in an effect.** A `C_OP_RenderModels` child draws `m_ModelList`'s models: swap
  `m_model` for any model in the game, drop its `m_hOverrideMaterial` (it would dress the new model
  in the old one's material), set `m_bAnimated = false` when the new model has not got the clip
  named in `m_ActivityName`, and scale it with the particle radius (`C_INIT_InitFloat`,
  `m_nOutputField = 3`): a model drawn at the old model's size and number can hide the hero and the
  effect that says which ability it is.
- **A model in an effect that has its own skeleton and clips** (a chain that tightens and breaks): `mesh` your
  model into that file and its clips stay.

## Materials: body, weapon, hiding a part

```
modkit material materials/models/heroes/axe/axe_body_color.vmat         # its textures and numbers
modkit open materials/models/heroes/axe/axe_body_color_psd_dc021791.vtex_c --out work/src
modkit paint work/src --tint 255,190,0 --out work/src                 # or edit the png
modkit make work/src --out work/mod
```

A texture put back under its own name changes every material that uses it. When others share it, give it
a name of your own and point one material at it: `modkit material <vmat> --texture g_tColor=materials/mine/gold.vtex
--out work/mod`. `modkit repoint` gives a model another material.

| In `hero.vfx` | Use |
|---|---|
| `g_tColor` | the colour map |
| `g_tNormal` | relief |
| `g_tMasks1` | red: detail, green: diffuse warp, blue: metalness, alpha: self-illumination |
| `g_tMasks2` | red: specular, green: rim light, blue: how far the base colour tints the specular, alpha: exponent |
| `g_flSpecularExponent`, `g_flSpecularScale`, `g_flRimLightScale`, `g_vRimLightColor` | shine and rim light |
| `g_tCubeMap`, `g_flCubeMapScalar` with `F_SPECULAR_CUBE_MAP` | what metal mirrors, and how much |

The `F_` switches choose a shader and cannot be turned on in a compiled material that lacks them: start from
another material of the game that has them (`--as <your path>`).

**Gold, ice, jade.** A tint alone looks like paint. Raise the contrast, lift the metal mask and give the
material a cube map: full metal with nothing to mirror is black (a crown was, until its gold became a colour with a
highlight and no metal). `--tint` keeps light and shadow; look at the result and push `--contrast` until the highlights
separate.

**Hiding the default item of a slot:** `modkit empty <the slot's model>`. **Hiding part of the body** (the head
under your mask): black out, in the body's translucency map, the texels of the triangles that belong to that
part (`scripts/uv_cut.py`), or replace the body's mesh ([custom-models.md](custom-models.md)). The cut shows only when `modkit
material <the body's vmat>` lists `F_ALPHA_TEST = 1`, and it stays a hole when the player wears another set.

**A surface that flows** (lava, a night sky, electricity): `F_DETAIL = 2` with a picture that creeps by itself,
`g_vDetailTexCoordOffset` driven by `time()`, shown where the detail mask lets it. Take a material of the game that has it
as the start; no bone or clip is needed. Some heroes have one already, and then a new mask moves it where you want it.
Materials to start from, with their speeds: [living-surfaces.md](living-surfaces.md).

**A body that turns pink or black under an effect** wears a material with a detail layer that the status effect
uses too. A material of your own without that layer cured it. It still needs `F_USE_HERO_EFFECTS_PROXY` and
`F_USE_STATUS_EFFECTS_PROXY`, or the ultimate's tint does not reach the hero at all.

## Ability icons

Icons are pictures in `panorama/images/spellicons/`: `open`, `paint`, `make` ([ui-pictures.md](ui-pictures.md)).
