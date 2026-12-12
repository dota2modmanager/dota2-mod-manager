# Particles in the Vulkan renderer: handover

Delete this file in the PR that finishes the work.

## Where it stands

- Merged in #1162: `src/particle/` reads the game's particle systems and runs them.
  `tests/particles.rs` runs the effects of every hero item (26645 systems).
- This branch adds one thing: `mm_core::loadout_sheet` is public, so `mm-render` can read sprite sheets.
- Nothing draws the particles yet. No drawing code exists.

## What is left, in order

1. Draw particles with the game's `spritecard` shader (below).
2. Show them in the item builder through `src-tauri/src/render3d.rs`.
3. Look at Tiny with Anthozoan Assault, Shadow Fiend and Terrorblade in the window, and measure the frame rate.
4. Update the crate's README: it says "Nothing draws them yet".
5. Gems and recolours.
6. `paint/PaintModal.tsx`, `modal/ModStage.tsx`, `modal/PropStage.tsx`, the thumbnails
   (`model-thumb.ts`, `effect-thumb.ts`).
7. The map (`renderer/catalog/decor/map-*.ts`).
8. A hint to download the add-on for people who lack it.
9. Remove three.js.

Decisions Misha made: Vulkan only, through `ash`. No Valve files in the repository, decompiled
shaders included. The next release waits until the three.js preview is gone. The blue squares of
Anthozoan Assault in the three.js preview stay unfixed. A renderer or an option that is not
supported draws nothing and is counted in the test.

## What the items use

Counted over the systems of hero items:

| Renderer | Count | Layers (1 / 2 / 3) | Notes |
| --- | --- | --- | --- |
| RenderSprites | 17778 | 16653 / 789 / 329 | ADD 14018, MOD2X 299, HALF_BLEND_ADD 135; refracting 180 |
| RenderRopes | 8573 | 6922 / 1269 / 344 | ADD 5825, HALF_BLEND_ADD 201, MOD2X 51 |
| RenderTrails | 1454 | 1323 / 62 / 60 | ADD 850 |

Start with sprites of one layer. Leave out, and count: models, deferred lights, cables, blobs,
projected, refracting ones, LIGHTEN, and renderers that draw in the bloom pass alone.

## Planned shape of the code

- `particle/sheet.rs`: all texture sheets in one RGBA16 picture.
- `particle/card.rs`: a renderer's parameters to switches, constants, layers and instances.
- `particle/draw.rs`: the scene's draws, streams and bindings.
- `renderer.rs`: `set_instances(draw, n)`, skipping 0. `level_size` also needs R8, BC4, BC5, BC6H and B8G8R8A8.
- `viewer.rs`: update the effects and upload the instances in `frame`.
- A source file may have 1000 lines at most (`test/repo-shape.test.js`); `renderer.rs` has 880.

Sprites, ropes and trails are instanced quads: a corner stream, 6 indices, and 64 bytes an instance.
State: no culling, depth LESS_OR_EQUAL without writing, colour ONE / ONE_MINUS_SRC_ALPHA, alpha ONE / ONE.
MOD2X blends DST_COLOR / SRC_COLOR, alpha ZERO / ONE.

## The spritecard shader

Read off the Vulkan shaders and one frame captured in the loadout (Tidehunter, two particle draws).
"Seen" means the captured constants hold it. The rest is read from the shader code and is not checked.

### Variants in the captured frame

- Two layers, no sheet: VS `S_TEXTURE_LAYERS=1`. PS `S_TEXTURE_LAYERS=1`, `S_BLENDFRAMES_SEQ0=1`,
  `S_SATURATE_COLOR_PRE_ALPHA_BLEND=1`, `D_FASTPATH=1`.
- One layer with a sheet: VS `S_NUM_SEQUENCES_PER_PARTICLE=1`, `D_SUPPORT_FRAME_CROP=1`.
  PS `S_NUM_SEQUENCES_PER_PARTICLE=1` with the same last three.
- Trails and ropes: `S_DRAW_AS_TRAIL=1` in both stages. `S_PARTICLE_ORIENTATION` is 0 to 4 in the VS.

### Pixel constants, 320 bytes: binding 0 of set 0 in the vertex shader, of set 1 in the pixel shader

| Offset | Meaning | Seen |
| --- | --- | --- |
| 0 | x add-self, y overbright (colour x (x + y)); z, w soft edge | 0, 1, -1000, 1000 |
| 16 | blend control; w: 1 alpha blend, 0 additive, -1 colour not multiplied by alpha | 1, 1, 1, 0 |
| 32 | refraction | 1, 0, 1, 1 |
| 48 | z holds the flag bits below | |
| 64 | colour scale | 1, 1, 1, 1 |
| 96 | outline ranges | 1000, 0, 0, -1000 |
| 112 | HSV shift | 0, 0, 0, 1 |
| 128 | base layer: x alpha bias, y blend amount | 0, 1, 1, 1 |
| 144 | layer 1: x desaturation, y blend amount | 0.8, 1, 1, 1 |
| 160 | layer 2 | FLT_MAX, 1, 1, 1 |
| 176, 192 | layers 3, 4 | 0, 1, 1, 1 |
| 304 | two uints of texture flags | 0x101 with two layers, 0x1 with one |

HALF_BLEND_ADD at w = 0.5 is a guess.

Flag bits at 48.z: 0 clamps the base texture, 1 clamps layer 1, 7 alpha test, 12 and 13 multiply the
blend of the base and of layer 1 by the particle's value.

Texture flags, first uint: bits 0-3 channel mix of the base, 4-7 its blend mode, 8-11 and 12-15 the
same for layer 1. Second uint: bits 16-18 the UV mode of the base, 19-21 of layer 1 (0 plain, 1 zoom,
2 1D colour lookup, 3 distortion, 4 both).

- Channel mixes by number: RGB, RGBA, A, RGB_A, RGB_ALPHAMASK, RGB_RGBMASK, RGBA_RGBALPHA,
  A_RGBALPHA, RGB_A_RGBALPHA, R, G, B, RALPHA, GALPHA, BALPHA. The default is RGBA.
- Blend modes by number: multiply, multiply x2, replace, add, subtract, average, luminance.

### Vertex constants, set 0 binding 1, 288 bytes

| Offset | Meaning | Seen |
| --- | --- | --- |
| 0 | smallest size, fade start, fade end, largest size | 0, 1e8, 2e8, 5000 |
| 16 | x depth bias with its sign turned; w animation rate | -15, 0, 0, 0.1 |
| 32 | fade dots start and end; z > 0 turns the sizes on | 1, 2, 1, 1 |
| 48 | texel size controls | 0, 1, 0, 1 |
| 64 | U source and random bit 4, V source, flags, base rotation in radians | 0, 0, 256, pi |
| 80 | base layer: offset U, V, scale U, V | 0, 0, 1, 0.4 |
| 96 to 144 | layers 1 to 4, the same | 0, 0, 1, 1 |
| 160 | rotations of layers 1 to 4 | 0 |
| 176 | sheet picture: width, 1 / height, the texture's first row / height, its sequence count | 512, 1/3072, 0.13297, 6 |

Bits 8-11 of the flags at 64.z are 1 (so 256) when vertex colours go from sRGB to linear. With a
sheet, 64.w multiplies the animation rate in place of the rotation, and 0 counts as 1.

### A sprite's instance, 64 bytes

| Location | Format | Holds |
| --- | --- | --- |
| 0 | 2 floats, own stream | the corner, -1 to 1 |
| 1 | 4 floats | random id 0 to 1, extra value 1, age in seconds, extra value 2 |
| 2 | 4 floats | sequence, second sequence; only in variants with sequences |
| 3 | RGBA8 | colour and alpha |
| 4 | 3 floats | position |
| 5 | 4 floats | roll, yaw, pitch, radius |

### A trail's or rope's instance

Location 1 as above. 2: z is V at the start, w the extra value at the end. 3 and 10: colour and alpha
at the start and at the end. 4 to 7: four Catmull-Rom points with the radius in w; the card spans
points 5 to 6. 8: x is V at the end. 9: xy crop, zw 0 or 1 to flip.

### Sheets

Set 0 binding 30, RGBA16_UNORM, 512 wide, point sampler at set 0 binding 14. A sequence takes three
rows, and two pixels are one of 256 steps over the sequence:

- Row 0: x blend to the next frame at the start of the step, w at its end, z 1 when the sequence stops at its end.
- Row 1: first pixel the frame's rectangle, second pixel how much of the uncropped frame is kept.
- Row 2: first pixel the next frame's rectangle.

`mm_core::loadout_sheet` gives both rectangles: `crop` is the one to draw, `uv` the uncropped frame.

### Textures

Set 1 binding 31 is the base, 33 layer 1. Samplers: set 1 binding 15 wraps, 17 clamps. An enabled
layer with an empty definition uses `materials/particle/base_sprite.vtex` (seen).

### The captured draws

The two-layer draw is `particles/ui/dota_hud_loadout_pedestal_groundfog_soft.vpcf`, the fog of the
pedestal. Control point 1 gives its colour: 109, 153, 51 in this frame. The one-layer draw uses
`materials/particle/particle_flare_sheet.vtex`; its system was not found.

The capture holds Valve's files and stays off the repository. `tests/capture.rs` reads one from
`MM_TEST_CAPTURE`; `MM_TEST_GAME` points at `dota 2 beta/game`. The particle draws still need their
test, with the share of matching pixels written down.

## Control points

`vendor/dota-loadout/src/viewer.js` places them (drivers from `m_controlPointConfigurations`,
`placeCP`), and `vendor/dota-loadout/src/fx.js` has the maths of sprites, trails and ropes. On the
Rust side `mm-core` lists the effects of a dressed hero in `hero_preview_fx::preview_particles`,
which is still `pub(crate)`. Set `effect.world.points` and `effect.world.body` before each `update`.
