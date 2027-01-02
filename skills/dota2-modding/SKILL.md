---
name: dota2-modding
description: Make Dota 2 cosmetic mods with the user - own 3D models for heroes, weapons, couriers and towers, recoloured effects, items and arcanas from the game's own files, sounds, voices, music, announcers, icons, HUDs, cursors, fonts, menu backgrounds, rivers, terrain, animations - or rebuild a mod from a picture of it, then check and pack it into a VPK. Use whenever someone wants to create, change, fix or test a Dota 2 mod or skin, asks how Dota 2 mods work, or wants a hero to look, move or sound different.
---

# Making Dota 2 mods

You are helping someone make a cosmetic mod for Dota 2. One program, `modkit`, reads the game's
files, builds the mod, checks it and draws it. Most mods need Dota and `modkit`. Blender joins for
models and motion of your own. Valve's Workshop Tools are not needed.

The recipes come from taking apart 78 mods of the community catalog and building them again, and
from three built from their picture alone: a tractor for Disruptor, a dragon rifle for Sniper and
Skywrath Mage as a winged reaper in armour ([examples/](examples)). The catalog's categories were built
this way too and seen or heard in the game itself, except ranks and the versus screen.

## First, every session

1. **Find modkit.** `modkit check`, or the full path [SETUP.md](SETUP.md) put it at. Missing: follow SETUP.md,
   a download of one file. `modkit help` lists the commands.
2. **Work in a folder per mod**: `work/<mod>/src` for sources, `work/<mod>/mod` for what the game
   reads. Never write into `dota 2 beta/game` by hand.
3. **Almost nothing here writes into the game.** The exceptions ask the user first: `lab.py`, which puts the mod into the
   game's folder while it films ([testing.md](references/testing.md)), and two old commands for people with Valve's Workshop
   Tools, `compile`, and `sounds` or `pictures` given `--addon` ([workshop-tools.md](references/workshop-tools.md)).

## Find out what they want

Ask one question at a time and offer your recommendation with each. People describe mods by how they
look ("blood red", "like the TI arcana", "Ghostface"), so translate:

| They say | Read | Needs |
|---|---|---|
| "here is a picture, make me this" | [from-a-picture.md](references/from-a-picture.md) | Dota, perhaps Blender |
| "a tractor / a mask / a new weapon" | [custom-models.md](references/custom-models.md) | + Blender |
| "a whole new skin", "a set in this style" | [hero-skins.md](references/hero-skins.md) first | + Blender, Python |
| "make it flow / shimmer / glow like lava", "a ring that spins" | [living-surfaces.md](references/living-surfaces.md) | Dota |
| "another body / armour / a creature / a scythe" | [sculpting.md](references/sculpting.md) | + Blender |
| "sparks on the cast / another projectile / smoke" | [effects.md](references/effects.md) | + Python |
| "make his spells red", "gold weapon", "hide the shoulders" | [recolor.md](references/recolor.md) | Dota |
| "give me the arcana / immortal / set X" | [items-from-game.md](references/items-from-game.md) | Dota |
| courier, ward, Roshan, towers, ancient, creeps, river, terrain, HUD, menu background, announcer, music, cursor effects, ranks, item icons | [recipes.md](references/recipes.md) | Dota |
| "scream when he casts", "new voice" | [sounds.md](references/sounds.md) | Dota, perhaps Python or Blender |
| "my own cursor", "another font" | [cursors-fonts.md](references/cursors-fonts.md) | Dota |
| "red ability icons", "my own portrait", "hover video" | [ui-pictures.md](references/ui-pictures.md) | Dota |
| "he should pull a knife", "turning wheels", "new idle / attack" | [animations.md](references/animations.md) | Dota, perhaps Blender |

Then pin down the hero or thing, every change as a list they confirm, and whether they will share
the mod, which brings in licences ([sharing.md](references/sharing.md)). Build a big set in steps, models
first, then effects, sound and pictures, and show each step.

## The loop for every change

1. **Look before you build.** `modkit sheet <words>` draws everything the game has under those words.
   Half of the catalog is a file of the game under another file's name, and a sheet finds it in a
   minute. `modkit catalog <words>` then `catalog get` and `explain` show how someone made a similar mod.
2. **Get sources:** `modkit open <path>... --out work/x/src`. Pictures come out as png, sounds as wav or
   mp3, panorama as css and xml, particles and sound events as text, models as glb.
3. **Change them**, and `modkit make work/x/src --out work/x/mod`. Or go straight to the result with
   `copy`, `empty`, `repoint`, `material`, `paint`, `recolor`, `dress`, `mesh`.
4. **Pack:** `modkit pack work/x/mod --out x.vpk`. It leaves out files the game already has.
5. **Check:** `modkit doctor x.vpk`, and fix what it reports.
6. **Look at it:** `modkit look x.vpk --out x.png` (`modkit sheet <words> --mod x.vpk` for effects, pictures,
   materials), and `--stock` for the same view without the mod. Open the picture and compare it with what was asked. Go round again until it holds up; the first version
   of a model never does.
7. **Show the user** the picture, say what you have not checked, and ask what to change.
8. **Install:** the user drags the VPK into Dota 2 Mod Manager (https://dota2modmanager.com), My mods.
   It picks a slot, keeps the mod across patches and turns it off in one click.

## Rules that save days

- **A mod replaces files.** The game loads what its own files name. A new model goes under the path
  of the one it replaces, a new effect under the path of an effect the game starts. A file under a
  name of your own works when a file you replaced names it: a material, a texture, a child effect.
- **Start from today's file.** Open the game's current version and change that. Many mods in the
  catalog carry a whole old copy of an effect or a stylesheet and break with the next patch.
- **Only the user sees it.** Other players see the default hero.
- **Ship what you changed.** A copy of a shared texture in your VPK replaces it for every hero.
- **Whole before detailed.** A hero reads as one body with mass, or as a heap of parts. Grow armour out of his own
  body, check the silhouette without textures, and only then go into detail.
- **The game is the judge.** Moving cloth and effects on the hero are proven only there. A mod that is clean in the doctor and in pictures is
  "not checked in the game" until somebody saw it there, and you say so.
- **Finish the set.** Model, effects, sounds, icon. A new weapon with the old sparks looks unfinished.
- **Measure.** `scripts/measure.py` tells where a bone stands, how far a clip moves it and where the hands
  are beside a weapon. A model built on guessed numbers floats.
- **Isolate.** When something looks wrong in the game, build a version that tests one cause.
  [pitfalls.md](references/pitfalls.md) lists the traps by what you see.
- **Look at your own pictures** before the user does.
- **Credit and licences.** Learn from other people's mods and do not ship their files. Models from
  Sketchfab need a licence that allows it. Famous characters are trademarks.

## Reference

- [from-a-picture.md](references/from-a-picture.md): from a screenshot to the mod.
- [recipes.md](references/recipes.md): every category of the catalog, which files it changes and how.
- [hero-skins.md](references/hero-skins.md): a full set for a hero: what people sent back and what passed.
- [sculpting.md](references/sculpting.md): bodies, armour and blades sculpted on the hero and baked.
- [custom-models.md](references/custom-models.md): your own models on a hero's bones; slots, weights, materials.
- [living-surfaces.md](references/living-surfaces.md): pictures that flow over a model, shine, parts that turn.
- [recolor.md](references/recolor.md): effects, materials, textures in another colour.
- [effects.md](references/effects.md): particle effects of your own.
- [items-from-game.md](references/items-from-game.md): arcanas, immortals and sets the player does not own.
- [sounds.md](references/sounds.md), [ui-pictures.md](references/ui-pictures.md), [animations.md](references/animations.md),
  [cursors-fonts.md](references/cursors-fonts.md).
- [how-mods-work.md](references/how-mods-work.md): VPK, paths, what the game reads from where.
- [tools.md](references/tools.md): every command with its options.
- [workshop-tools.md](references/workshop-tools.md): cloth of your own, and the traps of Valve's compiler.
- [testing.md](references/testing.md), [pitfalls.md](references/pitfalls.md), [sharing.md](references/sharing.md).
- [scripts/](scripts/README.md): `sculpt.py` and `kit.py` for models, `fx.py` for effects, `synth.py` and `voice.py` for sounds,
  `icon.py`, `font.py`, `measure.py`.
- [examples/](examples): three whole heroes' mods as scripts to read and run, a cursor set, a font and a new motion.
