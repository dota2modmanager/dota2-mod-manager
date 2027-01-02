# The window in GPUI

The Mod Manager's window drawn with [GPUI](https://gpui.rs), the UI framework Zed is
built on, over the Rust core in `crates/mm-core`. This is the program: releases are built from here
(`.github/workflows/release.yml`, `RELEASING.md`).

GPUI has no browser engine: it draws the window itself on the GPU (through wgpu, and Vulkan on
Linux). The Tauri build (4.0 to 4.15) failed where the system's browser engine was missing, old or
broken, and there is none here.

## What is here

```
crates/mm-core     everything behind the window: catalog, installer, VPK, schema, presets...
crates/mm-render   the off-screen Vulkan renderer of the hero preview, with the game's own shaders
crates/modkit      the program for making mods: reads the game's files, builds, checks and draws a mod
crates/mm-ci       mm-core on a command line: modkit without its pictures, and the repository's CI tools
app/               the GPUI window (binary mm-gpui)
  src/main.rs        the shell: title bar, status bar, catalog loading, pictures
  src/theme.rs       the 4.x default theme's tokens, worked out as constants
  src/data.rs        what the pages show, read through mm-core or from the real app's files
  src/pages/         one file per screen
  src/feel.rs        what answers the hand: hover, switches, windows and menus coming in
  src/theme_fx.rs    the lights of the themes, on one slow clock
  src/panels.rs      the edges of the bars and the menu, which can be dragged
```

## Running it

```
cd gpui
cargo run -p mm-gpui
```

- Rust 1.100 or newer: GPUI 0.3 needs it. `rust-toolchain.toml` asks rustup for it in this folder
  only.
- Linux needs the development files of xkbcommon-x11 to link: `sudo apt install libxkbcommon-x11-dev`.
- `MM_GPUI_PAGE=mymods`, `presets`, `settings`, `items`, `hero:<hero id>` or `cat:<category id>` opens on that page, and
  `MM_GPUI_SEARCH=<words>` fills in the search.
- Windows compiles GPUI's shaders with the Windows SDK's `fxc.exe`; without the SDK, name another
  one in `GPUI_FXC_PATH`. The `x86_64-pc-windows-gnullvm` toolchain with llvm-mingw builds it.
- `MM_GPUI_USER_DATA=<folder>` with `--write-jail=<folder>` is a test run: its own settings and
  library, writes into the game held to that folder, and no search for the game Steam has. Give it a
  copy of the game's files, not a link to them: autoexec, the language and GSI files are written
  without asking the jail.
- `MM_TEST_DOTA_OPEN=<file>` in such a run stands for the running game: Dota is open while the file is there.
- `RUST_LOG=debug` shows what GPUI says. Without a logger it says nothing at all.

It runs mm-core's Owner on the app's own user data and the real game folder, the same ones a 5.x
copy used, so an update keeps the library and settings. A 5.x copy must not run beside it
(`app/src/single.rs`). Only the catalog's pictures are kept apart, in the system's cache folder
under `dota2-mod-manager-gpui`.

The pages call the core by channel name (`backend.rs` has the call). `MM_GPUI_PAGE` also takes
`mod:<category id>/<name>`, which opens that mod's window once the catalog is in.

## Trying a build on Linux or macOS

The `GPUI` workflow packs the Linux files on every pull request and on `main`, and the `macOS` workflow the
images; both are the run's artifacts (GitHub asks for a login to download them). A program built once is
kept in the cache under the hash of all that goes into it. A new `include_bytes!` or `include_str!` of a file
outside `gpui/` goes into that key too, in `gpui.yml`, `macos.yml` and `test.yml`:
`mm-ci repo-check` (`gpui/crates/mm-ci/src/repo_check/program_inputs.rs`) says which.

- Linux x64, glibc 2.35 or newer (Mint 21, Ubuntu 22.04): the AppImage, the `.deb` or the `.rpm`. It
  needs a Vulkan driver.
- macOS 12 or newer, `x64` for Intel and `arm64` for Apple silicon. The app is signed ad hoc, so
  macOS blocks a downloaded copy: `xattr -cr "Dota 2 Mod Manager.app"` clears that. MoltenVK is
  inside.
- The 3D view runs the game's own Vulkan shaders, from the free "Vulkan support" add-on of Dota 2.
  Vulkan is first opened in a separate process (`--gpu-probe`): MoltenVK aborts on a GPU it cannot
  use, and the window then says there is no 3D instead of closing.

## What is ported

| Screen | State |
| --- | --- |
| Title bar, status bar | Match mode's pill and dialog, with "Plan to play as"; tabs, the Mods switch (`mods:setMaster`), Play (`game:launch`), the progress bar, the search across the catalog |
| Catalog | Category rail, front page (recently added, category tiles), a category's mod cards |
| Mod window | Laid out as ModModal.tsx: the head with the actions, the picture beside the styles, the text, the author and the numbers. Sounds play (sound.rs), a background's video opens in the system's player. A hero's mod stands on the hero and a world model's by itself in 3D (pages/stage3d.rs); no guides, saving of an own pack |
| My mods | As the web window: switches, packs, foreign files, import by button or drop, load order, the right-button menu, names of the user's own, the items inside any VPK with a switch each, adding to a pack, what covers what, keys over the rows. The notices over the list, with those about the game's folder, Minify, the launch options and the repair after a patch; the install check with the same causes; the rows' pictures. The menu opens the window that built a mod, all but the map's looks |
| Settings | All of SettingsScreen.tsx's blocks but themes from a file and the problem report; the game language is shown only |
| Presets | As the web window: save, apply (asking for the item table first), install a received one, the share window, what is inside, the right-button menu, community presets. No picture of a preset yet |
| Items | Heroes by attribute with their portraits, a hero's slots, each slot's items with their icons and rarity, chosen on several slots and put on in one write (`cosmetics:pickMany`), taken off with a press (`mods:remove`), a hero's sets put on whole (`cosmetics:pickSet`). Styles, effects, another item's effect, the item to replace, saved and random looks, dress all and undo, the gems' colours (`arcana:install`), each hero's pedestal, the looks match mode keeps out of the game marked as paused |
| Profile | Sign-in, the head, works, links, badges, privacy, another person's page, moderation. Built and unit-tested, not looked at signed in |
| Workshop | The screen; looks in a match, wards and couriers, Dota Plus and chat, hero grids, rank, an item's own colour, own menu background and music, the cursor, sounds, ability icons, portraits, HUD and effects editors. The editors open; none has installed anything yet. Own map and optimisation show the whole map in 3D. Pictures, video and songs in other formats go through ffmpeg (tools/ffmpeg.rs, fetched once after a question); its encoding has never been run. No browser and no WebView may be used for it. The game's own libavcodec-58 and libavformat-58 (game/bin/win64) decode H.264, HEVC, VP8, VP9, GIF, MP3, AAC, FLAC and Vorbis but have no encoder; its VP9 encoder sits in valve_webm.dll behind a private interface |
| Author's desk | Drafts, the five steps, the archive, updating a mod of one's own, the history, sending. The window sets no time limit on sending: the API answers only once the pull request is open, and the core waits 120 s for it (net_fetch.rs, #1011). Never sent for real from here; a build without the upload key only saves the archive |
| Event | The road, sides, hide-and-seek, feed, rewards, gift code, the games and the snow. Seen signed out only |
| Hero preview | On the Items screen: mm-render's frames from a thread of its own (pages/hero3d.rs), the portrait where it cannot draw. With the particles, the painting behind, the gems and the mouse and keys of the web window |
| Hero recolour | Opens from a hero on the Items screen (pages/paint.rs, hero_paint.rs): the whole hero, a layer, a part or a zone, the ready sets and materials, with the colours shown on the 3D hero. Drawing on a texture (paint_canvas.rs): brush, eraser, pipette, undo, an own picture; the hero takes it after each stroke |

## Where the comments' TypeScript is

Comments in the code that name `src/` or `renderer/` files mean the Electron app (5.x), removed on
2026-12-23. Read them with `git show v5.1.0:<path>`. mm-core keeps that app's names and formats: a
file it writes stays readable by a 5.x copy.

## Movement

GPUI redraws the whole window for one moving pixel, so nothing here asks for frames unless it moves:

- `feel.rs` keeps every change by name or element id and works it out from the time since it began.
  Use `.lit(bg, edge)` in place of `.hover(...)` for a control's light (after `rounded_*`: it takes
  the corners the control has), `.comes(name)` for a window or a menu, `slid(id, to, build)` for a
  value that glides, `widgets::chevron` for the arrow of something that opens.
- Lights that never stop (a theme's trim, the glow behind a button, the mascot) take their time from
  `theme_fx`, 15 frames a second at most, and stop when the window is not active. An `img` with an id
  plays a GIF at the screen's own rate: take its frames apart, as `pages/theme_menu.rs` does.
- Everything stands still when Windows is told to show no animations.
- `python tools/live/ui/ui.py load` measures it.

A window over a page takes `widgets::framed` (or `win_edge()` and `win_light()` on its own box) and
stands in `toast_tray::covering()`, which fades it in.

## Things that cost time once

- `gpui_platform` builds without X11 or Wayland unless asked for them; then the app runs, opens no
  window and reports nothing. `app/Cargo.toml` asks for both.
- GPUI's default font, `.SystemUIFont`, names nothing on Linux, so the root sets one. The app's
  own Inter and Exo 2 ship as split WOFF2, which GPUI cannot load; Noto Sans stands in.
- `open_window` is asynchronous in GPUI 0.3: an error in it only shows in the log.

## Matching the 3D map to the game

- [PLAN.md](PLAN.md): where the port stands and what is next, including live tools for the hero preview and the interface.
- [MAP3D.md](MAP3D.md): what the 3D map does, what is next and how a fix is made.
- [ai/](ai/README.md): the agent setup and working method used on this port (subagents, delegation hook, headless worker, quiet runner).
- [docs/game-data.md](docs/game-data.md): where the game's numbers are read from (VPK, entities, materials, shaders, RenderDoc).
- [tools/live/README.md](tools/live/README.md): the fast `live` build profile (5-20 s a rebuild at release speed), the
  map's live mode in the window (Ctrl+click writes what lies under the cursor, shaders reload on the
  fly) and Dota 2 run behind the other windows and driven over its console (reference shots of any
  map point, no mouse or focus).

## The 3D view's speed

`mm-render bench <game folder> npc_dota_hero_antimage` times an opening and a frame without a
window (Anti-Mage, stock items, 1600x900, debug build of the app):

| | mm-render at opt-level 0 | at opt-level 3 (`[profile.dev.package.mm-render]`) |
| --- | --- | --- |
| The shaders every hero uses, read once (`Job::Prepare`) | 6700 ms | 2600 ms |
| A hero's first opening: plan / meshes, textures and the scene | 2750 / 3580 ms | 955 / 580 ms |
| The same hero again with another set on (shaders kept) | 75 / 700 ms | 75 / 280 ms |
| A frame drawn, median (slowest) | 18.6 (41) ms | 6.1 (13.6) ms |

At 18 ms the frame loop made 30 frames a second, as a request went out only on the next 60 Hz
beat after the last frame came; it now goes out at once when the frame took more than a beat.
`RUST_LOG=mm_gpui=trace` tells each frame's drawing and picture time.

## Memory

Measured on Linux after 20 s, with the catalog and a library of 65 mods (debug build):

| What runs | Resident |
| --- | --- |
| The window alone: GPUI, the GPU driver, fonts | 240 MB |
| + the core's start (`Owner::start`) | 650 MB |
| + its watches and warm-ups, the catalog, the pictures | 950 MB |

The core's start allocates about 2 GB in total while it reads the game (VPK indexes, the item
schema in KV3) and keeps about 330 MB of it. glibc kept most of the freed rest in per-thread
arenas, so `main.rs` caps them at two and hands free memory back after the start and after each
build: 950 MB became 610 MB (620 MB in a release build). mimalloc did not help (990 MB). What is left to win is in mm-core:
several callers open their own copy of the game's VPK index (10 to 35 MB each), and one clones a
whole KV3 tree.


## Textures and the pak01 index

Pictures out of the game are read by the core itself (`formats/vtex_decode.rs`: DXT1/3/5, BC4-7,
RGBA/BGRA, I8/IA88, PNG or JPEG inside; the largest mip, the first layer) and not by ValveResourceFormat;
the tool is asked only for what the decoder refuses (DXT5nm normal maps, float and 3D formats). On 29
textures of the game's pak01 (formats 1, 2, 4, 16, 17, 18, 20, 28) the result is within 0 to 1 of the tool's,
per channel. The pak01 index (about 90 MB) is read on a thread at start (`vpk_shared::warm`), kept while the
process lives and read again when pak01_dir.vpk changes or the game folder does.

Measured in a debug build on the game in the test sandbox (ignored tests in `vtex_decode.rs`, with
`MM_GAME_DIR` and `MM_VRF_EXE`):

| What | Tool (one launch) | Own decoder |
| --- | --- | --- |
| A badge icon (BGRA) | 1016 ms | 0.17 ms |
| A rank medal | 261 ms | 0.41 ms |
| A hero paint texture (DXT5, 2 mips) | 291 ms | 4.4 ms |
| pak01 index, first ask / second ask | 150-275 ms / 0.15-0.2 ms | |

## Where we left off (2026-12-16)

Written while the Electron app was still in the tree; "the web window" below means it.

Done on this branch, latest first:

- **The 3D hero follows the window** (`app/src/pages/hero3d.rs`): what is worn, a set being chosen, a
  persona and the pedestal. It is told from what the core reads on its own (`Kept`).
- **Settings like the web window's** (`app/src/pages/settings.rs`): the sections down the left, long
  explanations folded. Left out because nothing here obeys them yet: the tray, crash reports sent
  without asking.
- **The problem report** (`app/src/pages/report.rs`), with pictures pasted or picked.
- **Letters on macOS**: `gpui_platform` draws none without its `font-kit` feature.
- **Match mode's pill and dialog** (`app/src/match_pill.rs`, `match_dialog.rs`): what Dota reports,
  Restart & play, the heroes planned before Dota starts, picked in the hub's grid, and the launch
  option. The notification's switch is left out until this window can show one, and so is the "New"
  mark, which the web window keeps in its own storage.
- **What moves by itself** (`app/src/motion.rs`): cards coming in one after another when a screen
  changes, pictures fading in, toasts and the progress card, the catalog rail's one travelling
  highlight and its folding sections. All of it is drawn from the time since it began, and frames
  are asked for only while something moves. The tabs' underline does not travel in the web window
  either.
- **Match mode's pauses** (`app/src/match_state.rs`): the hub's tiles, the hero's window and the
  button say when a look is kept out of the game.
- **Gems and the pedestal** (`app/src/item_gems.rs`, `pages/item_gems_pane.rs`,
  `pages/item_pedestal.rs`), with a slider and a colour picker of our own (`pages/pad.rs`): GPUI
  has neither. A pedestal's picture is drawn out of its model and kept, and so is an effect's that
  the builder has no picture of, for the session (`pages/thumb3d.rs`).
- **The rest of a slot's window** (`app/src/item_choice.rs`, `item_looks.rs`, `pages/item_slot.rs`,
  `pages/item_looks_pane.rs`): its tabs (the item to replace, styles, effects, another item's
  effect), the hero's saved looks under the settings' `itemLooks`, the random look's menu, the
  catalog mods drawn over the slots, the persona's slots apart from the plain ones, "Снять одетое".
  An effect without a picture shipped with the app is a coloured tile: the web window draws those
  out of the game's particles.
- **Several slots in one write** (mm-core `schema/schema_pick_many.rs`, `app/src/item_drafts.rs`):
  what is chosen on a slot waits while the player goes to others, the rail and the head say so, and
  the one button puts it all on. A choice whose slot changed another way is let go.
- **mm-core at opt-level 2 in `cargo run`** (`profile.dev.package.mm-core`).
- **Item build is faster** (mm-core `schema/schema_build.rs`, `arcana/arcana_bases.rs`): picks not
  built yet are made on every core (`make_fresh`), arcana bases are made in parallel and cached
  between builds by the picks that ask for them. Measured on a real game with 56 picks (release,
  table in memory only): first build 3.0 s → 1.2 s, each later build ~1.5 s → 0.2 s. Timing test:
  `MM_GAME=<game> MM_MANIFEST=<userdata>/manifest.json cargo test --release -p mm-core --lib
  build_time_on_the_real_game -- --ignored --nocapture`.
- **Items tab redone like the web window**: own rail (hero builder + "Виды из игры" world slots), hub
  in the game's four columns with search / Надетые / Одеть всех, the hero window as HeroModal.tsx
  (stage, rail of slots with take-off, card grid, bar with the Надеть button).
- **Smooth wheel** (`app/src/smooth_scroll.rs`, port of ui/smooth-scroll.ts): a notch is caught at
  the root and dispatched to the panes as pixel scrolls over the next frames.
- **Rounded pictures**: GPUI clips children to rectangles, not corners; pictures now carry their own
  radius (`cover_in`, `cover_top`, `cover_of` in main.rs).
- **Mod window**: grows out of its card and back (modal-motion.ts); the overlay occludes, so a click
  outside closes it instead of opening the tile under it.
- **Title bar**: tabs scroll sideways when narrow (tab-strip.ts) instead of overlapping the buttons.

Next, in rough order:

1. Measure `files.build` (item_files_service.rs) and the pak write, which the timing test does not
   cover yet.
2. The gaps in the table above.
3. The Items rail's highlight now glides as the catalog's: compare the two.
4. Resizing: check every page at 900x560 (the minimum) and around 1100 px, where the web window
   switches layouts (hub columns, wardrobe stage).
5. To try for real: sending a mod (needs a build with the upload key), Discord sign-in, ffmpeg on real files,
   the sounds, the Event signed in, and Linux and macOS on a real desktop with the game: the workflow
   only starts the window there.

How we test the window without touching the desktop: run it on Xvfb with lavapipe
(`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`, `DISPLAY=:77`), drive it with xdotool on
that display and grab it with `xwd -root`. Never send real input to the user's desktop. Ubuntu 22.04's lavapipe (Mesa 23.2) shows
every GPUI window black; 24.04's draws it.
