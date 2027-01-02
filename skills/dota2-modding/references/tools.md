# Tools

## modkit

Every command takes `--game "<...>/dota 2 beta/game"`; without it, modkit uses the folder from Dota 2
Mod Manager's settings and then searches Steam's libraries. A path may be written with or without the
`_c` at its end. A colour is `190,6,6` or `#be0606`. A hero is the game's name (`necrolyte`) or the
display name in quotes.

**See what is there**

| Command | Does |
|---|---|
| `check [--json]` | lists the tools and what needs each |
| `find <words...> [--ext vmdl_c] [--limit 200]` | paths holding every word |
| `sheet <words> --out a.png [--kind model\|effect\|picture] [--page 2] [--seconds 1] [--mod x.vpk] [--cp 2=400,0,0]` | draws them in one numbered picture; `--cp` gives an effect a control point the game would set (its radius, its target) |
| `open <path or folder>... --out <dir> [--clips] [--mod x.vpk]` | sources you can edit; `--clips` puts a model's animations into the glb |
| `extract <path or folder>... --out <dir> [--mod x.vpk]` | the compiled files as they are, the game's or a mod's |
| `item-plan "<item, id or a file's path>"` | what an item is made of; with a path, whose it is |
| `model <hero>` | bones, sequences, activities |

**Make**

| Command | Does |
|---|---|
| `make <sources> --out <mod>` | png, wav, mp3, css, xml, vpcf, vsndevts back into the game's files, by their path |
| `copy <from> <to>... --out <mod>`, `copy --list <file>` | a file of the game under other names |
| `empty <path>... --out <mod>` | a file with nothing in it |
| `repoint <file> [<old>=<new>]... [--as <path>] --out <mod>` | other files named inside; without pairs, what it names |
| `material <vmat> [--mod x.vpk] [--texture g_tColor=<path>] [--set g_flX=1] [--as <path>] --out <mod>` | a material's textures and numbers; without changes, lists them |
| `paint <png or folder> --out <dir> [--tint r,g,b] [--hue 120] [--saturation 0] [--contrast 1.2] [--light 0.5]` | pictures in other colours |
| `mesh <slot.vmdl> <my.glb> --out <mod> [--bone b] [--keep] [--material n=vmat] [--skeleton m] [--size 1024] [--as p]` | your model in the game's ([custom-models.md](custom-models.md)) |
| `recolor <hero> <colour> --out <mod> [--include <folder>]... [--one-pass]` | a hero's effects |
| `recolor-item <item id> <colour> --out <vpk>` | one item's effects |
| `warp <status effect> <colour warp> --out <mod>` | the tint a status effect puts on a hero |
| `animate <model> <moves.json> --out <mod>` | new motion in the model's clips, by keys or from Blender ([animations.md](animations.md)) |
| `cursor --out <dir>`, `cursor <dir> --out my.zip` | the game's cursors as pictures, and back ([cursors-fonts.md](cursors-fonts.md)) |
| `font <text.ttf> [--bold <ttf>] [--title <ttf>] --out my.zip` | the interface in another font |
| `dress <out.vpk> "<item, set or id>[@style][+effect]"...` | items of the game as a mod |
| `background <movie.webm> --out <vpk> [--dim 0.3] [--blur 0]` | a menu background |
| `tower-looks [<id>]`, `trees` | towers and trees in another look |
| `sounds`, `pictures` | a hero's sound events and pictures, listed and taken out; with `--addon`, built by Valve's compiler |

**Finish**

| Command | Does |
|---|---|
| `pack <mod> --out <vpk> [--keep <path>]` | a VPK without the game's own files |
| `doctor <vpk>` | what is wrong with it |
| `look [<vpk>] --out a.png [--hero h] [--category c] [--clip name] [--turn 30] [--seconds 1] [--size 1280x720] [--zoom 1] [--stock] [--frames 120 [--fps 30]]` | a picture of it. `--category` (`wards`, `couriers`, `towers`) for what is not a hero; `--clip` with a name it does not have lists the clips and their lengths; `--zoom 0.6` steps back; with `--frames` the `--out` is a folder and gets a film's pictures |
| `hear <sound.wav> <recording.wav>` | whether a sound is in a recording, at the game's pitch too |

**Learn**

| Command | Does |
|---|---|
| `catalog [words] [--category c] [--limit 20]` | the community catalog |
| `catalog get "<category>/<name>" --out <dir>`, `catalog picture ...` | a mod of it; its picture alone |
| `explain <mod> [--full] [--diff <path>]` | how it is made; one file beside the game's |
| `compare <yours> <theirs>` | what differs between two mods |

A mod from the catalog is a stranger's file: read it with `explain` and `open --mod`, and run nothing that
lies in it.

## Blender

The current version; 5.2 LTS was tested. Run scripts without the window:

```
blender -b --factory-startup --python script.py -- arg1 arg2
```

Game models come in as glb from `modkit open`, in metres (a game unit is 0.0254), facing -Y. `kit.py` and
`measure.py` speak the game's units and turn them for you. Importer add-ons are not needed.

## Python

3.11 or newer with Pillow and numpy, for pictures, effects and sounds made by a script. Use `python -I` on files you
downloaded. Blender brings its own Python with numpy and reads and writes mp3, so a computer with Blender alone can run
`voice.py` and the modelling scripts.

Valve's Workshop Tools, Source2Viewer and ffmpeg are not needed. `modkit compile` and `clips` exist for people who
work in Valve's tools already.
