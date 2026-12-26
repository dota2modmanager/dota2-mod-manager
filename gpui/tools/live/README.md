# Live tools: the 3D map in the window, and Dota driven by console

Two benches for matching the 3D map to the game by the game's own numbers, not by eye:

- **map/**: the app's window in the map's live mode. Ctrl+click a point and the window writes what
  lies under it (material, draw, copy, game coordinates). Shaders reload on the fly, and a Rust
  change rebuilds in seconds.
- **dota/**: Dota 2 on a hidden desktop, driven only through its console over TCP. It cannot reach
  your mouse, keyboard or focus, so it can run while you work. It takes reference shots of
  any map point to set beside our frame of the same point.

Python 3 with Pillow, Windows for the window and input helpers. Paths come from `common.py` and
can be overridden:

| Variable | Default | What |
| --- | --- | --- |
| `MM_TEST_GAME` | Steam's `dota 2 beta/game` | the game folder |
| `MM_SANDBOX` | `../sandbox/gpuigame` | a test run's folder: `userdata/` and the jailed game copy |
| `MM_MAP_LIVE` | `target/live-map` | the live window's pid, log and picks |
| `MM_DOTA_LIVE` | `target/live-dota` | Dota's pid and the `ours/` frames |
| `CARGO` | `cargo` | a cargo wrapper that sets the toolchain |
| `GLSLANG` | `glslangValidator` | the GLSL compiler |

`hidden.py <program> [args]` runs any program on a Windows desktop that no monitor shows, the app's
window as well. Post its input and grab it with `PrintWindow` from a script that runs there too: a
window is out of reach from another desktop. So start both with one command,
`python tools/live/hidden.py python my-check.py`, where the script opens the window itself.

Two more helpers sit beside them: `sheet.py out.png a.png b.png [--cols N]` puts shots into one
captioned picture, and `ents.py <dump.txt> <gx> <gy> [radius]` lists the map's entities near a game
point. Where the game's numbers come from is in [../../docs/game-data.md](../../docs/game-data.md).

## The fast build: `[profile.live]`

`cargo build --profile live -p mm-gpui` is a release build without LTO, with 256 codegen units
and incremental compilation. After a small change it links in 5-20 s instead of the release
build's 8-10 minutes, and it still runs at release speed. Binaries land in `target/live/`.

## map/: the live window

```
python tools/live/map/start.py     # open the jailed window (target/live) in live mode
bash tools/live/map/restart.sh     # after a Rust change: close, build (live profile), open on the map
bash tools/live/map/glsl.sh [map.frag ...]   # compile the map's shaders, the window reloads them in ~2 s
python tools/live/map/drive.py <prefix> < steps   # post clicks/keys/wheel to the window and grab it
```

`start.py` sets `MM_MAP_LIVE=<folder>`. With it:

- **Ctrl+click** on the map writes `pick.json` and adds a line to `picks.jsonl` in that folder.
  Each holds the material path, the draw and copy numbers, the point in metres and in game units,
  the camera and the weather. `pick-<n>.png` (and `pick.png`, the newest) is the frame with a
  cross, and the window shows a popup.
  Someone clicks and describes the problem, and the person (or agent) fixing it reads the exact
  material and game point from `picks.jsonl`.
- `MM_MAP_SHADERS=<dir>` makes the map read its `.spv` from that folder and rebuild its
  pipelines when one changes, so a shader edit shows without a restart.
- `tune.json` in the folder is read again on change: `"lit": {...}` overrides fields of the
  light (sun, ambient, fog, clouds, shadow, spec), and `"hide": ["word"]` hides materials whose
  path holds the word.
- The map stays open while the window is not looked at.

A change to the View uniform's layout needs the matching Rust. Compile such shaders into another
folder first and point `SH=` (below) at it until the window runs the new build.

## ui/: the interface, live

`python tools/live/ui/ui.py go` builds the app with the `ui-live` feature and puts it in place of the
open window, on the same page (5-8 s after a small change). No release has the feature.

- **Ctrl+click** on anything in the window adds a line to `target/live-ui/picks.jsonl`: the line of
  code that drew it, those of what it sits in, its place and size. `ui.py pick` prints the newest one
  with its code.
- `ui.py text "<text in the code>" "<new text>"` and a saved `app/assets/themes.css` show at once.
- `ui.py show [name]` puts up a window the app opens by itself (an update, a crash, a question), with
  made-up contents. Without a name it goes to the next one.
- `ui.py snap` takes a picture of the window, `ui.py close` closes it.
- `ui.py steps` runs Python from stdin: clicks, the wheel, a size of the window, and one sheet of many
  pictures. Take the pictures of a whole round of screens this way:

  ```
  python tools/live/ui/ui.py steps <<'STEPS'
  ims = []
  for x in (250, 341, 447):
      click(x, 23); time.sleep(1); ims.append(grab())
  sheet(ims, 3)
  STEPS
  ```
- In `steps`, `right(x, y)` opens a menu, `typed("text")` types into the field in focus and `key("esc")`
  presses a key. `size(940, 600)` is the smallest window the app allows: look at every page in it too.
- `ui.py lang en` opens the window in another language, `ui.py lang ru` brings it back.
- `ui.py words` adds texts the code has gained: a line of Russian, English and Chinese with tabs between.
- `ui.py load` says what the window costs: the processor, frames a second and milliseconds a frame.
  A page at rest draws 12-15 frames a second for the mascot and the theme's lights, and none when the
  window is not the active one.

## dota/: Dota out of sight

`run.py` does a whole check in 60-90 s: it starts Dota on the hidden desktop, waits for the menu,
runs your steps and closes the game, also when a step fails.

```
python tools/live/dota/run.py shots/look <<'STEPS'
hero("npc_dota_hero_techies")
around("techies")
STEPS
```

- `hero(name)` starts a match without creeps, grass or HUD, with you as that hero, standing at the base
  by day. `close(yaw, distance)` puts the camera beside him, as the game's Inspect Hero key does,
  and turns him by that many degrees; `close(None)` goes back. `around(name, sides)` takes the close
  shots from every side.
- `match()` and `unit(name)` show units from the player's camera, several in one match:
  `match(); unit("npc_dota_hero_mars"); shot("mars")`.
- A local match does not show everything a player sees. Valve's servers know nothing of your
  items: they pick the hero's plain animations and send their numbers. With `--online` Dota starts
  without `-tools`, and Valve's servers let it into a lobby. The console works there too.

- `attack()` films the hero hitting a dummy and standing still, with the particles off, and prints how
  much each picture moves. `film(name, seconds, cast(0))` films an ability, `fps()` measures the frame
  rate over seven places of the map after `match()`.
- `--vpk my_mod.vpk` puts a mod into a free slot of the language folder for the run.
- `--sound` gives the films their sound, and Windows' volume mixer keeps it from your speakers.
  `hear("mod.wav", "q")` then says whether that sound is in the film `q`: build
  `cargo build --release -p mm-ci` first, or name the program in `MM_CI`.
- Give it a copy of the game with your mods in `MM_TEST_GAME`, not the one you play. Arguments after
  the prefix go to Dota: `-language russian` for mods kept in `dota_russian`.
- A window nobody can see counts as covered, and the engine stops drawing after its first frame.
  `r_force_no_present 1` keeps it drawing, and `screenshot` still gets the frame.
- Commands sent before `Host activate: Idle` in the log are lost. `run.py` waits for it.
- Dota saves its settings to your Steam account on exit, from a copy of the game too. `run.py` puts back
  the size, sound and frame limit; a run that was killed leaves their copies in
  `target/live-dota/profile-*`. It does not put back the gameplay settings (`user_convars`), so leave
  those alone in your steps. A cheat such as `dota_camera_distance` is not saved.

### By hand, in a window of your own

An open Dota window takes the focus and can lock the mouse in itself, and it stops drawing under
other windows. Off the screen it keeps drawing, and still takes the focus once a map loads.

`-tools -vconsole` opens VConsole2 on TCP 127.0.0.1:29000. Every console command goes in over it
and everything the console prints comes back, with no focus. A retail launch without `-tools`
does not open the port.

```
python tools/live/dota/launch.py -tools -vconsole -novid -nosound -condebug -windowed -noborder -w 960 -h 540 -insecure
python tools/live/dota/win.py -4000 0          # both windows off screen; it keeps rendering
python tools/live/dota/vc.py --wait 40 "engine_no_focus_sleep 0" "sv_cheats 1" "map dota"
python tools/live/dota/vc.py --wait 15 "dota_select_hero npc_dota_hero_axe" "dota_dev forcegamestart" "dota_all_vision 1" "dota_camera_lock 0"
```

Steam must be running. `-insecure` turns VAC off and matchmaking with it, so use it for tests
only.

| Script | Does |
| --- | --- |
| `run.py <prefix> [Dota's flags]` | a whole check on the hidden desktop, its steps on stdin |
| `vc.py [--wait S] "cmd" ...` | sends commands, prints what the game prints (`find`, `help` and cvars too) |
| `shot.py out.png [cmd ...]` | commands, then `screenshot`, the `.tga` turned into a png (window may be off screen) |
| `look.py out.png <gx> <gy> [distance]` | a clean shot of one game point: no fog of war, HUD, health bars, cursor or creeps |
| `win.py <x> <y> [w h]` | moves or resizes the game's windows without focus |
| `ours.sh <name> <gx> <gy> [zoom] [flags]` | our `mm-render map` frame of the same point, from the window's newest map export |
| `pair.sh <name> <gx> <gy> [flags]` | both of the above with one camera, by day, side by side in `pair/<name>.png` |

`pair.sh x gx gy` is the comparison. Both frames take the player's camera: the game at distance
1200 and its own fov, ours at zoom 0.5, the same picture. Our other zooms narrow or widen the fov as
well as the distance (`map.rs` `fov_at`), so a game shot at another distance does not line up with
them. `look.py` holds the day and turns on everyone's vision, as ours is drawn by day. `ours.sh` passes extra flags
on to `mm-render map`: `--hide <word>` hides materials whose path holds the word, and
`--pick x,y` prints the material and game point under a pixel. `SH=<dir>` takes the shaders from
another folder.

Console commands worth knowing:

- `fow_client_visibility 1`: no fog-of-war darkening (half the map is grey without it).
- `dota_hud_hide_mainhud|minimap|topbar 1`, `dota_hud_healthbars 0`, `dota_hide_cursor 1`: a frame
  without the HUD.
- `dota_camera_distance N` (1200 as a player, 700 close, 2000+ overview),
  `dota_camera_set_lookatpos gx gy`, `dota_camera_get_lookatpos`.
- `dota_creeps_no_spawning 1`, `dota_kill_creeps`: creeps out of the frame.
- `fog_enable 0`: no atmospheric fog, for the materials' plain colour.
- `dota_daynightcycle_toggle`, `dota_daynightcycle_pause 1`: day and night.
- `world_layer_set_visible <layer> 0|1`: the map's world layers, which shows what the game hides
  by default.
- `dota_create_unit <npc>`: a unit in the frame. `dota_show_heightmap 1`: the height grid.
- `cl_ent_skeleton`, `dota_unit_show_*`: skeleton and hitboxes under the cursor.

Not reachable from the console: turning the camera (`dota_camera_disable_yaw 0` with
`cam_idealyaw` does nothing, and the close camera's yaw limits work only on a mouse drag, so
`close` turns the hero) and `dota_toggle_free_camera` outside replays.

If `screenshot` keeps returning the same frame while `dota_camera_get_lookatpos` reports the new
point, the game's rendering has stalled. Restart the game.

`run.py --vpk` adds one file and takes it out again; nothing else here writes game files. Matching the map means reading numbers from them:
entity lumps, materials, shader bytecode, and RenderDoc captures for shader constants.
