# mm-render

The hero preview drawn through Vulkan with the shaders Dota 2 itself uses. It will replace the
three.js preview (`vendor/dota-loadout`, `renderer/catalog/preview3d/`). The item builder uses it
behind a switch. From the command line it draws a hero as the loadout page shows it.

## Decided

- One renderer for Windows, Linux and macOS, so Vulkan (MoltenVK on macOS) and no D3D11.
- The shaders come from the player's disk. Whoever wants the 3D view installs the free add-on:
  Steam, Dota 2, Properties, DLC, "Dota 2 - Vulkan support". We ship no file of Valve's, and no
  capture, texture or shader of theirs goes into this repository.
- `ash` (bare Vulkan) and no `wgpu`: Valve's shaders arrive with their own sets and bindings.
- Frames are drawn off screen and handed to the page as pixels. A native window over the WebView
  would cover the app's menus and break its scrolling.

## Files

| File | What it does |
|---|---|
| `crates/mm-render/src/vcs.rs` | One variant of a shader out of `shaders_vulkan_dir.vpk`, as SPIR-V |
| `crates/mm-render/src/tables.rs` | What a shader file says besides the code: switches, rules, variables, places |
| `crates/mm-render/src/material.rs` | A `.vmat_c` as its shader takes it: variant, constants, textures, samplers |
| `crates/mm-render/src/expression.rs` | The small programs that work out a constant |
| `crates/mm-render/src/texture.rs` | The mips of a `.vtex_c`, as the GPU stores them |
| `crates/mm-render/src/model.rs` | The meshes, draw calls and skeleton of a `.vmdl_c` |
| `crates/mm-render/src/animation.rs` | The sequences and clips inside a `.vmdl_c`, and the bones at a moment of one |
| `crates/mm-render/src/pose.rs` | The matrices the vertex shader takes, for a hero and for what it wears |
| `crates/mm-render/src/cloth.rs` | Capes, chains and tails: what the model says of them, and a step of their swing |
| `crates/mm-render/src/face.rs` | Faces: the shapes of a mesh, and what a clip's controllers make of them |
| `crates/mm-render/src/stage.rs` | The loadout's camera and light as the shaders take them |
| `crates/mm-render/src/spirv.rs` | Entry point, input locations and picture shapes of a compiled shader |
| `crates/mm-render/src/assembly.rs` | Models, poses and a stage into a scene |
| `crates/mm-render/src/states.rs` | How each variant blends, its depth and which side of a triangle shows |
| `crates/mm-render/src/library.rs` | The shader files read so far, kept between heroes |
| `crates/mm-render/src/loadout.rs` | A hero with its items, from the app's plan or by name, posed at a moment |
| `crates/mm-render/src/viewer.rs` | A hero kept on the GPU, a frame for each moment, turn, camera and size |
| `crates/mm-render/src/particle/` | Particle systems: what a `.vpcf_c` says, worked out step by step, and their cards as the game's `spritecard` shader takes them |
| `crates/mm-render/src/effects.rs` | The effects of everything worn: their control points, and their cards in the scene |
| `crates/mm-render/src/cards.rs` | Room for the cards of one renderer, and the shader variant that draws them |
| `crates/mm-render/src/backdrop.rs` | The painting behind a hero |
| `crates/mm-render/src/gems.rs` | Gems: the files of a set recoloured as they are read |
| `crates/mm-render/src/paint.rs` | The recolour window: textures, masks and particles repainted as they are read |
| `crates/mm-render/src/prop.rs` | A model of the world or an effect alone, with a camera that has all of it in sight |
| `crates/mm-render/src/scene.rs` | What to draw: buffers, pictures, shaders, draw calls |
| `crates/mm-render/src/gpu.rs` | The device, its memory, running commands |
| `crates/mm-render/src/renderer.rs` | A scene loaded once, `set_buffer` to move things, `render` for the pixels |
| `crates/mm-render/src/main.rs`, `crates/mm-render/src/replay.rs` | The command line: draw a hero, repeat a captured frame and compare it |

## Where it stands

On 2026-12-12 we captured the Tidehunter loadout screen and repeated its nine draws: ground, body,
items, particles. All 573,105 drawn pixels matched the game's, byte for byte, on an RTX 4060.

The same hero built from the game's files takes seven of those draws: ground, body, four items.
Against the game's 556,223 pixels, 96.05% are equal and 99.93% lie within 1 of 255. For that check
the test puts the hanging fish and hook where the game had them: where they swing to depends on what
the hero did before the frame.

All 129 heroes open with their items and effects (`tests/heroes.rs`).

| | Frame, with the copy back to the CPU (debug build) |
|---|---|
| 1920x1080 | 2.1 ms |
| 678x418 | 0.4 ms |

The Khronos validation layer reports no errors, with synchronization checks on. SwiftShader, a
software driver, draws the same picture with highlights up to 64 of 255 off; we have not found out
why. Nobody has run it on AMD, Intel, Linux or macOS.

## How the game's shader files work

`shaders/vfx/<name>_vulkan_50_{vs,ps}.vcs` in `dota/shaders_vulkan_dir.vpk` (some in `core/`) is a
Source 2 resource with zstd frames after it.

- DATA lists the switches. A variant's number is the sum of value times weight, once for the static
  switches and once for the dynamic ones.
- The zstd dictionary (id 626914146 today) lies inside `bin/win64/materialsystem2.dll`. `vcs.rs`
  looks it up by the id the frame names, so a new dictionary after a patch is found too.
- An unpacked frame holds, per shader: `u32` kind, `u32` length, SPIR-V 1.5, then about 350 bytes
  nobody here needs: DATA names the registers too.

What the `hero` shader expects:

| Set, binding | Contents |
|---|---|
| 0, 0 and 1, 0 | Material constants of the vertex (240 bytes) and pixel (288) shader |
| 3, 0 | Light: direction at 0, colour at 16, the shadow matrix at 192 (320 bytes) |
| 3, 1 | View: view-projection at 0, camera position at 416, direction at 448 (640 bytes) |
| 3, 2 | Per layer, 16 bytes |
| 3, 30 | Bones, a 3x4 matrix each. The first entry of an instance holds its scale, the second its place in the faces |
| 3, 40 | Instances, 32 bytes each: tint, then the bone offset in the low 24 bits |
| 0, 33 | Faces, for `D_MORPH`: what to add to each vertex. View holds its size at 480 |
| 1, 30 to 34 | Colour, fresnel warp (32), masks. Masks are read without sRGB |
| 3, 32 | Shadow map, 1x1 on the loadout screen |

Vertices: position, uv (half floats or snorm16), packed normal and tangent, four bone numbers, four
weights, the instance number, and the morph number where there is one.

## How the game's materials work

`Material::program` turns a material into one stage of a draw. On seven draws of the capture (the
hero, four items, the pedestal) it gave the game's SPIR-V, constants, texture bytes and samplers.
It also builds both stages of every hero and item material, 31,176 in all.

- A static switch `S_...` follows a material switch `F_...`, by its place in the list of
  `<name>_vulkan_50_features.vcs`. The caller sets the rest: `S_MODE_FORWARD=1`,
  `S_SHADER_QUALITY` (0 in the capture) and the `D_...` ones. `settle` in `tables.rs` then turns
  off what the shader's rules forbid.
- `m_indexAndRegisterOffsetArray` of a variant places its variables. An entry holds the descriptor
  set in the top 4 bits, the variable in the next 12, and the register in the low 16. For a
  constant the register is its offset in floats; texture slot n is binding 30 + n, sampler slot n
  is binding 14 + n. Constants sit in binding 0 of set 0 (vertex) and set 1 (pixel).
- A constant comes from the material, the shader's default, an expression over both, or the game's
  code under a name such as `$cloakfactor`. Code names go into `Frame::values`. The expressions read
  features, parameters and code names; the last two by `attribute_token`.
- The low bit of a texture's `m_nTypeSpecificBits` asks for sRGB.

## How the game's models work

`model.rs` reads the 19,170 models of `dota/pak01_dir.vpk`. The buffers of the captured hero, its
four items and the pedestal came from these files, and we compared them.

- CTRL `embedded_meshes` names the blocks of each mesh. New models give every buffer a block of its
  own (MVTX, MIDX); most still have one VBIB block for all. Both are packed with meshopt. Older
  models built before KV3 describe their `DATA` structs with an `NTRO` block (`mm_core::ntro::read_data`
  turns NTRO into the same KV3 tree) and keep their geometry, animations, physics and faces in
  external `.vmesh_c`, `.vagrp_c`, `.vanim_c`, `.vseq_c`, `.vphys_c` and `.vmorf_c` files.
- The GPU gets the vertex bytes of the file. The game repacks one field as it loads: `NORMAL` as
  four bytes (DXGI format 28) turns into 32 bits (format 42). `pack_frame` does the same. On 1,411
  captured vertices it gave the game's number for 1,360 and came within one step of it for 35 more.
- A bone number in a vertex counts within the mesh. `m_remappingTable` in DATA turns it into a bone
  of the model, with -1 for bones that the model dropped.

## How a frame comes together

- **Pose.** A clip gives each bone a stand within its parent. A worn item takes the hero's bones by
  name and keeps its own for the rest. The whole model is then scaled by the hero's `LoadoutScale`.
  The pedestal stays at 1. Bones of the capture came out within 0.02 units.
  Some bodies have no clips and name a model that does (`m_refAnimIncludeModels`): the sets of Tiny.
  `m_refAnimGroups` is empty in stock heroes and items, but older mods use it for external `.vagrp_c`,
  `.vanim_c` and `.vseq_c` files (`Animations::read_with`).
- **Cloth.** `m_pFeModel` in the `PHYS` block holds nodes and the rules between them. `cloth.rs` takes
  them through the game's own steps, 60 a second, read from `vphysics2.dll`. The hook hangs within a
  unit of the captured one at its first link and about seven at the second. A frame that does not
  follow the one before starts with the cloth settled, so the same moment gives the same picture.
- **Faces.** The `MRPH` block of a mesh names its shapes; their vertex offsets lie in a picture,
  `..._vmorf.vtex`. A clip moves controllers (`MorphChannel`), and `m_FlexRules` turn those into the
  weights of the shapes. `face.rs` adds the weighted shapes up into one half-float picture, places on
  the left and normals on the right, and the vertex shader reads the pixel with the vertex's number.
  Numbers run on from one vertex buffer of a mesh to the next. Tidehunter's face is at rest in the
  capture, so no captured frame has confirmed a moving one.
- **Camera and light** come from the hero's entry in `scripts/npc/portraits_full_body_loadout.txt`,
  with client.dll's defaults for what it leaves out. Colours turn from sRGB into linear light;
  `r_dota_shadow_ambient_light` (1.5) multiplies the ambient scale and the ground shadow scale.
  Angles are pitch, yaw, roll. `PortraitAmbientDirection` is a vector.
- **Vertex inputs.** A variant lists the fields it takes (`m_vsInputSignatureArray`) and its SPIR-V
  lists locations, with no link between them. The shaders number the fields in one fixed order, so
  `rank` in `assembly.rs` sorts the first list and pairs it with the second. The ground's shader
  `multiblend` breaks that order.
- **Switches** the mesh decides: `D_BLEND_WEIGHT_COUNT` is `m_nBoneWeightCount` of its skeleton,
  `D_COMPRESSED_NORMALS_AND_TANGENTS` says the normal is packed in 32 bits.
- **Blending**, depth and which side shows come from the shader's files, per variant: `states.rs`.
  `hero` and `spritecard` keep them in `..._psrs.vcs`, the others in the pixel shader's own file.
  Most variants have the state packed into `m_dynamicComboRenderState`. Where the material or the
  game's code has a say, `m_dynamicComboVarsRef` lists variables that go over it (`SrcBlend`,
  `DepthWriteEnable`), and some are programs. An additive part of `hero` goes over as ONE, ONE and
  one of `cables` as SRC_ALPHA, ONE; `refract` always blends. Parts that blend are drawn last.

- **Mesh groups.** A model without groups has 0 in every mask and draws all its meshes. For a dressed
  hero the app's plan names the meshes to hide.
- **Smooth edges.** The game draws the loadout with one sample a pixel. `Viewer` asks for four.

## How the game's particles work

`mm-core` reads an effect's file with its children (`particle_spec::particle_def`), and
`particle::Effect` runs it: emitters, initializers, operators, forces, constraints, control points.
The rules come from `vendor/dota-loadout/src/fx.js`.

The heroes and what they wear start 2,346 effects of 26,645 systems. The test in
`crates/mm-render/tests/particles.rs` runs each for two seconds and lists the classes and values
`Effect` skips. None of them sits in more than one system of a hundred.

`m_hSnapshot` names a `.vsnap` file: points with a colour, a size and up to four bones each. The bones
are those of the model the effect sits on, so a point of an item's snapshot follows the item's own
bone first and the hero's bone of that name second. Some items were turned after their snapshot was
made (Nether Lord's Hat). `Body::made_on_item` counts how many points lie on the item's mesh in either
rest pose and takes the better one. `m_bCopyColor` and `m_bCopyAlpha` give the
particle the colour and alpha of its point.

`particle/card.rs` draws sprites, trails and ropes with the game's `spritecard` shader. It leaves out,
and counts in `Viewer::undrawn`, cards that only add to the bloom. There is no bloom pass.

It leaves out projected pictures (`C_OP_RenderProjected`) without counting them, because the game does
not show them on the page of a hero either. Their shader, `projected_dota`, finds the ground by the
depth and the normals of a deferred pass, and that page has no such pass. A screenshot of Enigma's
items in the game shows bare ground where the picture would lie.

`blob.rs` draws the slime of Rubick's staff (`C_OP_RenderBlobs`). The game finds its surface on the GPU,
in `implicit_surface`; we march the same cubes on the CPU, with the field read off that shader: a
particle adds `(0.5 - r^2 / 2R^2)^2` out to its cutoff radius `R`, and the surface lies where the field
equals that of one particle at its render radius.

A card that bends what is behind it reads a copy of the picture so far. `Resource::Behind` names that
copy, and `Renderer::render` ends its pass before such a draw, copies, and goes on in a second pass.
The blur such a card may ask for (`m_nRefractBlurRadius`) does nothing: Valve compiled the same pixel
shader with `S_REFRACT_BLUR` on and off.

`cable.rs` draws cables, the tubes strung through a chain of particles, with the game's `cables`
shader. Bex's saliva and Enigma use them. Its renderer moves and repeats
the texture round the cable and along it (`ColorMapParams`, `NormalMapParams` of the shader), and
`m_MaterialFloatVars` go into the material's constants.

Lights born as particles are not missing. Their shader, `deferred_local_light`, reads three screen
pictures of a deferred pass, and the loadout draws its hero forward: that variant of `hero` takes one
light, the global one. We read this off the shaders' inputs, not off a capture.

`flock.rs` draws the particles that are models: butterflies, stones, crystals. One draw of a mesh
shows every particle of a system, and its bones and colours lie in buffers of its own. Each particle
plays its model's sequence at `m_flAnimationRate` frames a second, times the field
`m_nAnimationScaleField` names when `m_bScaleAnimationRate` is set. `m_MaterialVars` feed the
material's constant buffers per draw from the first drawn particle (constants are shared across
instances in one draw; dynamic texture parameters are not read). A model whose
body groups are all empty until a particle names one (Earthshaker's TI9 rocks) shows its first. The cloth of such models and their faces are
left out.

## Drawing a hero

```
mm-render hero "<...>/dota 2 beta/game" npc_dota_hero_axe out.png [--at <seconds>] [--item models/....vmdl] ...
mm-render worn "<...>/dota 2 beta/game" npc_dota_hero_axe out.png [--at <seconds>] [--pick <slot>=<item>] [--beside all] [--mod <pak>] ...
mm-render prop "<...>/dota 2 beta/game" models/....vmdl out.png [--turn <radians>] [--at <seconds>]
```

`worn` dresses the hero as the item builder does. `--mod` lays a mod's pak over the game's files. `prop` draws one model alone and lists its meshes.

Some items are not worn: Warlock's golem, Broodmother's spiders, Juggernaut's ward, the form Lone
Druid turns into. `hero_companions::beside` in mm-core finds whom an item changes, and `dress` stands
them next to the hero and moves the camera back until all of them are in sight. `--beside all` adds
the hero's other creatures and forms in their stock looks, as the app's button does.

To try on every item of every hero in each of its styles:

```
MM_TEST_GAME="<...>/dota 2 beta/game" MM_WARDROBE=<folder> cargo test --release -p mm-render --test wardrobe -- --ignored --nocapture
```

The report has a line for each look: whether it opened, which models the game does not have, and how
much of the picture it changes. The second style of Huskar's Winter Hunting set names five models
Valve never shipped.

## Repeating a frame

```
mm-render replay <bundle folder> out.png [--until <event>] [--size WxH]
mm-render shader "<...>/dota 2 beta/game" hero vs out.spv S_MODE_FORWARD=1 D_BLEND_WEIGHT_COUNT=4
```

To make a bundle, start Dota under RenderDoc with `-vulkan -insecure`, open a loadout, capture a
frame, find the hero's draws, then:

```
RD_IN=<frame.rdc> RD_OUT=<bundle folder> RD_EIDS=642,644,675 qrenderdoc.exe --python tools/re/rd_bundle.py
```

`--until` stops after a draw and compares with the game's picture at that moment, which points at
the draw that went wrong. For validation set `VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation`.

Test the shader reader on your own game with
`MM_TEST_GAME="<...>/dota 2 beta/game" cargo test -p mm-render`. Without the variable it skips.
Add `MM_TEST_CAPTURE=<bundle folder>` to compare the materials and the whole frame with a capture of
Tidehunter's loadout, and `--release -- --ignored` to go through the game's materials, heroes and
animations.

## In the app

`gpui/app/src/pages/hero3d.rs` holds the GPU on a thread of its own and one open `Viewer`; the window
asks it for a frame and puts the pixels on the stage. The item builder, the recolour window, the
effects editor and the window of a catalog mod share it. Without the game's free add-on "Vulkan
support" the stage says what to install.

A texture of a mod may hold a whole PNG in place of its pixels (format 16); `texture.rs` reads it. A mod
may also carry copies of the game's own files. `ModFiles::replaces` compares the bytes, and a copy counts
as no change: the stage looks at what a mod replaces to choose which creatures to put beside the hero.

## What is left

1. The map of a terrain mod, and "My map".
2. AMD and Intel cards, Linux, macOS.
