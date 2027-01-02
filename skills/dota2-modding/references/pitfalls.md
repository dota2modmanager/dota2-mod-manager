# Pitfalls

Every trap below cost at least one round trip through the game. Find the symptom, check the cause
before trying a fix.

## Effects and colours

| What you see | Cause | Fix |
|---|---|---|
| Violet checked squares in an effect | It names a texture the game does not have, often a path written from memory | `modkit doctor` names it; take the path from `modkit find <words> vtex` |
| Recoloured effects come out purple and orange | One recolour pass with a fixed `from` turns every hue by the same angle; Necrophos' greens run from yellow-green to teal | Two passes: to the target hue at full saturation, then from that hue at half saturation ([recolor.md](recolor.md)) |
| Red turns pink | The pass kept the source's low saturation | The second pass with `from` doubles saturation |
| One part stays the old colour | The colour is in a texture or a colour warp, not in the particle | Recolour the texture under Valve's name; swap a shared warp for an existing one in your colour |
| Every hero's effect changed colour | You shipped a recompiled shared texture or warp | Never pack a texture the game has unless you changed it on purpose (`modkit pack` leaves them out) |
| A red glow turns orange or yellow on grass | Additive red over green ground adds up to yellow | Lower the glow's overbright, drop the green from its colours, remove wide additive layers |
| The screen fills with red fog | A MOD2X effect multiplies the ground by twice its colour; pure red zeroes green and blue | Let some green and blue through (a soft red, as Valve's originals are tinted) and shrink the effect |
| Black squares around an effect | You switched an additive effect to alpha blending; its texture has no alpha | Keep additive, change colours instead |
| A square on the ground under a projected effect | A texture compiled from PNG through your own vmat lost its alpha | `modkit open`, edit, `make`: the texture keeps its name, format and alpha |
| Aghanim's blue sparks on a red hero | Valve's shared Scepter effect, the same on every hero | Leave it: changing it changes every hero |
| Your new effect never shows; `console.log` says "invalid particle definition" | It uses `C_INIT_CreateWithinSphere`, which compiles but the game no longer takes | `C_INIT_CreateWithinSphereTransform` with a transform input; copy operators from a recent Valve file ([recolor.md](recolor.md)) |
| Red crosses where the effect should be | A test script started an effect the game had not loaded | Start it with an `info_particle_system` entity ([effects.md](effects.md)) |
| An effect shows a hard square or a cut-off circle as it grows | Its picture is not empty at the border | Draw it to fade out before the edge |
| Particles stay round the hero after a cast | A continuous emitter in a child of a long-lived effect | An instantaneous burst with short lives |
| An ability no longer reads as itself | Swapped-in models at the old size and number cover the hero and the effect | Fewer and smaller, and keep the plain effect's signature part (its dark cloud) as a child |
| A model swapped into an effect wears the old one's skin | `m_hOverrideMaterial` on the renderer | Remove it |

## Models and materials

| What you see | Cause | Fix |
|---|---|---|
| The whole model is a flat orange shape or the word ERROR | The game refused the file: another tool moved its blocks and left a number that points at the old one | Build it with a current `modkit mesh` |
| A mount or a weapon stands tilted in the game and straight in Blender | The clips hold its bone at another angle than the file does | Measure the idle (`scripts/measure.py bones <glb> <clip>`) and turn the model back by it |
| A part stays on the ground under the hero | Its bone's name is misspelt, so it became a bone nobody moves | Read the notes of `modkit mesh` |
| Baked armour comes out as lumpy chrome with dark holes, and Blender shows it well | The faces look inward; Blender draws both sides, the game one | `sculpt.py` stops on it; for other meshes: Recalculate Normals Outside before the bake |
| Baked detail is smeared | Thousands of tiny UV islands, or a texture cut to 1024 | `kit.finish` makes few large ones; `modkit mesh --size 2048` |
| The hero is a heap of thin parts | Tubes and plates put side by side | Grow the armour out of his body ([sculpting.md](sculpting.md)) |
| Steel looks like grey plastic | No cube map to mirror, no light edges | `modkit mesh` adds the map; raise `wear` and add a lighter trim |
| You look through a sleeve or a feather from behind | The game draws no back faces | Give sheets a thickness |
| A part drawn black or metallic | `F_MASKS_1` on with a mask missing | Give every mask a texture, black for the ones you do not paint |
| Dotted line of another colour across a hidden part | The cut in the translucency map missed texels where two UV islands lie close and their margins cancelled out | Cut the part's own triangles always, plus a margin into empty space only (`scripts/uv_cut.py`) |
| Lips or ears stick out through a mask | Vertices pinned to the body's position; the push-in left them out | Pin only the seam at the neck; push everything else inside the mask |
| You see through the hood when the head goes back | The game draws no back faces and the body's head is hidden | Fill the inside: a copy of Valve's head under the mask, joined to the hood ([custom-models.md](custom-models.md)) |
| A cloak crumples when the arms move | Weights copied from the body gave arm bones thousands of cloak vertices | Upper arm weight to clavicle and spine, forearm and hand to the spine; only sleeves follow the arms |
| A belt wraps around the hands | The belt was fitted to hip vertices with the arms' hands among them (bind pose) | Fit without the arm vertices |
| An edited mesh tears when moved along normals | Decimated geometry | Rebuild the mesh, do not push vertices of a decimated one |
| A compiled material copied from an item and recoloured by its parameters stays the old colour | `TextureColor` and the like only seed a texture when a source vmat compiles; in a compiled one the colour is already in the texture | Recolour the textures, or build your own material |
| Glass or water on a blade draws flat white in the game | `hero_fluid.vfx` is mostly refraction of bright cube maps; tint and colour barely reach it | Your own `hero.vfx` material: deep colour in the texture, glowing cracks through the self-illum mask, a tight highlight and a cold rim |
| A part that reads in a front render is a blob of colour in the game | The game's camera looks down from high behind: a bag on the back is a ball of one colour, fur trims are stripes | Render at the game's angle (about 60 degrees down) before you call a look done; give the top and the back something that reads (a bright accent, a dark band across a large area of one colour) |
| Hard dark strokes across a cloth | Faces in the folds given a darker material: the material edges follow the mesh, not the light | Fold with the shape alone; a darker material only where a whole region is in shadow (underneath) |
| Item effects hang in the air | They are bound to attachment points of the item's own model, which your model lacks | Leave them out, or hang them on a particle the hero always has ([items-from-game.md](items-from-game.md)) |

## Animations

| What you see | Cause | Fix |
|---|---|---|
| The hero stands in the bind pose | The game refused the model: another tool wrote its animation blocks | Start again from the game's file with `modkit animate`; run the doctor |
| Online the wrong animations play from some ability on | Sequence numbers differ from Valve's model: a clip was added or renamed | `modkit animate` changes clips in place and keeps the list; the doctor reports the rest |
| Online in a lobby the hero idles or runs hunched at full health; demo mode looks right | The mod took the activity off a plain sequence (`idle_anim`) so an item's would win; the server picks by Valve's model, the client finds no idle under that number | Keep Valve's activities, make the plain sequence play the item's clips ([items-from-game.md](items-from-game.md)), a fix checked in a lobby; the doctor reports it |
| A part on a `beard_`/`cape_` bone ignores your clip | Cloth simulation bones; the game does not read their tracks | Use a free bone outside the cloth (Necrophos: `scarf_0_L`, `scarf_0_R`) |
| A held weapon sits turned round | Its model's own rest pose for the shared bone differs from the hero's | Compute the grip from the weapon's armature |
| The spawn motion is not visible | The respawn flash covers its first 0.4 s | Keep the hero still or hidden for those frames |
| A gesture does not show in the pictures | The camera is behind the hero | `look --turn 180`, or `turn(145)` in the lab |

## Sounds

| What you hear | Cause | Fix |
|---|---|---|
| Every sound of the hero is gone, Valve's too | The events file was written back as binary; the game dropped it in silence | `modkit open` the game's events file, edit the text, `modkit make` |
| Your sound plays with an immortal's on top | The copied event kept Valve's `soundevent_layer2` | Remove layers from copies (`modkit sounds` does) |
| A menu sound never plays | The hero page loads only the voice file | Put menu events in `game_sounds_vo_<hero>` (`modkit sounds --vo`) |
| Valve's voice line talks over your entrance | The entrance clip has its own speech event | Empty that line's sound, or give the clip your own `events` ([animations.md](animations.md)) |

## Process

| What happened | Cause | Rule |
|---|---|---|
| Old pictures shown as new | A render script wrote to a relative path outside the project | Give scripts absolute output paths |
| The user still saw an old version | They had an earlier build installed | After a rebuild, tell them to import the new VPK in the app |
| A fix for one thing broke another | Several fixes tried in a row on a guess | One cause at a time, each in a test build |
| A "broken" effect was normal | Never compared with the unmodded hero | Run the same steps without the mod first |
| A confident report turned out wrong | The numbers of `attack()` on a dark model | Look at the sheet; the numbers are a hint |
