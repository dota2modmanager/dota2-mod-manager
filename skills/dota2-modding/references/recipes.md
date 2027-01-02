# Recipes by category

How the mods of the community catalog are made, per category: the files they change and the shortest way
to the same result. Five moves make nearly all of them:

1. **A file of the game under another file's path** (`modkit copy`).
2. **Nothing under the path of something** (`modkit empty`): an effect, a bush or a picture is gone.
3. **The game's file with numbers or names changed** (`open`, edit, `make`; or `repoint`, `material`).
4. **Your picture or sound under the game's path** (`make`).
5. **Your model in the game's file** (`mesh`, [custom-models.md](custom-models.md)).

Look at the result with `modkit look x.vpk --category <name> --out a.png`, the category as the catalog calls it:
`wards`, `couriers`, `roshan`, `towers`. Effects, pictures and materials show with `modkit sheet <words> --mod x.vpk`; terrain,
river and HUD in the game alone. `modkit catalog --category <name>` lists the mods of a category, the most liked first; `modkit explain` shows
how one is made. Paths change with patches, so confirm each with `modkit find` before you use it.

## The world

| What | Files | How |
|---|---|---|
| **River** | 18 materials: `materials/water/water_*_000.vmat_c` and `maps/{cavern,jungle,summer,ti10}_assets/.../water_*_000.vmat_c`, one per terrain; 37 with the `_slope` ones | `copy` one of the bought rivers (`materials/water/water_econ_dota_*`) over all of them, or `material --set` its colours. Cover every terrain or the mod works on one |
| **Another terrain of the game** | `maps/dota.vpk`, a map beside the VPKs and not inside one | open the game's `maps/dota_<name>.vpk` (`dota_winter`), name its `maps/dota_<name>.vmap_c` `maps/dota.vmap_c`, add `dota.gnv`, `dota.trm`, `dota.vhcg` of `maps/dota.vpk`, pack it as `dota.vpk`. It goes to `dota_<language>/maps/dota.vpk`; the app puts it there from a zip that holds `maps/dota.vpk` |
| **The ground itself** | ground blends `materials/blends/*.vmat_c`, overlays and props under `maps/*_assets/` | `repoint` the blends to textures of your own; `copy models/development/invisiblebox.vmdl_c` over bushes and clutter. Keep cliffs, trees and ramps readable |
| **Trees** | `models/props_tree/*.vmdl_c`, and the terrains' own: `maps/{cavern,jungle,reef,journey,ti10}_assets`, `models/props_nature/desert` | `modkit trees`, or `copy` one model over all (pumpkins lie in `models/props_structures`). `empty` the `*_destruction` models, or a pumpkin falls apart into bark. Keep the stump's size: players judge paths by it |
| **Weather, ambience** | `particles/rain_fx/*`, terrain particles | `copy` or `empty` |
| **Towers** | `models/props_structures/{radiant,dire}_tower002.vmdl_c`, the destroyed looks beside them, and the tower's particles | `modkit tower-looks`, then `tower-looks <id>`: model, destroyed stages and effects together |
| **Ancient** | `models/props_structures/{radiant_ancient001,good_ancient001,bad_ancient002,dire_ancient_base001}.vmdl_c`, the materials of the same names, and `particles/radiant_fx2/good_ancient001_ambient.vpcf_c`, `particles/dire_fx/bad_ancient_ambient.vpcf_c` | copy a model over all four, or hang a model in the ambient effect as a child that renders it (`C_OP_RenderModels`) |
| **Shader looks** (fog of war, outlines, night) | `materials/dev/deferred_post_process.vmat_c` | the game has five more: `material materials/dev/deferred_post_process_{aghanim,winter,outlines,watercolor,graphic}.vmat --as materials/dev/deferred_post_process.vmat`, with blank pictures for the fog's nebula and stars. It shows at the edge of the fog of war |
| **More frames** | effects nobody misses | `empty` a list of ambient effects, as the catalog's "no map effects" mods do with 279 files |
| **Default wards for everyone** | `models/items/wards/*`, `particles/econ/wards/*` | `copy` the default ward over each bought one and `empty` their effects |

## Units

| What | Files | How |
|---|---|---|
| **Courier** | `models/props_gameplay/donkey.vmdl_c`, `donkey_wings`, `donkey_dire`, `donkey_dire_wings`, and `models/courier/sw_donkey/*`, which today's plain courier is | `sheet models/courier` or `models/items/courier`, then `copy` the walking and the flying model over their pairs, and `repoint` the base material to the look you want. Its effect goes over both `particles/econ/courier/courier_dolfrat_and_roshinante/courier_dolfrat_and_roshinante{,_a}.vpcf` |
| **Wards** | `models/props_gameplay/default_ward.vmdl_c`, and the sentry's material `materials/models/props_gameplay/sentry_ward.vmat_c` | `sheet models/items/wards`, then `dress out.vpk "<the ward>"` or `copy`. Players tell the two kinds apart by colour: keep that |
| **Roshan** | `models/creeps/roshan/roshan.vmdl_c`, `materials/models/creeps/roshan/roshan_*color*.vmat_c` (golden, desert, reef, journey, gardens), its effects | `paint` the colour map and point the materials of every terrain at it, or `repoint` the model to another look's materials |
| **Tormentor** | `models/props_gameplay/divine_sentinel/divine_sentinel_cube.vmdl_c`; its shield `particles/neutral_fx/miniboss_{shield,shield_dire,shield_hit,dire_shield_hit}.vpcf_c` | `copy` `divine_sentinel_ornament` or `_10th_anniversary` over the cube and the event's four shields over the plain ones, or `mesh` |
| **Creeps** | `models/creeps/lane_creeps/creep_{radiant,dire}_{melee,ranged}/*.vmdl_c`, with their mega versions, flag bearers and siege | other skins are in the game (`sheet creep`; the `_crystal` files lie beside the plain ones); cover melee, ranged, siege and mega, or the lane is a mix |
| **Neutrals** | `models/creeps/neutral_creeps/**` | the same |
| **Loadout pedestal** | `models/heroes/pedestal/loadout_pedestal_2023{,_large}.vmdl_c`, and the fog round it `particles/ui/dota_hud_loadout_pedestal_groundfog.vpcf_c` | `open` props of the game, join them in Blender with the disc's top at z 0, `mesh` with `--bone root` and `--material <name>=<the prop's vmat>`. Snow or sparks go in as a child of the fog |

### Traps of the world and its units

- **A sentry is the ward's second look.** Both share one model, and the game asks for the material group named `1`. Under any
  other name the sentry looks like an observer. Parts that only one of them has are made clear in the other's materials.
- **A courier is four models**, for both sides, walking and flying. With one missing it changes back in flight.
- **The game's themed map is a layer**, without the grid heroes walk on, heights and physics. Alone it lets nobody walk and the
  camera drifts. Begin with the full `dota.vpk` and put the themed files over it, or add its `.gnv`, `.trm` and `.vhcg` as above.
- **The map lies in `maps/dota.vpk`**, not in a numbered pak. Look where an import put it.
- **One tint and one tiling per ground picture** in all materials that use it, or a straight seam runs between two of them.
- **Damaged towers are models of their own** (`models/props_structures/default/<side>_tower002_dest_lvl1`, `_lvl2`), and an attack
  clip longer than the tower's interval leaves its top in the air for the whole fight.
- **The pedestal is one for all heroes.** An arcana's comes from its item. `scripts/npc/portraits_full_body_loadout.txt` is also one file
  for all: another mod with its own brings the plain floor back.

## Effects

| What | Files | How |
|---|---|---|
| **An item's effect** (Dagon, Blink, Eul's, Aegis) | `particles/items_fx/*`, `items2_fx/*`, `items3_fx/*` | the events' versions are in `particles/econ/events/<event>/`: `copy particles/econ/events/ti4/dagon_ti4.vpcf particles/items_fx/dagon.vpcf` is the whole "Purple Dagon". Players with an event's item start that event's file: cover those too |
| **No event effects** | `particles/econ/events/<season>/*` | the other way round: `copy` the plain effect over each event's |
| **Attack projectiles** | `particles/units/heroes/hero_*/..._base_attack.vpcf_c`, the items' own, and the odd names: `bane_projectile`, `drow_marksmanship_attack`, `viper_poison_attack`, `invoker_kid_base_attack_*` | `recolor` per hero, `copy` one over all, or `repoint` each projectile to trails of your own |
| **Level up, teleport, fountain, a whole battle pass** | `particles/generic_hero_status/hero_levelup.vpcf_c`, `particles/items2_fx/teleport_*`, `particles/generic_gameplay/*`, `seasonal_reward_line_*` | `modkit item-plan "The International 2019 Effects"` lists the pairs; put them into a file for `copy --list` |
| **Emblem under the hero** | `particles/ui_mouseactions/selected_ring.vpcf_c` | append the emblem's effect to `m_Children` of today's file |
| **Click, range circles** | `particles/ui_mouseactions/clicked_*`, `range_display`, `tower_range_indicator_{default,alt}` | edit the colour and the radius' thickness; the centre is control point 2, the radius x of 3, the colour 4 |
| **Creep deny, last hit** | `particles/msg_fx/msg_deny.vpcf_c`, `sounds/ui/last_hit.vsnd_c` | `copy` an event's deny over it, or an effect with your own picture; your sound |
| **High five** | `particles/econ/events/{plus,dark_carnival}/high_five/*` (overhead, travel, impact), `models/props_consumables/high_five/high_five_lvl2.vmdl_c`, `sounds/misc/hi_five_impact.vsnd_c` | another event's hand and effects over all of them, or your own model |

A list of pairs goes into a file, one `from -> to` a line: `modkit copy --list pairs.txt --out work/x/mod`.

## Interface

| What | Files | How |
|---|---|---|
| **HUD** | pictures in `panorama/images/hud/reborn/*` and `hud/facets`, the Tormentor's and Roshan's icons, layout in `panorama/styles/hud/*.vcss_c`, health and mana in the `.Reborn` rules of `dota_hud_health_mana` | `open panorama/images/hud/reborn` and `paint` the lot for a colour, or draw them anew at the same size. The game has the old bought HUDs (`find hud_skins`), and their art fits the new panels with cropping |
| **Top bar** | `panorama/images/topbar/topbar*_png.vtex_c` (3840x328, 1920x164, 700x122), `right_*_psd` for the buttons | `paint` or draw; leave the clock and the scores clear |
| **Menu background** | the dashboard's layout and a webm; the hero page has its own, `panorama/styles/hero_loadout_background_images.vcss_c` | `modkit background movie.webm --out x.vpk [--dim 0.3] [--blur 4]`: VP8 or VP9, up to 20 MB, 1920x1080, a loop without a jump |
| **Versus screen** | `panorama/layout/hud/versus/dota_hud_versus_scene_default{,_dire}.vxml_c` | `copy` another scene's whole layout over both; the maps are in `game/dota/maps/scenes/versus` |
| **Match accept** | `panorama/styles/popups/popup_accept_match.vcss_c`, `particles/ui/ui_accept_*` | colours in both |
| **Ranks** | `panorama/images/rank_tier_icons/rank*_psd.vtex_c`, 256x256, `mini/`, and the stars (`pip*`) | draw all from herald to immortal, with `rank0`, `rank8a` to `8c` and `8inactive` |
| **Pings** | `materials/particle/ping_<name>.vtex_c`, `panorama/images/pings/ping_<name>_psd.vtex_c`, the effects `particles/ui_mouseactions/international2020/ping_*` | new pictures under names of your own and `repoint` the effect to them: the texture belongs to other pings as well |
| **Item icons** | `panorama/images/items/*_png.vtex_c`, 88x64 | draw, or `paint` the set. Power Treads tell their state by colour: keep it |
| **Hero icons, hover video** | [ui-pictures.md](ui-pictures.md) | |
| **Cursor, font** | loose files, outside any VPK | `modkit cursor`, `modkit font`, and a zip the app installs: [cursors-fonts.md](cursors-fonts.md) |

Interface effects are drawn by panorama, so a stylesheet can do what a picture cannot: glow, move, fade.
`open` a `.vcss_c`, edit the CSS, `make`. Change a few rules in today's file and leave the rest alone.

## Sounds

| What | Files | How |
|---|---|---|
| **Announcer** | `soundevents/voscripts/game_sounds_vo_announcer.vsndevts_c` names the files | one of the game's paid announcers: take `vsnd_files` and `vsnd_duration` of each line from its own events file by the end of the name. Or your lines under the names it plays. Cover the whole list: a half-done announcer switches voices in the middle of a game |
| **Killing spree** | `sounds/vo/announcer_killing_spree/*`, `game_sounds_vo_announcer_killing_spree.vsndevts_c` | the same |
| **Music** | `sounds/music/valve_dota_001/**`, 45 files: menu, hero choice, laning in layers, battle, Roshan, stingers | mp3 under the same names, of the same length where the game cuts |
| **A hero's sounds** | [sounds.md](sounds.md) | |

## Heroes

| What | How |
|---|---|
| **A set or an arcana from the game** | `modkit dress out.vpk "<set>[@style]"`, [items-from-game.md](items-from-game.md) |
| **Another hero's look on this hero** | the other body's mesh on this hero's bones: `open` it, move it onto the hero's pose in Blender, give it the hero's weights, `mesh`. A `copy` of the whole model brings the other hero's animations and breaks online |
| **A new skin on the same shape** | `open` the textures, `paint` or draw, `material` ([recolor.md](recolor.md)) |
| **A funny thing in the hand** | the easiest own model there is: one piece on one bone. Any prop of the game will do as its source (`sheet props`) |
| **A whole new character** | what to aim at: [hero-skins.md](hero-skins.md); body and each slot sculpted on the hero ([sculpting.md](sculpting.md)), then effects, sounds, voice, icons |
| **An ability in an item's look** | `copy` the item's effects over the plain names, all files of that ability |
| **New motion** | `modkit animate` ([animations.md](animations.md)) |

## Better than the original

What sets a good mod apart, from the ones taken apart here:

- It covers the whole set: both teams, destroyed towers, flying and walking couriers, every terrain.
- It changes today's file by a few lines, so the next patch breaks less.
- It ships no leftovers. Catalog mods carry hundreds of unused textures and Valve's default ones.
- Effects match the model's colours, and icons match both.
- Textures of 512 to 1024 on a hero and 2048 on a building; more costs memory and shows nothing.
- What a player reads the game by stays readable: ward kinds, ranges, teams, spell areas.
