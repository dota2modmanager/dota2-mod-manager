# Reading the game's numbers

The renderer matches the game by reading the game's own data instead of tuning by eye. This page
lists where each kind of number lives and the tools that read it. The game's files are only read.
The app never writes outside its write jail, and these tools never write into the game folder.

## Tools

| Tool | Use |
| --- | --- |
| [ValveResourceFormat](https://github.com/ValveResourceFormat/ValveResourceFormat) CLI (`Source2Viewer-CLI`) | lists and extracts VPK entries, dumps compiled resources as text, exports models and the map to glTF |
| [RenderDoc](https://renderdoc.org/) | captures a frame of the game, giving the draw calls, textures, constant buffers and shader inputs of one pixel |
| VConsole2 over TCP (`tools/live/dota/lab.py say`) | the game's console without focus: cvars, camera, world layers, screenshots |
| `mm-render map ... --pick x,y` / the window's Ctrl+click | the material, draw and game point under a pixel of our frame |
| `tools/live/ents.py` | the map's entities near a game point |
| `tools/live/sheet.py` | several shots in one captioned picture, for comparing |

The game folder below is `<game>` (`.../steamapps/common/dota 2 beta/game`).

## VPK contents

```
Source2Viewer-CLI -i "<game>/dota/pak01_dir.vpk" --vpk_list > pak01.txt              # every path in the archive
Source2Viewer-CLI -i "<game>/dota/pak01_dir.vpk" -f <path>_c -o out                   # one compiled file, as is
Source2Viewer-CLI -i "<game>/dota/pak01_dir.vpk" -f <path>_c -o out -d                # decompiled (png, vmat, glb ...)
Source2Viewer-CLI -i out/<path>_c -a                                                  # a compiled file as text
```

The map lives in `<game>/dota/maps/dota.vpk`, everything else in `pak01_dir.vpk`. A file in the
map's archive wins over pak01's.

## The map

- **World geometry and props**: `maps/dota/world.vwrld_c` exported to glTF with materials
  (`map_scene::export_args`). `--gltf_export_animations --gltf_animation_list <none>` keeps
  skinned props' bones without their clips.
- **Per-copy tints and world layers**: the world node (`maps/dota/worldnodes/n0.vwnod_c`),
  read by `map_scene::instance_tints` and `model_layers`.
- **Entities**: `maps/dota/entities/*.vents_c`, dumped with `-a` and searched with `ents.py`. They
  hold the shops, outposts (`npc_dota_watch_tower`), small lights
  (`env_deferred_light_client_only`: colour, intensity, radius), placed particle systems
  (`dota_world_particle_system`), each model's `DefaultAnim` and the global light
  (`env_global_light`: cloud texture, sun).
- **A model's material sets**: the `.vmdl_c`'s `m_materialGroups` (`model_skin::model_skin_materials`).
- **A model's animations**: `-d --gltf_export_format glb --gltf_export_animations` on the `.vmdl_c`.

## Materials

A `.vmat_c` dumped with `-a` gives the shader, its `F_*` feature flags (`F_PAINT_VERTEX_COLORS`,
`F_SCROLL_UV`, `F_TINT_MASK`, ...), the float and vector parameters and the texture paths.
`loadout_material::read_loadout_material` reads the same in code. The textures export as PNG with
`-d`.

## Shaders

Compiled shaders are in `<game>/dota/shaders_pc_dir.vpk` (`shaders/vfx/<name>_pc_50_*.vcs`).
`Source2Viewer-CLI -i <file>.vcs -b DATA` dumps their metadata: static and dynamic combos, the
variables a material feeds and their default values. The bytecode of one combo, disassembled, shows
the exact formula a feature uses.

## A frame of the game

For a constant that neither the material nor the shader's defaults give (fog, the sun's colour as
lit, tone-map numbers), capture a frame with RenderDoc, pick the pixel and read the draw's constant
buffers and textures. Steam starts the game, and RenderDoc attaches to `dota2.exe` before its first
frame.

## Reference shots

`tools/live/dota/lab.py spot` takes a clean shot of a game point. `tools/live/dota/ours.sh` renders the
same point with our CLI, and `sheet.py` puts the two together. The README in `tools/live` has the
setup.

## Coordinates

Game units are inches. The scene is in metres: +x north, +y up, +z east. Game x = scene z / 0.0254,
and game y = scene x / 0.0254.
