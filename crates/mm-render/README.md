# mm-render

The hero preview drawn through Vulkan with the shaders Dota 2 itself uses. It will replace the
three.js preview (`vendor/dota-loadout`, `renderer/catalog/preview3d/`). The app does not call this
crate yet: it can repeat one captured frame, and nothing here opens a window.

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
| `crates/mm-render/src/scene.rs` | What to draw: buffers, pictures, shaders, draw calls |
| `crates/mm-render/src/gpu.rs` | The device, its memory, running commands |
| `crates/mm-render/src/renderer.rs` | A scene loaded once, `set_buffer` to move things, `render` for the pixels |
| `crates/mm-render/src/main.rs`, `crates/mm-render/src/replay.rs` | The command line: repeat a captured frame and compare it |

## Where it stands

On 2026-12-12 we captured the Tidehunter loadout screen and repeated its nine draws: ground, body,
items, particles. All 573,105 drawn pixels matched the game's, byte for byte, on an RTX 4060.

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
| 3, 30 | Bones, a 3x4 matrix each. The first entry of an instance holds its scale |
| 3, 40 | Instances, 32 bytes each: tint, then the bone offset in the low 24 bits |
| 0, 33 | Morph atlas, on models with a face |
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
  own (MVTX, MIDX); most still have one VBIB block for all. Both are packed with meshopt.
- The GPU gets the vertex bytes of the file. The game repacks one field as it loads: `NORMAL` as
  four bytes (DXGI format 28) turns into 32 bits (format 42). `pack_frame` does the same. On 1,411
  captured vertices it gave the game's number for 1,360 and came within one step of it for 35 more.
- A bone number in a vertex counts within the mesh. `m_remappingTable` in DATA turns it into a bone
  of the model, with -1 for bones that the model dropped.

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
Add `MM_TEST_CAPTURE=<bundle folder>` to compare the materials with a capture of Tidehunter's
loadout, and `--release -- --ignored` to build every material of the game.

## What is left

1. **Build the scene from game files** (the capture supplies it today). `mm-core` already reads
   resources, KV3, vertex buffers, textures and materials under `crates/mm-core/src/formats`.
   - `Model` into `Draw::streams` and `attributes`.
   - `Program` into `Draw::bindings`, with 1x1 pictures for the textures a material does not name.
   - The blend and depth state of translucent materials: `m_dynamicComboRenderState`, not read yet.
   - The skeleton and one pose into the bone buffer.
   - The loadout's camera and light, with the bundle's values as the reference.
   - Done when Tidehunter built this way matches the same capture.
2. **Show it in the app:** frames to the page at 60 a second at most, and only when something moved.
3. **The rest of the preview:** animations, attachments, particles, gems and recolours, then the map.
4. **Without the add-on:** tell the player what to install. three.js stays until this is ready.
5. Find `materialsystem2` on Linux and macOS, and try AMD and Intel cards.
