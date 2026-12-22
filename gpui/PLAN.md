# The GPUI port: state and plan

This file tracks where the native port stands and what comes next, for anyone picking up a piece
of it. The 3D map has its own, more detailed list in [MAP3D.md](MAP3D.md).

## Where it stands

- **The window** (`app/`): the mod pages, the catalog, the library, profiles and badges, settings,
  the background video of a mod. It runs on its own core (`crates/mm-core`) and does not need the
  Electron or Tauri app.
- **The 3D renderer** (`crates/mm-render`): heroes with their items, effects and particles,
  backgrounds, and the whole game map with light, shadows and water.
- **Live tools for the map** (`tools/live`): the map opens in a live mode where a Ctrl+click
  records what lies under the cursor, shaders reload in the open window, and the game runs behind
  the other windows, driven over its console, to give reference shots of the same point.
- **Agent setup** (`ai/`): subagents, a delegation hook and a headless worker. See
  [ai/README.md](ai/README.md).

## Next: live tools beyond the map

The map's live mode cut the time of a fix from a description and a guess to one click. The same is
planned for the rest of the app. Each item below is open.

1. **Live mode for the hero preview.** A Ctrl+click on the hero records the mesh, the material and
   its textures, the bone and the item slot under the cursor. The map's shader reload and
   `tune.json` work in the hero view too. The game's loadout shot of the same hero and items comes
   from the game over its console, so a comparison sheet is one command.
2. **An inspector for the interface.** A Ctrl+click on any element (a button, a card, a field)
   records the page, the element's kind and id, its text key, its state (enabled, selected,
   loading) and its bounds, with a screenshot. A report like "pick 2 is cut off" then points to the
   code that draws it.
3. **The interface reloads without a restart.** Themes, strings and layout constants load from
   files that the window watches, so a colour or a margin changes in the open window. Rust changes
   rebuild with the `live` profile and the window reopens on the same page and state
   (`MM_GPUI_PAGE` already opens a page; the state is next).
4. **The window driven by commands.** A local control channel, like the game's console: open a
   page, press an element by its id, read a page's state, take a shot. Tests and agents then drive
   the window without a mouse or focus, the way the game is driven now.
5. **One record for every live view.** The map, the hero preview and the interface write the same
   `picks.jsonl` format, so one set of tools reads them all.

## Next: the product

1. **The 3D map's open items**, in order: the ground's specular, the
   waterfall, river currents, trees by side, terrain,
   weather, marks on the ground ([MAP3D.md](MAP3D.md)).
2. **One main on Rust and GPUI.** `main` still carries the 5.x app (Electron and Tauri). The plan is
   to make the GPUI branch the base of a new `main`, bring the other work branches into it, and
   then remove the old app. Until then all GPUI work goes to `feat/gpui-port`.
3. **Releases are built from here.** `.github/workflows/gpui.yml` and `macos.yml` build, pack and click
   through it on every system, and `release.yml` ships it. Taking the Electron app out of the tree is next.

## Picking something up

- Read this file and [MAP3D.md](MAP3D.md), then the README of the area.
- Open an issue or a draft pull request against `feat/gpui-port` before a large change, so two
  people do not build the same thing.
- The checks are in [README.md](README.md). Renderer work compares with the game at the same point;
  the method is in [ai/README.md](ai/README.md) and the sources of the game's numbers in
  [docs/game-data.md](docs/game-data.md).
