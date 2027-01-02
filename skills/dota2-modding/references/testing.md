# Testing a mod

Cheapest first. Each launch of the game costs the user a minute, so find what you can before it.

## 1. The doctor

`modkit doctor x.vpk` reads the mod against the game: animations that need an item's modifier, sequence numbers
that differ from the game's (online, each animation after that is wrong), particle children on the wrong
control point, textures and models an effect, a material or a model names and nobody has (the game draws
violet checks there). Fix what it reports. A courier or a creep made from another one often keeps the warning
about sequence numbers, and so do the catalog's own; on a hero take it seriously.

## 2. A picture

```
modkit look x.vpk --out a.png
modkit look x.vpk --out b.png --stock                     # the same view without the mod
modkit look x.vpk --out c.png --hero sniper --clip attack_anim --turn 90
```

`look` draws with the game's own shaders. Open the picture. For a hero look from the front, the side and the
back, and at three or four clips: idle, run, attack, a cast. A weapon out of the hand, a skull without an eye
or a wing seen from its missing back shows here. What is not a hero needs `--category`, such as `wards`; a long weapon
that leaves the picture needs `--zoom 0.6`.

From the game's camera everything is small and seen from above: shrink the picture to 200 pixels and ask
whether you still know what it is.

## 3. The game

The user imports the VPK in Dota 2 Mod Manager and looks at the hero's page and a demo match. Ask for two
things by name ("does the blade glow, do the wheels stay on the ground") and for a screenshot.

On Windows you can do it out of their sight. The app's repository has `gpui/tools/live/dota/lab.py`, which runs Dota on
a hidden desktop, signed out of Steam, films the hero and prints new errors of the console:

```
git clone --depth 1 https://github.com/dota2modmanager/dota2-mod-manager
python dota2-mod-manager/gpui/tools/live/dota/lab.py --mod x.vpk stand sniper      # walk, attack, cast, loadout
python dota2-mod-manager/gpui/tools/live/dota/lab.py down
```

It puts the mod into the game's folder while it runs, needs Steam running and their own Dota closed, and a C
compiler for its first start. Ask first.

`lab.py steps` reads Python from its input, and `hero("axe", "dota")`, `lua("...")`, `shot("name")`, `film(2, sound="name")`
work there. What we learnt by checking a mod of each category:

- Several mods that share no file go into one VPK, and one start shows them all.
- `fow_client_visibility 1` lifts the fog of war, and with it the shader mods, whose work is the fog's edge.
- The Tormentor shows itself to a hero beside it: move him there.
- **Pictures of the menu** (ranks, hover videos) need no account. In a copy of the mod made for the test, `open`
  `panorama/layout/dashboard.vxml_c`, put a panel with them before the end of the root panel, `make` it and call
  `loadout("axe")`. For a medal: `<DOTAAvatarRankTier class="RankTier5"><Image id="RankImage" /></DOTAAvatarRankTier>`
  with `s2r://panorama/styles/avatar_rank_tier.vcss_c` among the styles. For a video: `<DOTAHeroMovie heroid="2"
  autoplay="onload" />`. Never ship that layout.
- **The versus screen** comes up in a local match with bots. Load `map dota`, wait for `HERO_SELECTION`, then set
  `dota_test_teamshowcase 1`, `dota_strategy_time 3` and `r_drawpanorama 1`, and say `jointeam good`,
  `dota_bot_populate`, `dota_select_hero axe`. Set before the map loads, `dota_test_teamshowcase` crashed the game. Take
  pictures for ten seconds from `TEAM_SHOWCASE` on. The second team's half stays black there, with and without a mod.
- **Items**: `thisEntity:AddItemByName('item_cyclone')`, then `thisEntity:CastAbilityOnTarget(thisEntity, item, -1)`. A
  creep's small effect is easy to miss, so cast on the hero and bring the camera to 650.
- A Lua line to the console has room for about 500 letters. Keep the rest for the next one.

Run a scene without `--mod` once, or Valve's own errors count as yours.
A model drawn as orange "ERROR" is one the game refused to load; an effect with `invalid particle definition` in
the log draws nothing.

The hero page and the match are two tests: there is no cloth on the page, and a mod can be right in one and wrong in the
other. In a demo the client may pick another run than a server does; before you hunt a fault of motion, look in a
private lobby. Take the user's own items off the hero first, or you film those.

## 4. Find the cause

- **Flat colours per part** tell which part a stray pixel belongs to.
- **Swap one file for the game's** and see whether the fault goes; halve until one is left.
- **Look at the plain hero** before you call anything broken.

## 5. The user

Show the final pictures, say what you did not check, ask what to change.
