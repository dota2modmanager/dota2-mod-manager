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

`lab.py` holds one Dota on the hidden desktop and shows what you ask. The start takes about 9 seconds
and the first hero 10 more; after that a scene takes 3-8. It closes after ten idle minutes, or with `down`.

```
python tools/live/dota/lab.py stand techies
python tools/live/dota/lab.py --mod my_mod.vpk attack techies
python tools/live/dota/lab.py loadout techies juggernaut
python tools/live/dota/lab.py --apart --item "The Toy Butcher" rejoin pudge
```

`python tools/live/dota/lab.py` prints every command and option. Each scene answers one picture and what
the console complained about that a game without mods does not. For anything else, `steps` runs Python
with every method of `Lab` in `lab.py`:

```
python tools/live/dota/lab.py steps <<'STEPS'
hero("juggernaut"); turn(-35); fit()
effect("particles/generic_gameplay/generic_stunned.vpcf")
crop(shot()).save(SHOTS / "stunned.png")
print(value("thisEntity:GetModelName()"), ask("find fog_color"))
STEPS
```

- The hero stands alone on the empty `blackmap`; the next one takes his place in the same match, in under
  a second. `hero(name, "dota")` puts him on the real map.
- **Your account is left alone.** `lab.c` is a small program that starts the game's engine with Steam out
  of its sight, so nothing is read from your profile or saved to it. It wants `-insecure` and plays local
  matches only. It is compiled once, with `CC`, clang or gcc.
- A local match does not show everything a player sees. Valve's servers know nothing of your items: they
  pick the hero's plain animations and send their numbers. `--account` starts Dota signed in as you, and
  Valve's servers let it into a lobby. Dota then saves its settings to your account on exit: `lab.py` puts
  back the size, sound and frame limit and every setting its commands named; a run that was killed leaves
  copies in `target/live-dota/profile-*`.
- `--mod` puts the file alone into the folder of a language the copy does not have, and `down` takes the
  folder out. `--mods` starts the game with what the app installed.
- `--item "Name@1+unusual-7"` puts an item or a whole set on the hero without a mod file: the second style,
  with an effect. `mm-ci dress` builds the VPK with the app's own code, so what you see is what a player
  gets. Build `mm-ci` first. A name it does not find answers with the names that hold the word.
- `compare` puts two shots of a scene into one picture. With `--item` the upper one is the same item read
  by the game from its own table (`--table`): that is how Valve means it to look, and any difference below
  is ours. With `--mod` the upper one is the game without the mod. Scenes and heroes can be several:

  ```
  python tools/live/dota/lab.py --item "Dread Retribution@1" --item "Phantom Advent@1" compare loadout,stand drow_ranger spectre
  ```
- `--without ambient` leaves out the mod's files with that word in their path, and the game shows its own in
  their place: an effect, a texture or a model off. `target/live-dota/without.txt` lists what went.
- With `--sound`, `film(3, sound="q")` also writes `q.wav`, and `hear("mod.wav", "q")` says whether that
  sound is in it: build `cargo build --release -p mm-ci` first, or name the program in `MM_CI`.
- A window nobody can see counts as covered, and the engine stops drawing after its first frame.
  `r_force_no_present 1` keeps it drawing, and `screenshot` still gets the frame.
- `-vconsole` opens the console on TCP 127.0.0.1:29000 and takes one connection. Commands sent before the
  menu is up are lost: `lab.py` waits for `DOTA_GAME_UI_STATE_DASHBOARD`.

| Script | Does |
| --- | --- |
| `lab.py <command>` | everything above |
| `ours.sh <name> <gx> <gy> [zoom] [flags]` | our `mm-render map` frame of a game point, from the window's newest map export |
| `pair.sh <name> <gx> <gy> [flags]` | `lab.py spot` and `ours.sh` with one camera, by day, side by side in `pair/<name>.png` |

`pair.sh x gx gy` is the comparison. Both frames take the player's camera: the game at distance
1200 and its own fov, ours at zoom 0.5, the same picture. Our other zooms narrow or widen the fov as
well as the distance (`map.rs` `fov_at`), so a game shot at another distance does not line up with
them. `spot` holds the day and turns on everyone's vision, as ours is drawn by day. `ours.sh` passes extra flags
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
`turn` turns the hero) and `dota_toggle_free_camera` outside replays.

If `screenshot` keeps returning the same frame while `dota_camera_get_lookatpos` reports the new
point, the game's rendering has stalled. Restart the game.

`lab.py` adds its launcher, and with `--mod` a language folder, and takes both out again; nothing else
here writes game files. Matching the map means reading numbers from them:
entity lumps, materials, shader bytecode, and RenderDoc captures for shader constants.

### Finding broken outfits in bulk

```
mm-ci pick-audit --mode files --sets --jobs 8 --out audit     # every set, alone and with its hero's arcanas
python tools/live/dota/shoot.py audit/picks.txt --hours 8     # films them, the failed ones first
```

The first command reads files and needs no Dota: missing models and materials, wrong styles, animations under the
wrong number. Drop `--sets` to go over single items. `shoot.py` films each line of the list twice, as the game's item
table shows it and as the app builds it on a server without mods. It ranks the pairs by difference in
`target/live-dota/shoot/index.html`. Stop it at any time: the same command goes on from there.

`--scenes stand,rejoin` films what a player sees who left the match and came back, beside the same hero before he
left. A persona is an item of the list like any other, and its pieces go into one line with it.
