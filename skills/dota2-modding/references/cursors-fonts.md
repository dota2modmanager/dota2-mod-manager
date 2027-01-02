# Cursors and fonts

These two are not VPKs. Dota reads them as plain files from `game/dota/resource/cursor` and
`game/dota/panorama/fonts`, so the mod is a **zip**. Import the zip in Dota 2 Mod Manager (the same
Import button): it keeps the game's own files and puts them back when the mod goes. The app shows
the zip's file name as the mod's name. Never copy the files into the game by hand.

## Cursors

1. `modkit cursor --out work/stock` writes the game's 23 cursors as PNG, and `hotspots.json`: the
   point each one clicks with, as shares of its picture (`[0, 0]` is the top left corner,
   `[0.5, 0.5]` the middle).
2. Draw yours into a folder under the same names, square, 96x96 or larger. The game asks for 32,
   48, 72 and 96 pixels, one per cursor size in its settings; the program shrinks yours. A picture
   that goes to mush at 32 gets one of its own beside it: `cursor_default.32.png`.
   `all.png` stands for every cursor you did not draw. With neither, the game's own stays.
3. Put the point of your shape into `hotspots.json`. A cursor whose tip is 3 pixels off misclicks
   for the whole match.
4. `modkit cursor work/mine --out "My Cursor.zip"`.

What each one is for, so that a player can still read them:

| Cursor | Means | Keep |
|---|---|---|
| `default`, `default_enemy`, `default_team` | over the ground, an enemy, a friend | one shape, three colours: red enemy, green friend |
| `attack_default`, `_enemy`, `_team`, `_illegal` | the attack order is armed; not allowed | the same shape with a red sign; a struck-out ring |
| `spell_default`, `_enemy`, `_team`, `_illegal`, `_walkto` | aiming a spell | four marks around an empty middle, point `[0.5, 0.5]` |
| `move`, `learn_ability`, `coach`, `buy`, `cannot_buy`, `item_drop` | walking order, skill point, coach, shop, dropping an item | a small sign over the lower right |
| `hand_open`, `hand_closed` | dragging the view | a hand |
| `db_default`, `db_default_highlight`, `db_ibeam` | the menu and text fields | the plain arrow; the text bar stays narrow |

The full set is worth drawing: a mod with one picture for everything hides whom you are about to hit.
[../examples/cursor_demon.py](../examples/cursor_demon.py) draws 17 of them after a picture of a
catalog mod, with Pillow: polygons at eight times the size, a dark rim outside, light facets
inside, a halo for the coloured states. View the result at **32 pixels on a green and on a dark
ground** before you call it done. An animated cursor does not move in Dota: one frame is read.

## Fonts

`modkit font body.ttf [--bold bold.ttf] [--title title.ttf] --out "My Font.zip"` puts a TTF, OTF or
WOFF font over the interface. The first font goes over Radiance (all text, and the digits of
timers), `--bold` over its bold weights, `--title` over Reaver (hero names, headings). For one font
everywhere give it twice: `modkit font my.ttf --title my.ttf --out ...`.

Dota finds a font by the name and weight **inside** the file. The program writes the game font's
name, weight and line height into yours, for each of the 29 files; a font renamed by hand to
`radiance-bold.otf` is ignored. It also lists letters your font lacks: those are drawn in another
font in the middle of a word, so a font for a Russian player needs Cyrillic.

Use a font whose licence lets you share it (the OFL ones on Google Fonts do) and name it beside the
mod, or **draw one**: [../scripts/font.py](../scripts/font.py) writes a TTF with plain Python.
`SKELETON` in it holds the centre lines of Latin, Cyrillic, digits and signs; your code only says
what a stroke looks like. [../examples/font_tape.py](../examples/font_tape.py) lays a torn strip of
tape along each stroke, 40 lines in all. Other strokes that work: a chain of squares (pixels), a
quad wide at the start and thin at the end (brush), two thin lines side by side (neon tube).

Check a font as a picture first (Pillow's `ImageFont.truetype`), with a sentence, `0123456789`,
`+3.0%` and `560 / 351` at 17 pixels: that is the size of most numbers in a match. Strokes thinner
than 60 units of 1000 vanish there. Widths matter too: a font much wider than Radiance is cut off in
buttons.
