# Recolouring: effects, materials, textures, icons

## A hero's effects

```
npm run modkit -- recolor necrolyte 190,6,6 --out work/mod
npm run modkit -- pack work/mod --out necro_red.vpk
npm run doctor -- necro_red.vpk
```

Work in `work/` at the repo root: git ignores it. This rewrites the colours written in the hero's particles (`particles/units/heroes/hero_<hero>/`
and `particles/status_fx/status_effect_<hero>*`). Add an item's folder with
`--include particles/econ/items/<hero>/<item>/`.

It works in two passes (`shade` in `crates/mm-core/src/looks/recolor.rs`). The first gives every colour the target's hue
and keeps its own saturation and brightness; the second scales saturation and brightness toward
the target. A single pass that rotates hues by one angle fails on heroes whose effects span
several hues: Necrophos' greens run from yellow-green to teal and came out purple and orange.
`--one-pass` exists for heroes with one hue. Colours with almost no saturation (white cores,
greys) stay as they are, which keeps the bright centres of effects bright.

Colours the recolour cannot reach. Tell the person which of these their hero has before you call
the mod done (for Necrophos: the Ghost Shroud ring and the status effect's colour warp):

- **Colours drawn in a texture.** A projected material (Necrophos' Ghost Shroud ring on the
  ground, `materials/particle/projected_spirit`) is a picture. Recolour the decompiled PNG (keep
  the brightness, change the hue) and compile it under the texture's own name through a `.vtex`
  source with DXT5 and all four channels (below). A `.vmat` of your own pointing at a PNG loses the
  alpha, and the ring becomes a square on the ground.
- **Colour warps.** A status effect may colour the model through a shared 3D lookup texture
  (`colorwarp_morphling1` serves eleven effects). Do not repaint the shared one: point the status
  effect at a lookup that already has your colour (Bloodseeker's `colorwarp_rupture` is red).
  `modkit warp` does it in the compiled file, with no compile and nothing written into the game:

  ```
  npm run modkit -- find colorwarp --ext vtex_c
  npm run modkit -- warp particles/status_fx/status_effect_necrolyte_spirit.vpcf_c materials/models/heroes/statuseffects/colorwarp_rupture.vtex --out work/mod
  ```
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
objects in a vortex) you write or swap particles, and the same rule holds as for files: the game
starts only effects it knows.

- **Hang yours as children of an effect the game starts.** An ability's own top-level effect (find
  them: decompile `particles/units/heroes/hero_<hero>/` and keep the ones no other file names), or
  the hero's ambient, which always runs. Copy the top-level file, add your `m_ChildRef`s to its
  `m_Children`, compile it under its own name. A child gets the parent's control points: an
  ability's effect may put the hero on CP1, not CP0; read the parent's operators for the number.
- **Write them the way Valve's current files are written.** Decompile one of Valve's recent effects
  (`m_nBehaviorVersion = 12`) and copy its operators. `C_INIT_CreateWithinSphere` is the old class:
  it still compiles, with no word from the compiler, and in the game every effect using it is
  `Attempting to use invalid particle definition` in `console.log`. Use
  `C_INIT_CreateWithinSphereTransform` with `m_TransformInput = { m_nControlPoint = N }` and the
  radius and speed as float inputs (`{ m_nType = "PF_TYPE_LITERAL" m_flLiteralValue = 40.0 }`).
  `C_INIT_CreateOnModel` with `m_HitboxSetName` (a hero's sets: `default`, `hands`, `head`,
  `feet`...) spawns on the hero's body or hands.
- **Check every new effect in the game's log.** A decompile of your compiled file that still shows
  unknown fields (`m_nOpEndCapState = ""` and the rest of an operator's defaults spelled out) means
  the compiler did not know the class. The bench's `console.log` is the proof either way.
- **Bursts for a cast, not a stream.** A continuous emitter in a child of an ability's charge effect
  runs as long as that effect does, and left particles lying round the hero after the cast. Give a cast
  an instantaneous emitter, short lives and few particles.
- **A one-shot effect is never destroyed for you.** The game starts a cast's effect and lets it go.
  A `C_OP_ContinuousEmitter` in it, root or child, with no `m_flEmissionDuration` then emits for the
  rest of the match: rings stayed on the ground everywhere the ability had been cast. Read the stock
  root's emitters first (such effects use `C_OP_InstantaneousEmitter` only) and give every
  continuous emitter a duration. An effect the game ends itself (a toggle, a channel, an ambient)
  can stream.
- **Textures of your own.** Put a PNG in your addon with a `.vtex` beside it that names it, and point
  the renderer's `m_hTexture` at `materials/particle/<yours>/<name>.vtex`; `modkit compile` builds it.
- **Or write them from Python.** `scripts/particles.py` writes simple sprite systems and the `.vtex`,
  and refuses a stream that would never stop.
- **Start quiet.** Large additive sprites with a high overbright turn into white sheets on a bright
  map, and an ability stops reading. Begin small and dim, and judge it in the game.
- **An item's version for every player.** Decompile the immortal's top-level effect for the ability
  and compile it under the plain effect's name; its children stay at their own paths. Recolour them
  with `--include particles/econ/items/<hero>/<item>/` and ship them too. Items' top-level files often
  hold no colour of their own, so the recolour skips them: take those from pak01.
- **Other objects in an effect.** A `C_OP_RenderModels` child draws `m_ModelList`'s models: swap
  `m_model` for any model in the game, drop its `m_hOverrideMaterial` (it would dress the new model
  in the old one's material), set `m_bAnimated = false` when the new model has not got the clip
  named in `m_ActivityName`, and scale it with the particle radius (`C_INIT_InitFloat`,
  `m_nOutputField = 3`): a model drawn at the old model's size and number can hide the hero and the
  effect that says which ability it is.
- **A model in an effect that has its own skeleton and clips** (a chain that tightens and breaks):
  decompile it, build your mesh on its armature, and write the vmdl with `scripts/make_vmdl.py` in
  slot mode from that decompile. It keeps the skeleton and the AnimationList; copy the clips' DMX
  files to the paths the list names in your addon.
- **The radius is a model particle's scale.** In `C_OP_RenderModels` the particle's radius scales
  the model: a constant radius of 2.5 draws it 2.5 times its size. Size models in an effect there,
  not in the model.
- **Sprites when in doubt.** `C_OP_RenderTrails` and a flat ring renderer written by hand drew
  nothing in the game with no error; the same particles as `C_OP_RenderSprites` showed.

### Effects on an item, with no item behind them

A model can start effects of its own: the compiled model's key values hold a `particle_cfg_list`,
and the game runs every system listed there while the model is worn, with no entry in the item
table. Write it into the compiled `.vmdl_c` after the compile with the app's own writer,
`with_particles` in `crates/mm-core/src/models/model_particles.rs`. Inside such a system the control point driver with
`m_entityName = "self"` is the item and `"parent"` is the hero.

To spread an effect over the item itself (sparkles along a weapon), do what the app's item
builder does for unusual effects: give the model hitboxes over its own vertices
(`with_surface_hitboxes` in `crates/mm-core/src/models/model_hitboxes.rs`, a set named
`mm_surface` here), then
`C_INIT_CreateOnModel` with `m_HitboxSetName = "mm_surface"` and `C_OP_LockToBone`. The console
says "Hitbox indexing is incorrect for set mm_surface"; it works regardless. Effects placed by an
offset from an attachment instead drifted off the item and hung in the air. Take out what pins a
particle elsewhere (`C_OP_SnapshotSkinToBones`, `C_OP_SnapshotRigidSkinToBones`,
`C_OP_MovementRigidAttachToCP`, an older `C_OP_LockToBone`), except where the particle is a model
with a motion of its own: Crownfall's feathers keep their operators and take
`C_INIT_NormalAlignToCP` instead, or they never fly off. `particle_surface.rs` does all of it.

The item builder goes one step further (`crates/mm-core/src/schema/item_in_body.rs`): it sews an
item with an unusual into the hero's body model, the boxes as a set of that item alone
(`mm_fx_<token>`), and lists the effect on the body. Two items in one body each keep their own
set. The item's attachments go in renamed (`mm_<token>_<name>`) and its own particles are copied to
name them so (`m_attachmentName`, `m_entityName` `self`): under the old names they find the
body's point of the same name, and an arm's effect lands in the head. An item that moves by itself
(a clip other than its bind pose, or cloth), has morphs, is an arcana, or changes the hero's
motions, model or ability effects stays its own model and carries the effect there. Cloth moves only
in a match or the hero demo, never in the loadout: judge it there. A courier's effect (its system
under `particles/econ/courier/`) is not the item's at all: it goes as it is on the hero's body
and its mount, the way a courier wears it on its whole body.

modkit does it to a model after the compile and before the pack:

```
npm run modkit -- fx "<game>/dota_addons/<addon>/models/heroes/<hero>/<slot>.vmdl_c" particles/<yours>.vpcf
```

### Another hero's effect, borrowed

An arcana's ground effect or aura copied under your own names (rewrite every path inside the
files, children included) keeps its look, but read what drives it before you call it weak:

- **Emission from a control point the game sets only for that hero.** One arcana's ground frost
  emits by the hero's speed remapped into CP6 (`C_OP_RemapSpeedtoCP`, 250-500), so on a slower hero
  it barely showed, and standing it showed nothing. Remap from 0 with an output minimum, and set a
  control point the game will not set for your hero yourself, with
  `C_OP_SetSingleControlPointPosition` in the root's `m_PreEmissionOperators`.
- **More of it is two numbers.** Scale the emit rate and `m_nMaxParticles` together, or the budget
  caps the rate.
- **A part you do not want, without its motion lost.** Empty one system's `m_Renderers`: its
  particles still drive their children (an arc that carries flakes round the feet), and the arc
  itself is gone.
- **Widen it at the spawn.** The first `C_INIT_CreateWithinSphere...` radius sets how far it spreads;
  an aura sized for a slim hero lay hidden under a big one.

### Effects along a rope

A chain or a tether is a `C_OP_RenderRopes` system strung from one control point to another;
`C_INIT_CreateSequentialPath` and `C_OP_MaintainSequentialPath` keep its particles on the path,
and its `m_PreEmissionOperators` place the path's ends. To string lights along it, write a sprite
system with those same three parts copied from the rope's file, the same number of particles, and
add it to the rope's children. Recolour the rope and thin it with `m_flRadiusScale`. A projectile
drawn as a model (`C_OP_RenderModels`) spins with `C_OP_Spin`; its `m_nSpinRateDegrees` is the
turn per second.

## Materials: body, weapon, hiding a part

Decompile the hero's materials (`Source2Viewer-CLI ... -f materials/models/heroes/<hero>/ -d`).
A `.vmat` is text. Copy it into your addon at the **same path**, change what you need, compile.
Useful keys of `hero.vfx`:

| Key | Use |
|---|---|
| `TextureColor` | the colour map; point it at your PNG |
| `TextureSelfIllumMask`, `g_flSelfIllumScale` | glow |
| `g_vBloomColor`, `g_flBloomScale` | the glow's bloom colour; `[0 0 0 0]` turns a hero's bloom off |
| `g_flSpecularExponent`, `g_flSpecularScale`, `g_flRimLightScale`, `g_vRimLightColor` | shine and rim light |
| `TextureTranslucency` + `F_ALPHA_TEST 1` | cut parts away: black texels are not drawn |
| `F_DETAIL 0` | switches off an animated detail layer (Necrophos' robe pattern) |
| `F_MASKS_1 1` with `TextureDetailMask`, `TextureDiffuseWarpMask`, `TextureMetalnessMask` | the packed masks; give the ones you do not paint a black PNG |

Remove the `"Compiled Textures"` block of a decompiled vmat before compiling it, and copy every
PNG it names into the addon. With `F_MASKS_1` on and a mask missing, the game took a mask for
metal and drew it black.

**Hiding the default item of a slot:** its material with a black `TextureTranslucency` and
`F_ALPHA_TEST 1`. **Hiding part of the body** (the head under your own mask): black out, in the
body's translucency map, the texels of the triangles that belong to that part, and leave texels
other triangles share. `scripts/uv_cut.py` does it from the UV triangles: it cuts every texel
inside the part's triangles plus a margin into the empty space around them. A margin alone is not
enough: where two UV islands lie close, their margins cancel out and leave stray texels of the
hidden part, which showed in the game as a dotted line across the throat
([pitfalls.md](pitfalls.md)).

## Textures

Recolour a texture with Pillow: convert to HSV, set the hue of coloured pixels, keep value, push
saturation; leave greys. Keep the size and format. Write it into the addon at the path the vmat
names and compile. Do not ship textures you did not change.

The `.vtex` for rebuilding a game texture under its own name with alpha:

```
<!-- dmx encoding keyvalues2_noids 1 format vtex 1 -->
"CDmeVtex"
{
    "m_inputTextureArray" "element_array"
    [ "CDmeInputTexture" { "m_name" "string" "InputTexture0"  "m_fileName" "string" "<png path in the addon>"
        "m_colorSpace" "string" "srgb"  "m_typeString" "string" "2D" } ]
    "m_outputTypeString" "string" "2D"
    "m_outputFormat" "string" "DXT5"
    "m_textureOutputChannelArray" "element_array"
    [ "CDmeTextureOutputChannel" { "m_inputTextureArray" "string_array" [ "InputTexture0" ]
        "m_srcChannels" "string" "rgba"  "m_dstChannels" "string" "rgba"
        "m_mipAlgorithm" "CDmeImageProcessor" { "m_algorithm" "string" "Box" }
        "m_outputColorSpace" "string" "srgb" } ]
}
```

Save it as `<the game's texture path without _c>` (for example
`materials/particle/projected_spirit_psd_b02c45b.vtex`), compile, and pack with
`--keep <that path>_c`.

## Ability icons

Icons are pictures in `panorama/images/spellicons/`. Extract and decompile them, change the hue,
and compile through a stylesheet ([ui-pictures.md](ui-pictures.md)).
