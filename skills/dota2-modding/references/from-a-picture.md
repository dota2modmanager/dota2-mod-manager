# From a picture to the mod

A picture of a mod, a skin from another game or a sketch. Work out what in it the game already has,
and build the rest.

## 1. Read the picture

Open it at full size and write a list, most visible first: the silhouette, each part and the slot it
sits in, the colours of light and dark areas, what glows, which particles there are, what the
background says (a menu, a match, a render). Note what the picture hides: the back, the other side,
the motion. Show the user this list when a guess matters.

## 2. Find what the game has

Most things on a catalog picture are the game's own, under a name you would not guess.

```
modkit sheet <words> --out a.png                  # models: "courier dragon", "ward tree", "roshan"
modkit sheet <words> --kind effect --out b.png    # particles, each drawn by itself
modkit sheet <words> --kind picture --out c.png   # icons, panels
modkit sheet <words> --page 2 --out d.png
modkit tower-looks                                # the looks of towers
modkit item-plan <path of a model or an effect>    # which item it belongs to, and what else that item brings
```

Try several words for the same thing: its look, the event it came with (`ti9`, `crownfall`, `diretide`,
`nemestice`), the folder it would be in. Or name a folder: `sheet models/items/wards`
shows less noise than `sheet ward`. Compare each sheet with the picture and pick the number. If it belongs to an
item, `item-plan <its path>` says which, and `modkit dress out.vpk "<item>"` builds it with its effects and
icons. Otherwise put it under the path the plain game reads: `modkit copy <from> <to>`. [recipes.md](recipes.md) has the target paths per category.

If the mod is in the community catalog, `modkit catalog <words>` names it, and `modkit catalog get` with
`modkit explain` says how its author did it. Use that to learn the method and build your own files.

## 3. What is left is a colour or a model

- The game's thing in another colour: [recolor.md](recolor.md).
- A shape the game does not have: [custom-models.md](custom-models.md). Model the silhouette first and check it
  from the picture's angle before you spend time on detail.

## 4. Put the two side by side

```
modkit look my.vpk --out mine.png --turn 30
modkit look my.vpk --out mine.png --clip idle_anim --seconds 2     # the picture's moment; a wrong name lists the clips
modkit look my.vpk --out mine.png --category wards --zoom 1.5     # not a hero: say what it is
modkit compare work/x/mod <their mod>      # when you have the original: what is missing or differs
```

A picture is one moment of an animation. Eyes that bulge, a mouth or a wing that opens are often in the idle
clip at another second, so try a few before you call the model wrong.

Look at both pictures and write down the three biggest differences. Fix those, draw again. Good
questions: is the silhouette the same with eyes half closed? Is the darkest and the brightest area in
the same place? Does metal look like metal? Three or four rounds are normal: the skeleton in
[examples/reaper.py](../examples/reaper.py) took its hood, blade and feathers apart once each.

Say what the picture could not tell you (the back, the attack, the sound) and what you chose.
