# Interface pictures

Besides the model, the game shows a hero through its ability icons, three portraits (top bar,
small icon, picker card), a minimap icon and a short video when you hover the card. All of them
are files under fixed paths, so a mod replaces them like anything else.

| Picture | Path in the game | Size |
|---|---|---|
| Ability icon | `panorama/images/spellicons/<hero>_<ability>_png.vtex_c` | 128x128 |
| Top bar, scoreboard | `panorama/images/heroes/npc_dota_hero_<hero>_png.vtex_c` | 128x72 |
| Small icon (health bar, lists) | `panorama/images/heroes/icons/npc_dota_hero_<hero>_png.vtex_c` | 32x32 |
| Hero picker card | `panorama/images/heroes/selection/npc_dota_hero_<hero>_png.vtex_c` | 142x188 |
| Minimap | one cell of `materials/vgui/hud/minimap_hero_sheet` | 32x32 |
| Hover video | `panorama/videos/heroes/npc_dota_hero_<hero>.webm` | 256x256, 30 fps, 4 s loop |

Draw at double size and scale down for sharper edges; keep the alpha of the originals.

## Out and back in

```
modkit open panorama/images/spellicons/necrolyte_death_pulse_png.vtex_c --out work/src
modkit pictures necrolyte --out work/pics        # all of a hero's pictures at once, to look at
# edit the png
modkit make work/src --out work/mod
```

A picture of your own may lie in the sources under its plain name:
`panorama/images/heroes/npc_dota_hero_axe.png` becomes `npc_dota_hero_axe_png.vtex_c`. Interface textures have no
smaller copies of themselves, so draw them at the size of the table. `make` copies a `.webm` as it is.

## Recolour icons

Pillow and numpy: for each pixel take max and min of RGB; saturation `(max-min)/max`; keep
greys (saturation under ~0.1) as they are; give coloured pixels the target hue with saturation
pushed up (x1.6) and the brightness kept. The Scream set started from the immortal versions of the
icons where Necrophos has one (`panorama/images/spellicons/necrolyte/...`): put them under the
plain names.

## The minimap

The minimap cuts every hero out of one sheet. The game's `scripts/mod_textures.txt` gives the cell (Necrophos:
0,64, 32x32). Open the sheet (`modkit find minimap_hero_sheet`), paste your icon into the cell, `make`. Two mods
that both change minimap icons conflict: the last one wins.

## Portraits and the video

`scripts/icon.py` draws an item icon, a portrait or an ability's picture out of your glb files, lit and on a plate or a
backdrop; [reaper_icons.py](../examples/reaper_icons.py) makes a whole hero's set with it.

`modkit look` gives the hero in the game's own light; cut it out and put it on a background, or render it in
Blender with a key light from the front and a rim light in the mod's colour. Crop like Valve's (top of
the head cut off on the card, shoulders up on the top bar). The card's lower edge is covered by the
name plate and its sides are cut.

Render with the mod's textures. With Valve's body texture under your mask, the Scream icons showed
the green Necrophos head through the mask's eyes.

The hover video is a film of the menu pose, four seconds long:

```
modkit look x.vpk --hero skywrath_mage --clip ? --out a.png                       # the pose's name and length
modkit look x.vpk --hero skywrath_mage --clip skywrath_mage_loadout --seconds 0 --zoom 1.6 --size 512x512 --frames 120 --out work/frames
blender -b --factory-startup --python scripts/film.py -- work/frames work/src/panorama/videos/heroes/npc_dota_hero_skywrath_mage.webm 256x256
```

`make` copies the `.webm` as it is. The game keeps its own videos as loose files beside the VPKs, and the one in your
mod still wins. Look at a frame of the film before you pack it: at 256 pixels the head has to fill a third of it.

## The hero page's backdrop

`panorama/styles/hero_loadout_background_images.vcss_c` holds it for every hero. `open` it, add a rule for yours
(`.<hero> #HeroLoadoutBackgroundImageContainer #HeroLoadoutBackgroundImage`) with your picture, `make`. The container blurs by
6 pixels: set `blur: gaussian( 0px )` for a sharp one. Leave the other rules, and tell the user that a second mod
with this file replaces yours.

## The catalog card

For sharing: a 1280x720 picture of the mod, the hero large, readable at thumbnail size. Show the
result in the game's light or a render that matches it; a glowing blade renders dark in a plain
Blender scene.
