# The 3D map in the GPUI window: where it stands

The Electron app (5.x) draws the map's 3D view (Own map and Optimisation) with three.js, in
`renderer/catalog/decor/map-*.ts`. The GPUI window draws it with our own Vulkan renderer,
`crates/mm-render`, and the goal is the game's picture, matched by the game's own numbers. This
file says what works, what is next and how to work on it. The tools are described in
[tools/live/README.md](tools/live/README.md).

## Where the code is

| Part | File |
| --- | --- |
| The map's light copy: the toolchain's export of `maps/dota/world`, slimmed into `world-NN.glb` | `crates/mm-core/src/looks/map_scene.rs` (`LIGHT_FILE` names the cache version) |
| Material sets and swaps (world node swaps, outposts by side) | `crates/mm-core/src/looks/map_swaps.rs` |
| Skinned props stood in their idle frame (shopkeepers) | `crates/mm-core/src/looks/map_pose.rs` |
| The lawn's grass cards (`worldnodes/n0.vgrass`) | `crates/mm-core/src/looks/map_grass.rs` |
| The export run, outposts' sets and idle poses read from the game | `crates/mm-core/src/models/model_glb.rs` (`map_world_at`) |
| The viewer: draws, groups, darkness, water heights, small lights, live mode | `crates/mm-render/src/map.rs` (`MapViewer`, `MapShot`) |
| Zone light, clouds, tone map | `crates/mm-render/src/map_light.rs` |
| Shaders | `crates/mm-render/src/shaders/` (`light.glsl` shared; `map.*`, `ground.*`, `shadow.*`, `water.frag`) |
| The page in the window | `app/src/pages/hero3d.rs` (the map's stage, picks in live mode) |
| CLI frame without a window | `mm-render map <world.glb> <out.png> [--zoom] [--at n,e] [--size WxH] [--light] [--game <dir> --weather <key> --seconds <t>] [--hide <word>] [--pick x,y]` |

Scene axes are metres: +x north, +y up, +z east. Game x = scene z / 0.0254, game y = scene x /
0.0254.

## Done

- The world drawn as one scene: meshes baked by material, repeated ones drawn as copies. It
  opens in about 1.2 s on the 3D worker, and a frame takes 3.3-3.7 ms at 1280x720.
- Optimisation groups hide what the game would hide. Dusk and dark modes. Four ground layers of
  Own map.
- The zones' light with clouds and the game's tone map. A sun shadow (4096², redrawn only when
  the sun turns). Water from a water height map, with the river bed tinted under it and the
  waves' highlight.
- Checked against the game point by point (Dota run beside the window):
  - world layers from `m_sceneObjectLayerIndices`, so the bases' destruction layers no longer
    flicker over the roads;
  - painted vertex colours (`F_PAINT_VERTEX_COLORS`) as `COLOR_0`;
  - a skinned copy's materials one for one (the Dire lotus pool);
  - riverflow under the water;
  - glow, tint mask and scroll materials;
  - the map's small lights (`env_deferred_light_client_only`, the 48 nearest);
  - outposts in their side's material set;
  - overlays (`F_OVERLAY`) pulled over the ground by the game's depth bias (-10, slope -0.5 in the
    `S_OVERLAY` state), so the paths' cracks no longer change shape as the camera moves;
  - shopkeepers in the first frame of their idle.
- The map's standing particles (`map_fx.rs`): the placed systems and the buildings' own
  (`ambientfx`, on their model's attachments), copies of one system drawn together, only those
  near the target running.
- Effects that draw models (butterflies, the barracks' light rays, the pedestals' jets) take the
  zone's light, and draw the mesh groups the game does: a group's name is looked up whole, and one
  the model lacks stands for every group (read from a game capture, 13 meshes for each ray).
- The world layers' trees in the material set their entity names (the pink plum blossom by the
  Radiant's barracks).
- The lawn's grass: the cards of `n0.vgrass` where the game stands them, in its colours, swaying
  with its wind and gone from 2000 to 3000 inches off (file, atlas and shader read from a game
  capture). Its highlight is left out.
- The camera looks at the ground under its target (a 150 inch mean of the ground's heights), so
  `tools/live/dota/pair.sh` frames line up with the game's at the same point.
- Checked and found right, so not bugs:
  - the gate at 2961,7291 is a unit spot the game fills;
  - the reeds are real props;
  - the waterfall's white splash is in the game too;
  - the hanging Dire chain is only out of the game camera's reach.

## Next

Rough order. Each item is a task of its own.

1. **What still differs near the Radiant's base and the waterfall**, each on its own:
   - the ground's specular, the next to take: the path's stones are yellower here than in the game
     (at -6600,-3759), and the wet shine in the path's cracks is blue there and moves with the
     camera, while ours is a dark patch at 733,467 that stands still. `light.glsl` has the zone's
     specular colour (`view.spec`), but only the water uses it;
   - the waterfall's foam (`water_flow.vmat` shows vertex-spaced bright bricks) and its dim splash;
   - a round tower the game shows at -6590,-4207, where a third pedestal stands here. Its model is
     not known yet: ask the running game what stands there.
2. **River currents** against the game: `water.frag` (flow map, normals) beside the bytecode of
   `water_dota.vfx` and a game shot of the same point.
3. **Trees by side** (5.x `map-trees.ts`, `map-merge.ts`): the game's tree sets and a mod's trees
   in place of a side's trees, with their shadows.
4. **Terrain and ground**: `decor:paint` packs over the stock map, a catalog map as a whole other
   glb, low-poly through `decor:ground`, each pack's water look.
5. **Weather and map effects** (5.x `map-weather*.ts`): first the 5.x point cloud, then the game's
   weather through `particle/`, settling on a ground height map built like `water_heights`.
6. **Marks on the ground** (high ground line, camps, wards, runes, Roshan, Tormentor) with
   LineStyle.
7. Smaller light and water items: refraction of the river bed, force-fog of slopes, cheap water,
   props' specular, AO, tree wind.

## How a fix is made

1. Open the window in live mode (`tools/live/map/start.py`), go to the spot and Ctrl+click it.
   `picks.jsonl` gets the material, draw, copy and game point.
2. Take the game's shot of the same point (`tools/live/dota/look.py`) and ours
   (`tools/live/dota/ours.sh`), and set them side by side.
3. Find the cause in the game's data: the material's flags and textures, the entity lumps, the
   model's material groups, the shader's bytecode, RenderDoc. Do not tune it by eye.
4. Change the code. Shaders reload on the fly (`glsl.sh`). Rust rebuilds in seconds with the
   `live` profile (`restart.sh`). Raise `LIGHT_FILE` when the export changes, so every user's
   cache is made again.
5. Compare again, run `cargo test -p mm-core -p mm-render` and clippy, then commit.

### With an AI agent (Claude Code and the like)

The bench is made so an agent can work beside you. You click in the window and say what is
wrong ("pick 5: the shopkeeper stands in a T-pose"). The agent reads line 5 of `picks.jsonl`
for the material and game point, drives Dota through `vc.py`/`look.py` behind your windows,
renders our frame with `ours.sh` and compares the two pictures. Nothing takes the mouse or the
keyboard, so you keep working. Point the agent at this file and at `tools/live/README.md`.
